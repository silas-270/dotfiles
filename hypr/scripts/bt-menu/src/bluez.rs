//! BlueZ over D-Bus: a live snapshot of the devices, and the operations.
//!
//! Talking to bluetoothd directly rather than through `bluetoothctl` gives real
//! errors, change signals instead of polling, and a pairing agent that can ask
//! the user something.

use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::MatchRule;

const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BREDR: &str = "org.bluez.Bearer.BREDR1";
/// An unreachable device is given up by BlueZ after 5 s, a slow one may need
/// longer. Beyond this, no answer is coming.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const A2DP_SINK: &str = "0000110b-0000-1000-8000-00805f9b34fb";

type Props = HashMap<String, OwnedValue>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Props>>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Device {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub paired: bool,
    pub connected: bool,
    pub battery: Option<u8>,
    pub rssi: Option<i16>,
    /// Can play audio from this machine.
    pub audio: bool,
    /// An audio stream to it is actually set up.
    pub transport: bool,
    /// Offers connecting over classic Bluetooth specifically.
    pub classic: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    /// Object path of the adapter, `None` when there is none.
    pub adapter: Option<String>,
    pub powered: bool,
    pub discovering: bool,
    pub devices: Vec<Device>,
}

impl Snapshot {
    fn device(&self, path: &str) -> Option<&Device> {
        self.devices.iter().find(|d| d.path == path)
    }
}

fn flag(p: &Props, key: &str) -> bool {
    p.get(key).and_then(|v| v.downcast_ref::<bool>().ok()).unwrap_or(false)
}

fn text(p: &Props, key: &str) -> Option<String> {
    p.get(key).and_then(|v| v.downcast_ref::<&str>().ok()).map(str::to_string)
}

fn has_uuid(p: &Props, uuid: &str) -> bool {
    match p.get("UUIDs").map(|v| &**v) {
        Some(Value::Array(a)) => a.iter().any(|v| matches!(v, Value::Str(s) if s.as_str() == uuid)),
        _ => false,
    }
}

fn parse(objects: &Objects) -> Snapshot {
    let mut snap = Snapshot::default();
    let mut adapters: Vec<_> = objects.iter().filter(|(_, i)| i.contains_key(ADAPTER)).collect();
    adapters.sort_by_key(|(p, _)| p.to_string());
    let Some((path, ifaces)) = adapters.first() else { return snap };
    let adapter = path.to_string();
    snap.powered = flag(&ifaces[ADAPTER], "Powered");
    snap.discovering = flag(&ifaces[ADAPTER], "Discovering");

    for (path, ifaces) in objects {
        let Some(p) = ifaces.get(DEVICE) else { continue };
        if !path.starts_with(&format!("{adapter}/")) {
            continue;
        }
        let paired = flag(p, "Paired");
        // Without a name BlueZ makes one up from the address. Such entries are
        // passing beacons; they only bury the device being looked for.
        let name = match text(p, "Name") {
            Some(n) => text(p, "Alias").unwrap_or(n),
            None if paired => text(p, "Alias").unwrap_or_default(),
            None => continue,
        };
        let prefix = format!("{}/", path.as_str());
        snap.devices.push(Device {
            path: path.to_string(),
            name: name.trim().to_string(),
            kind: text(p, "Icon").unwrap_or_default(),
            paired,
            connected: flag(p, "Connected"),
            battery: ifaces
                .get("org.bluez.Battery1")
                .and_then(|b| b.get("Percentage"))
                .and_then(|v| v.downcast_ref::<u8>().ok()),
            rssi: p.get("RSSI").and_then(|v| v.downcast_ref::<i16>().ok()),
            audio: has_uuid(p, A2DP_SINK),
            classic: ifaces.contains_key(BREDR),
            transport: objects
                .iter()
                .any(|(o, i)| o.starts_with(&prefix) && i.contains_key("org.bluez.MediaTransport1")),
        });
    }
    // Signal strength jitters constantly, so it only counts in coarse steps.
    snap.devices.sort_by_key(|d| {
        (!d.connected, !d.paired, -(d.rssi.unwrap_or(-120) / 15), d.name.to_lowercase(), d.path.clone())
    });
    snap.adapter = Some(adapter);
    snap
}

/// What the backend tells the window.
pub enum Update {
    Snapshot(Snapshot),
    /// Progress of a running operation.
    Progress(String),
    /// An operation ended; `Err` is shown as an error.
    Done(Result<String, String>),
    /// The agent shows something, and wants an answer if there is a sender.
    Prompt(String, Option<mpsc::Sender<bool>>),
}

