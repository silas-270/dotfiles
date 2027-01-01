//! VPN lock indicator.
//!
//! Shown only while the lock mode (`vpnlock on`) is active:
//! - red lock            → lock on, Mullvad tunnel interface present
//! - blinking "BLOCKED"  → lock on, tunnel down: all traffic is blocked
//!
//! The state comes from `/run/vpnlock/active`, which only root can write
//! (`vpnlock-root`), and from the existence of the `vpnlock0` interface.

use crate::render::{BarText, BracketSpacing};
use shell_common::font::FontCache;
use shell_common::paths;
use shell_common::theme::ThemeConfig;
use std::path::Path;
use tiny_skia::PixmapMut;

const STATE_FILE: &str = "/run/vpnlock/active";
const TUNNEL_IFACE: &str = "/sys/class/net/vpnlock0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VpnLockState {
    Off,
    Protected,
    Blocked,
}

pub fn read_state() -> VpnLockState {
    if !Path::new(STATE_FILE).exists() {
        VpnLockState::Off
    } else if Path::new(TUNNEL_IFACE).exists() {
        VpnLockState::Protected
    } else {
        VpnLockState::Blocked
    }
}

/// Draws the indicator and returns its width (0.0 when the lock is off).
pub fn render_vpnlock(
    pixmap: &mut PixmapMut,
    font_cache: &mut FontCache,
    theme: &ThemeConfig,
    state: VpnLockState,
    blink_on: bool,
    start_x: f32,
    top_y: f32,
    font_size: f32,
) -> f32 {
    let (content, text_color) = match state {
        VpnLockState::Off => return 0.0,
        VpnLockState::Protected => ("󰌾", theme.danger),
        VpnLockState::Blocked => (
            "󰌾 BLOCKED",
            if blink_on { theme.danger } else { theme.fg_muted },
        ),
    };
    font_cache.draw_gtk_box_with_spacing(
        pixmap,
        content,
        start_x,
        top_y,
        font_size,
        text_color,
        theme.danger,
        0.0,
        BracketSpacing::HalfAsymmetric,
    )
}

/// Click shows the current status as a notification. Turning the lock off
/// stays a deliberate `vpnlock off` in the terminal.
pub fn handle_click() {
    std::thread::spawn(|| {
        let _ = std::process::Command::new(paths::user_bin("vpnlock"))
            .arg("notify")
            .status();
    });
}
