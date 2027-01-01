//! The application list for rofi (`-modi "apps:launch-splash --rofi"`).
//!
//! rofi's own drun mode starts applications through GLib and offers no way to
//! put something in between, so this provides the same list as a script mode:
//! sorted by how often an application was started, searchable by the same words.

use crate::desktop::{all_entries, Entry};
use std::collections::HashMap;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn cache(name: &str) -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| shell_common::paths::home().join(".cache"))
        .join(name)
}

/// Lines of `<count> <id>`; rofi's drun history has the same shape, with
/// `.desktop` at the end of the id, and is where the counts start from.
fn parse_history(text: &str) -> HashMap<String, u64> {
    text.lines()
        .filter_map(|l| {
            let (count, id) = l.trim().split_once(' ')?;
            Some((id.trim_end_matches(".desktop").to_string(), count.parse().ok()?))
        })
        .collect()
}

fn load_history() -> HashMap<String, u64> {
    std::fs::read_to_string(cache("launch-splash.history"))
        .or_else(|_| std::fs::read_to_string(cache("rofi3.druncache")))
        .map(|t| parse_history(&t))
        .unwrap_or_default()
}

fn count(id: &str) {
    let mut history = load_history();
    *history.entry(id.to_string()).or_default() += 1;
    let text: String = history.iter().map(|(id, n)| format!("{n} {id}\n")).collect();
    // Written next to it and renamed, so a crash cannot leave half a file.
    let tmp = cache("launch-splash.history.new");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, cache("launch-splash.history"));
    }
}

fn row(e: &Entry) -> String {
    let clean = |s: &str| s.replace(['\0', '\x1f', '\n'], " ");
    let program = e.exec[0].rsplit('/').next().unwrap_or_default();
    format!(
        "{}\0icon\x1f{}\x1fmeta\x1f{} {}\x1finfo\x1f{}\n",
        clean(&e.name), clean(&e.icon), program, clean(&e.search), clean(&e.id),
    )
}

/// rofi runs this once for the list and once more with the chosen entry's id in
/// `ROFI_INFO`.
pub fn run() {
    let info = std::env::var("ROFI_INFO").unwrap_or_default();
    if std::env::var("ROFI_RETV").is_ok_and(|v| v == "1") && !info.is_empty() {
        count(&info);
        let Ok(me) = std::env::current_exe() else { return };
        let mut cmd = Command::new(me);
        cmd.args(["--id", &info]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        for var in ["ROFI_INFO", "ROFI_RETV", "ROFI_DATA", "ROFI_OUTSIDE"] {
            cmd.env_remove(var);
        }
        // Printing nothing closes rofi, which must not take the app with it.
        let _ = cmd.process_group(0).spawn();
        return;
    }

    let history = load_history();
    let mut entries: Vec<_> =
        all_entries().into_iter().filter(|e| e.visible && !e.name.is_empty()).collect();
    entries.sort_by_key(|e| {
        (std::cmp::Reverse(history.get(&e.id).copied().unwrap_or(0)), e.name.to_lowercase())
    });
    let mut out = String::from("\0prompt\x1f[ apps ]\n\0no-custom\x1ftrue\n");
    out.extend(entries.iter().map(row));
    let _ = std::io::stdout().write_all(out.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_history_formats() {
        let h = parse_history("12 firefox.desktop\n3 org.gnome.Loupe\nbroken\n");
        assert_eq!(h.get("firefox"), Some(&12));
        assert_eq!(h.get("org.gnome.Loupe"), Some(&3));
        assert_eq!(h.len(), 2);
    }
}