#[derive(Clone)]
pub struct Bluez {
    conn: Connection,
}

impl Bluez {
    pub fn connect() -> zbus::Result<Self> {
        Ok(Self { conn: Connection::system()? })
    }

    pub fn snapshot(&self) -> zbus::Result<Snapshot> {
        let reply = self.conn.call_method(
            Some(BLUEZ),
            "/",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )?;
        Ok(parse(&reply.body().deserialize::<Objects>()?))
    }

    fn state(&self) -> Snapshot {
        self.snapshot().unwrap_or_default()
    }

    /// Sends a snapshot now and after every change, until `send` returns false.
    pub fn watch(&self, send: impl Fn(Snapshot) -> bool + Send + 'static) {
        let (tx, rx) = mpsc::channel::<()>();
        let _ = tx.send(());
        let conn = self.conn.clone();
        std::thread::spawn(move || {
            let rule = MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .sender(BLUEZ)
                .expect("valid bus name")
                .build();
            let Ok(signals) = MessageIterator::for_match_rule(rule, &conn, Some(256)) else { return };
            for _ in signals {
                if tx.send(()).is_err() {
                    return;
                }
            }
        });
        let this = self.clone();
        std::thread::spawn(move || {
            let mut last = None;
            // Without signals (bluetoothd restarting) look again now and then.
            while !matches!(
                rx.recv_timeout(Duration::from_secs(3)),
                Err(mpsc::RecvTimeoutError::Disconnected)
            ) {
                // Changes come in bursts; let one settle and fetch once.
                std::thread::sleep(Duration::from_millis(80));
                while rx.try_recv().is_ok() {}
                let snap = this.state();
                if last.as_ref() != Some(&snap) {
                    if !send(snap.clone()) {
                        return;
                    }
                    last = Some(snap);
                }
            }
        });
    }

    fn call(&self, path: &str, iface: &str, method: &str) -> zbus::Result<()> {
        self.conn.call_method(Some(BLUEZ), path, Some(iface), method, &()).map(drop)
    }

    /// Connects over the bearer that carries audio.
    ///
    /// Many headphones speak both classic Bluetooth and Low Energy. For those,
    /// plain `Device1.Connect` may pick Low Energy, which has no A2DP and, with
    /// the device out of reach, hangs for 46 s instead of failing after 5.
    fn connect_once(&self, dev: &Device) -> zbus::Result<()> {
        let iface = if dev.audio && dev.classic { BREDR } else { DEVICE };
        let (tx, rx) = mpsc::channel();
        let (this, path) = (self.clone(), dev.path.clone());
        std::thread::spawn(move || {
            let _ = tx.send(this.call(&path, iface, "Connect"));
        });
        rx.recv_timeout(CONNECT_TIMEOUT).unwrap_or_else(|_| {
            // Also cancels the pending attempt, so the next one is not "busy".
            let _ = self.call(&dev.path, DEVICE, "Disconnect");
            Err(zbus::Error::Failure("page-timeout".into()))
        })
    }

    fn set(&self, path: &str, iface: &str, prop: &str, value: bool) -> zbus::Result<()> {
        self.conn
            .call_method(
                Some(BLUEZ),
                path,
                Some("org.freedesktop.DBus.Properties"),
                "Set",
                &(iface, prop, Value::from(value)),
            )
            .map(drop)
    }

