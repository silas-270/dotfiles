//! The little of Hyprland's IPC the splash needs.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Client {
    pub address: String,
    pub class: String,
    pub pid: i32,
    pub rect: (i32, i32, i32, i32),
    /// Its workspace is the one its monitor shows.
    pub on_screen: bool,
    pub floating: bool,
    /// Names the window for screen capture.
    pub stable_id: String,
}

fn socket(name: &str) -> Option<PathBuf> {
    let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    let run = std::env::var("XDG_RUNTIME_DIR").ok()?;
    Some(PathBuf::from(run).join("hypr").join(sig).join(name))
}

fn send(what: &str) -> Option<String> {
    let mut s = UnixStream::connect(socket(".socket.sock")?).ok()?;
    s.write_all(what.as_bytes()).ok()?;
    let mut out = String::new();
    s.read_to_string(&mut out).ok()?;
    Some(out)
}

fn request(what: &str) -> Option<serde_json::Value> {
    serde_json::from_str(&send(what)?).ok()
}

pub fn close_window(address: &str) {
    send(&format!("dispatch hl.dsp.window.close({{ window = 'address:0x{address}' }})"));
}

pub fn clients() -> Vec<Client> {
    let fetch = || -> Option<Vec<Client>> {
        let monitors = request("j/monitors")?;
        let shown: Vec<i64> =
            monitors.as_array()?.iter().filter_map(|m| m["activeWorkspace"]["id"].as_i64()).collect();
        Some(
            request("j/clients")?
                .as_array()?
                .iter()
                .filter_map(|c| {
                    let int = |key: &str, i: usize| c[key][i].as_i64().unwrap_or(0) as i32;
                    Some(Client {
                        address: c["address"].as_str()?.trim_start_matches("0x").to_string(),
                        class: c["class"].as_str()?.to_string(),
                        pid: c["pid"].as_i64()? as i32,
                        rect: (int("at", 0), int("at", 1), int("size", 0), int("size", 1)),
                        floating: c["floating"].as_bool().unwrap_or(false),
                        stable_id: c["stableId"].as_str().unwrap_or_default().to_string(),
                        on_screen: c["workspace"]["id"].as_i64().is_some_and(|w| shown.contains(&w)),
                    })
                })
                .collect(),
        )
    };
    fetch().unwrap_or_default()
}

/// Connects to the event stream. Done before the app is spawned so that no
/// window can open unseen.
pub fn events() -> Option<BufReader<UnixStream>> {
    UnixStream::connect(socket(".socket2.sock")?).ok().map(BufReader::new)
}

/// Events after which windows may be somewhere else on screen.
const CHANGES: [&str; 8] = [
    "workspace", "focusedmon", "activespecial", "movewindow", "changefloatingmode", "fullscreen",
    "monitoradded", "monitorremoved",
];

#[derive(Debug, PartialEq)]
pub enum Line<'a> {
    Opened { address: &'a str, class: &'a str },
    Closed(&'a str),
    /// A bar, menu or overlay, by its namespace.
    LayerOpened(&'a str),
    LayerClosed(&'a str),
    /// From launch-splash/hyprland.lua: what happens to the window `address`
    /// that takes the place of the placeholder `pid`.
    Told { what: &'a str, pid: i32, address: &'a str },
    Changed,
}

fn parse(line: &str) -> Option<Line<'_>> {
    let (name, data) = line.split_once(">>")?;
    match name {
        // ADDRESS,WORKSPACE,CLASS,TITLE
        "openwindow" => {
            let mut parts = data.splitn(4, ',');
            Some(Line::Opened { address: parts.next()?, class: parts.nth(1)? })
        }
        "closewindow" => Some(Line::Closed(data)),
        "openlayer" => Some(Line::LayerOpened(data)),
        "closelayer" => Some(Line::LayerClosed(data)),
        "custom" => {
            let mut parts = data.strip_prefix("launch-splash ")?.split(' ');
            let (what, pid) = (parts.next()?, parts.next()?.parse().ok()?);
            Some(Line::Told { what, pid, address: parts.next()?.trim_start_matches("0x") })
        }
        name => CHANGES.contains(&name).then_some(Line::Changed),
    }
}

pub fn for_each_line(events: BufReader<UnixStream>, mut f: impl FnMut(Line)) {
    for line in events.lines().map_while(Result::ok) {
        if let Some(line) = parse(&line) {
            f(line);
        }
    }
}

/// Ends the app started as `leader` (of its own session) with all it started.
pub fn terminate(leader: i32) {
    let pids = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    for pid in pids.filter_map(|d| d.file_name().to_str()?.parse::<i32>().ok()) {
        if unsafe { libc::getsid(pid) } == leader || descends_from(pid, leader) {
            unsafe { libc::kill(pid, libc::SIGTERM) };
        }
    }
}

/// Whether `pid` is `ancestor` or one of its descendants.
pub fn descends_from(mut pid: i32, ancestor: i32) -> bool {
    for _ in 0..32 {
        if pid == ancestor {
            return true;
        }
        if pid <= 1 {
            return false;
        }
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { return false };
        // The command name may contain spaces and parentheses; skip past it.
        let Some(ppid) = stat
            .rsplit_once(')')
            .and_then(|(_, r)| r.split_whitespace().nth(1))
            .and_then(|p| p.parse().ok())
        else {
            return false;
        };
        pid = ppid;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_events() {
        assert_eq!(
            parse("openwindow>>55aa,2,firefox,A, B"),
            Some(Line::Opened { address: "55aa", class: "firefox" })
        );
        assert_eq!(parse("closewindow>>55aa"), Some(Line::Closed("55aa")));
        assert_eq!(parse("workspace>>3"), Some(Line::Changed));
        assert_eq!(parse("openlayer>>rofi"), Some(Line::LayerOpened("rofi")));
        assert_eq!(
            parse("custom>>launch-splash placed 12 0x55aa"),
            Some(Line::Told { what: "placed", pid: 12, address: "55aa" })
        );
        assert_eq!(parse("custom>>something else"), None);
        assert_eq!(parse("activewindow>>a,b"), None);
    }

    #[test]
    fn own_process_descends_from_its_parent() {
        let me = std::process::id() as i32;
        assert!(descends_from(me, unsafe { libc::getppid() }));
        assert!(!descends_from(1, me));
    }
}
