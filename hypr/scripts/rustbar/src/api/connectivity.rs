//! Cached Wi-Fi / Bluetooth state for the bar modules.
//!
//! A detached thread refreshes the snapshot; the modules read it behind a
//! short-lived lock. The network state comes straight from the kernel (`/sys`,
//! `/proc`), without starting `nmcli`. Bluetooth needs `bluetoothctl` for the
//! battery level, so it only runs when the kernel shows a change, or once a
//! minute. Unlike `shell_common::api::connectivity`, this leaves the network
//! name empty: the bar only draws an icon.

use shell_common::api::connectivity::{poll_bt, BtState, NetKind, NetState};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// How often the kernel state is read.
const POLL_INTERVAL: Duration = Duration::from_secs(3);
/// How often Bluetooth is queried without a visible change (battery level).
const BT_INTERVAL: Duration = Duration::from_secs(60);
/// Rounds that still query Bluetooth after a change: name and battery of a new
/// device arrive a few seconds after the link itself.
const BT_SETTLE_ROUNDS: u32 = 5;

static NET: Mutex<Option<NetState>> = Mutex::new(None);
static BT: Mutex<Option<BtState>> = Mutex::new(None);
static STARTED: OnceLock<()> = OnceLock::new();

fn read(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn entries(dir: &str) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

/// Whether a radio of this rfkill type exists and is not blocked.
fn radio_on(kind: &str) -> bool {
    entries("/sys/class/rfkill").iter().any(|r| {
        read(r.join("type")) == kind && read(r.join("soft")) == "0" && read(r.join("hard")) == "0"
    })
}

/// Signal level in dBm of `iface` from `/proc/net/wireless`.
fn signal_dbm(table: &str, iface: &str) -> Option<f32> {
    table.lines().find_map(|l| {
        let (name, rest) = l.split_once(':')?;
        if name.trim() != iface {
            return None;
        }
        rest.split_whitespace().nth(2)?.trim_end_matches('.').parse().ok()
    })
}

/// dBm to percent, on the scale NetworkManager uses for access points.
fn dbm_to_percent(dbm: f32) -> u8 {
    (100.0 - (-40.0 - dbm.clamp(-100.0, -40.0)) * 100.0 / 60.0).round() as u8
}

fn read_net() -> NetState {
    let mut state = NetState { wifi_enabled: radio_on("wlan"), ..Default::default() };
    for dev in entries("/sys/class/net") {
        // Real hardware only: no loopback, VPN tunnels or bridges.
        if !dev.join("device").exists() || read(dev.join("type")) != "1" {
            continue;
        }
        let up = read(dev.join("operstate")) == "up";
        if dev.join("wireless").exists() {
            // Ethernet takes precedence when both are up.
            if up && state.kind == NetKind::None {
                let iface = dev.file_name().unwrap_or_default().to_string_lossy().into_owned();
                state.kind = NetKind::Wifi;
                state.signal = signal_dbm(&read("/proc/net/wireless"), &iface).map_or(0, dbm_to_percent);
            }
        } else {
            state.eth_present = true;
            if up {
                state.kind = NetKind::Ethernet;
            }
        }
    }
    state
}

/// Adapters, open connections (`hci0:2`) and the radio switch. Differs
/// whenever a device connects, disconnects or Bluetooth is toggled.
fn bt_fingerprint() -> (Vec<std::path::PathBuf>, bool) {
    let mut links = entries("/sys/class/bluetooth");
    links.sort();
    (links, radio_on("bluetooth"))
}

/// Starts the refresh thread on first use; safe to call from the render path.
fn ensure_started() {
    STARTED.get_or_init(|| {
        std::thread::spawn(|| {
            let mut seen = None;
            let mut settle = 0;
            let mut last_bt = Instant::now();
            loop {
                let n = read_net();
                if let Ok(mut g) = NET.lock() {
                    *g = Some(n);
                }

                let now = Some(bt_fingerprint());
                if now != seen {
                    seen = now;
                    settle = BT_SETTLE_ROUNDS;
                }
                if settle > 0 || last_bt.elapsed() >= BT_INTERVAL {
                    settle = settle.saturating_sub(1);
                    last_bt = Instant::now();
                    let b = poll_bt();
                    if let Ok(mut g) = BT.lock() {
                        *g = Some(b);
                    }
                }
                std::thread::sleep(POLL_INTERVAL);
            }
        });
    });
}

/// Polls Bluetooth right away on a worker thread, then calls `done`.
pub fn refresh_bt(done: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        let b = poll_bt();
        if let Ok(mut g) = BT.lock() {
            *g = Some(b);
        }
        done();
    });
}

/// The most recent network snapshot, or defaults before the first poll lands.
pub fn net_state() -> NetState {
    ensure_started();
    NET.lock().ok().and_then(|g| g.clone()).unwrap_or_default()
}

/// The most recent bluetooth snapshot, or defaults before the first poll lands.
pub fn bt_state() -> BtState {
    ensure_started();
    BT.lock().ok().and_then(|g| g.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_signal_of_the_right_interface() {
        let table = "Inter-| sta-|   Quality\n face | tus | link level noise\nwlp2s0: 0000   64.  -46.  -256  0 0 0 0 2626 0";
        assert_eq!(signal_dbm(table, "wlp2s0"), Some(-46.0));
        assert_eq!(signal_dbm(table, "wlan0"), None);
    }

    #[test]
    fn percent_stays_in_range() {
        assert_eq!(dbm_to_percent(-30.0), 100);
        assert_eq!(dbm_to_percent(-70.0), 50);
        assert_eq!(dbm_to_percent(-256.0), 0);
    }
}