    fn wait(&self, timeout: Duration, cond: impl Fn(&Snapshot) -> bool) -> bool {
        let end = Instant::now() + timeout;
        loop {
            if cond(&self.state()) {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    // ── Operations. All of them block and belong on a worker thread. ────────

    pub fn set_powered(&self, on: bool) -> Result<String, String> {
        if !on {
            if let Some(a) = self.state().adapter {
                let _ = self.set(&a, ADAPTER, "Powered", false);
            }
            rfkill("block");
            return Ok("Bluetooth is off.".into());
        }
        // While rfkill blocks the adapter, powering on fails; and right after
        // unblocking, the adapter may take a moment to come back at all.
        rfkill("unblock");
        let mut err = "no adapter found".to_string();
        for _ in 0..15 {
            let s = self.state();
            if s.powered {
                return Ok(String::new());
            }
            if let Some(a) = s.adapter {
                if let Err(e) = self.set(&a, ADAPTER, "Powered", true) {
                    err = explain(&e);
                }
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        if self.state().powered { Ok(String::new()) } else { Err(format!("Could not turn on: {err}")) }
    }

    pub fn set_discovering(&self, on: bool) -> Result<String, String> {
        let Some(a) = self.state().adapter else { return Err("No Bluetooth adapter found.".into()) };
        let method = if on { "StartDiscovery" } else { "StopDiscovery" };
        match self.call(&a, ADAPTER, method) {
            Ok(()) => Ok(String::new()),
            Err(e) if on && !is_error(&e, "InProgress") => Err(format!("Could not scan: {}", explain(&e))),
            Err(_) => Ok(String::new()),
        }
    }

    pub fn connect_device(&self, dev: &Device, progress: &dyn Fn(String)) -> Result<String, String> {
        let is_connected =
            |s: &Snapshot| s.device(&dev.path).is_some_and(|d| d.connected);

        // Scanning and connecting compete for the one radio; a running scan is
        // the most common reason for a connection attempt to time out.
        let _ = self.set_discovering(false);

        if !dev.paired {
            progress(format!("Pairing with {}…", dev.name));
            if let Some(a) = self.state().adapter {
                let _ = self.set(&a, ADAPTER, "Pairable", true);
            }
            match self.call(&dev.path, DEVICE, "Pair") {
                Err(e) if !is_error(&e, "AlreadyExists") => {
                    return Err(format!("Pairing failed: {}", explain(&e)));
                }
                _ => {}
            }
        }
        // Trusted devices may reconnect on their own later.
        let _ = self.set(&dev.path, DEVICE, "Trusted", true);

        let mut why = "no answer".to_string();
        for attempt in 1..=3 {
            progress(match attempt {
                1 => format!("Connecting to {}…", dev.name),
                n => format!("Connecting to {}… ({n}/3)", dev.name),
            });
            // Headphones often connect by themselves the moment they are
            // switched on. Then our own attempt fails as "busy" although all is
            // well, so what counts is the state afterwards, not the reply.
            let patience = match self.connect_once(dev) {
                Ok(()) => 2,
                Err(e) => {
                    why = explain(&e);
                    if is_busy(&e) { 8 } else { 1 }
                }
            };
            if self.wait(Duration::from_secs(patience), is_connected) {
                if dev.audio && !self.ensure_audio(&dev.path) {
                    return Err(format!("{} is connected, but without sound. Press a to fix.", dev.name));
                }
                return Ok(format!("Connected to {}.", dev.name));
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        Err(format!("{}: {why}", dev.name))
    }

    /// Makes sure the audio profile came up along with the connection. When the
    /// headphones connect at the same moment as we do, BlueZ drops it ("a2dp-sink
    /// profile connect failed: Device or resource busy").
    fn ensure_audio(&self, path: &str) -> bool {
        let up = |s: &Snapshot| s.device(path).is_some_and(|d| d.transport);
        for _ in 0..2 {
            if self.wait(Duration::from_secs(4), up) {
                return true;
            }
            let _ = self.profile(path, "ConnectProfile");
        }
        self.wait(Duration::from_secs(3), up)
    }

    fn profile(&self, path: &str, method: &str) -> zbus::Result<()> {
        self.conn.call_method(Some(BLUEZ), path, Some(DEVICE), method, &(A2DP_SINK,)).map(drop)
    }

    /// Rebuilds the audio stream. After an unanswered request (typically while
    /// the headphones play from the phone) BlueZ keeps the old transport marked
    /// as taken and refuses it to PipeWire with "NotAuthorized" from then on:
    /// connected, but silent. Only a new transport helps.
    pub fn fix_audio(&self, dev: &Device, progress: &dyn Fn(String)) -> Result<String, String> {
        progress(format!("Restarting audio on {}…", dev.name));
        let gone = |s: &Snapshot| s.device(&dev.path).is_some_and(|d| !d.transport);
        if self.profile(&dev.path, "DisconnectProfile").is_ok()
            && self.wait(Duration::from_secs(4), gone)
        {
            std::thread::sleep(Duration::from_millis(500));
            let _ = self.profile(&dev.path, "ConnectProfile");
            if self.ensure_audio(&dev.path) {
                return Ok("Audio restarted.".into());
            }
        }
        progress(format!("Reconnecting {}…", dev.name));
        let _ = self.call(&dev.path, DEVICE, "Disconnect");
        std::thread::sleep(Duration::from_secs(2));
        self.connect_device(dev, progress)
    }

    pub fn disconnect_device(&self, dev: &Device, progress: &dyn Fn(String)) -> Result<String, String> {
        progress(format!("Disconnecting {}…", dev.name));
        let res = self.call(&dev.path, DEVICE, "Disconnect");
        if self.wait(Duration::from_secs(4), |s| s.device(&dev.path).is_none_or(|d| !d.connected)) {
            Ok(format!("Disconnected {}.", dev.name))
        } else {
            let why = res.err().map_or("still connected".into(), |e| explain(&e));
            Err(format!("{}: {why}", dev.name))
        }
    }

    pub fn forget(&self, dev: &Device) -> Result<String, String> {
        let Some(a) = self.state().adapter else { return Err("No Bluetooth adapter found.".into()) };
        let path = zbus::zvariant::ObjectPath::try_from(dev.path.as_str()).map_err(|e| e.to_string())?;
        self.conn
            .call_method(Some(BLUEZ), a.as_str(), Some(ADAPTER), "RemoveDevice", &(path,))
            .map(|_| format!("Forgot {}.", dev.name))
            .map_err(|e| format!("Could not forget {}: {}", dev.name, explain(&e)))
    }
}

fn rfkill(action: &str) {
    let _ = std::process::Command::new("rfkill").args([action, "bluetooth"]).status();
}

fn error_parts(e: &zbus::Error) -> (String, String) {
    match e {
        zbus::Error::MethodError(name, msg, _) => {
            (name.to_string(), msg.clone().unwrap_or_default())
        }
        zbus::Error::Failure(msg) => (String::new(), msg.clone()),
        other => (String::new(), other.to_string()),
    }
}

fn is_error(e: &zbus::Error, name: &str) -> bool {
    error_parts(e).0.ends_with(name)
}

fn is_busy(e: &zbus::Error) -> bool {
    let (name, msg) = error_parts(e);
    name.ends_with("InProgress") || msg.contains("busy") || msg.contains("in-progress")
}

/// Turns BlueZ's error names into something to act on.
fn explain(e: &zbus::Error) -> String {
    let (name, msg) = error_parts(e);
    explain_parts(&name, &msg)
}

fn explain_parts(name: &str, msg: &str) -> String {
    let has = |s: &str| msg.contains(s) || name.contains(s);
    if has("page-timeout") || has("Host is down") || has("ConnectionAttemptFailed") {
        "not reachable (switched on and nearby?)".into()
    } else if has("key-missing") || has("AuthenticationFailed") || has("AuthenticationRejected") {
        "it no longer knows this computer. Forget it (d) and pair again.".into()
    } else if has("AuthenticationTimeout") || has("NoReply") {
        "no answer. Is it in pairing mode?".into()
    } else if has("AuthenticationCanceled") {
        "canceled.".into()
    } else if has("profile-unavailable") {
        "it offers nothing this computer can use.".into()
    } else if has("NotReady") {
        "Bluetooth is off.".into()
    } else if has("ServiceUnknown") || has("NameHasNoOwner") {
        "the Bluetooth service is not running.".into()
    } else if has("busy") || has("InProgress") || has("in-progress") {
        "still busy, try again in a moment.".into()
    } else if !msg.is_empty() {
        msg.to_string()
    } else {
        name.rsplit('.').next().unwrap_or("unknown error").to_string()
    }
}

// ── Pairing agent ───────────────────────────────────────────────────────────

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
}

struct Agent {
    send: Box<dyn Fn(Update) + Send + Sync>,
}

impl Agent {
    fn show(&self, text: String) {
        (self.send)(Update::Prompt(text, None));
    }

    fn ask(&self, text: String) -> Result<(), AgentError> {
        let (tx, rx) = mpsc::channel();
        (self.send)(Update::Prompt(text, Some(tx)));
        match rx.recv_timeout(Duration::from_secs(30)) {
            Ok(true) => Ok(()),
            _ => Err(AgentError::Rejected("declined".into())),
        }
    }
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}
    fn cancel(&self) {}

    fn request_pin_code(&self, _device: OwnedObjectPath) -> String {
        // Only pre-2009 devices ask, and practically all of them mean this one.
        self.show("Using PIN 0000.".into());
        "0000".into()
    }

    fn display_pin_code(&self, _device: OwnedObjectPath, pincode: String) {
        self.show(format!("Type {pincode} on the device, then Enter."));
    }

    fn request_passkey(&self, _device: OwnedObjectPath) -> Result<u32, AgentError> {
        Err(AgentError::Rejected("not supported".into()))
    }

    fn display_passkey(&self, _device: OwnedObjectPath, passkey: u32, _entered: u16) {
        self.show(format!("Type {passkey:06} on the device, then Enter."));
    }

    fn request_confirmation(&self, _device: OwnedObjectPath, passkey: u32) -> Result<(), AgentError> {
        self.ask(format!("Does the device show {passkey:06}?  enter yes   esc no"))
    }

    fn request_authorization(&self, _device: OwnedObjectPath) -> Result<(), AgentError> {
        self.ask("Allow this device to pair?  enter yes   esc no".into())
    }

    fn authorize_service(&self, device: OwnedObjectPath, _uuid: String) -> Result<(), AgentError> {
        let known = Bluez::connect()
            .and_then(|b| b.snapshot())
            .is_ok_and(|s| s.device(device.as_str()).is_some_and(|d| d.paired));
        if known { Ok(()) } else { Err(AgentError::Rejected("not paired".into())) }
    }
}

/// Registers the pairing agent. It answers on its own connection because a
/// question to the user blocks that connection until it is answered. The agent
/// is gone when the returned connection is dropped.
pub fn register_agent(send: impl Fn(Update) + Send + Sync + 'static) -> zbus::Result<Connection> {
    const PATH: &str = "/org/silas/btmenu/agent";
    let conn = Connection::system()?;
    conn.object_server().at(PATH, Agent { send: Box::new(send) })?;
    let path = zbus::zvariant::ObjectPath::try_from(PATH)?;
    let manager = Some("org.bluez.AgentManager1");
    conn.call_method(Some(BLUEZ), "/org/bluez", manager, "RegisterAgent", &(&path, "KeyboardDisplay"))?;
    conn.call_method(Some(BLUEZ), "/org/bluez", manager, "RequestDefaultAgent", &(&path,))?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(items: Vec<(&str, Value<'static>)>) -> Props {
        items.into_iter().map(|(k, v)| (k.to_string(), v.try_into().unwrap())).collect()
    }

    fn object(path: &str, ifaces: Vec<(&str, Props)>) -> (OwnedObjectPath, HashMap<String, Props>) {
        (
            OwnedObjectPath::try_from(path).unwrap(),
            ifaces.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
        )
    }

    #[test]
    fn snapshot_sorts_and_filters() {
        let dev = |name: Option<&'static str>, paired: bool, connected: bool, rssi: i16| {
            let mut v = vec![
                ("Alias", Value::from(name.unwrap_or("AA-BB"))),
                ("Paired", Value::from(paired)),
                ("Connected", Value::from(connected)),
                ("RSSI", Value::from(rssi)),
                ("UUIDs", Value::from(vec![A2DP_SINK])),
            ];
            if let Some(n) = name {
                v.push(("Name", Value::from(n)));
            }
            props(v)
        };
        let objects: Objects = [
            object("/org/bluez/hci0", vec![(ADAPTER, props(vec![("Powered", Value::from(true))]))]),
            object("/org/bluez/hci0/dev_1", vec![(DEVICE, dev(Some("Far"), false, false, -90))]),
            object("/org/bluez/hci0/dev_2", vec![(DEVICE, dev(Some("Near"), false, false, -40))]),
            object("/org/bluez/hci0/dev_3", vec![(DEVICE, dev(None, false, false, -30))]),
            object("/org/bluez/hci0/dev_4", vec![(DEVICE, dev(Some("Paired"), true, false, -90))]),
            object("/org/bluez/hci0/dev_5", vec![
                (DEVICE, dev(Some("Active"), true, true, -90)),
                ("org.bluez.Battery1", props(vec![("Percentage", Value::from(80u8))])),
            ]),
            object("/org/bluez/hci0/dev_5/sep1/fd0", vec![("org.bluez.MediaTransport1", props(vec![]))]),
        ]
        .into_iter()
        .collect();
        let s = parse(&objects);
        assert!(s.powered);
        let names: Vec<_> = s.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Active", "Paired", "Near", "Far"]);
        assert_eq!(s.devices[0].battery, Some(80));
        assert!(s.devices[0].audio && s.devices[0].transport);
        assert!(!s.devices[1].transport);
    }

    #[test]
    fn no_adapter_is_an_empty_snapshot() {
        assert_eq!(parse(&Objects::new()), Snapshot::default());
    }

    #[test]
    fn errors_are_explained() {
        assert!(explain_parts("org.bluez.Error.Failed", "br-connection-page-timeout").contains("not reachable"));
        assert!(explain_parts("org.bluez.Error.AuthenticationFailed", "").contains("pair again"));
        assert_eq!(explain_parts("org.bluez.Error.Weird", ""), "Weird");
    }
}
