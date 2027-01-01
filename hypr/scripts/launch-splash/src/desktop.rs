//! Finding the desktop entry behind a command line, and its icon on disk.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    /// File stem of the .desktop file, e.g. `org.gnome.Loupe`.
    pub id: String,
    pub name: String,
    pub icon: String,
    pub wm_class: String,
    pub exec: Vec<String>,
    pub is_terminal_emulator: bool,
    /// Runs inside a terminal.
    pub terminal: bool,
    /// Working directory, if the entry asks for one.
    pub dir: String,
    /// Extra words the launcher search should find it by.
    pub search: String,
    /// Belongs in a menu on this desktop.
    pub visible: bool,
}

/// Splits a command line the way a desktop `Exec=` value is quoted.
pub fn split_words(s: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('\''), c) => cur.push(c),
            (_, '\\') => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                    in_word = true;
                }
            }
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                in_word = true;
            }
            (None, c) if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            (None, c) => {
                cur.push(c);
                in_word = true;
            }
        }
    }
    if in_word {
        words.push(cur);
    }
    words
}

/// Drops `%u`-style field codes, which launchers substitute or remove.
fn without_field_codes(words: Vec<String>) -> Vec<String> {
    words
        .into_iter()
        .filter(|w| !(w.len() == 2 && w.starts_with('%')) && !w.is_empty())
        .collect()
}

pub fn parse_entry(id: &str, text: &str) -> Option<Entry> {
    let mut e = Entry { id: id.to_string(), visible: true, ..Default::default() };
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "Hyprland".into());
    let ours = |list: &str| list.split(';').any(|d| !d.is_empty() && desktops.split(':').any(|o| o == d));
    let mut in_main = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else { continue };
        let val = val.trim();
        match key.trim() {
            "Name" => e.name = val.to_string(),
            "Icon" => e.icon = val.to_string(),
            "StartupWMClass" => e.wm_class = val.to_string(),
            "Exec" => {
                e.exec = without_field_codes(split_words(val));
                // Our own overrides (link-apps.sh): `app-open.sh <id> <command>`.
                if e.exec.len() > 2 && basename(&e.exec[0]) == "app-open.sh" {
                    e.exec.drain(..2);
                }
            }
            "Categories" => {
                e.is_terminal_emulator = val.split(';').any(|c| c == "TerminalEmulator");
                e.search += &format!(" {}", val.replace(';', " "));
            }
            "GenericName" | "Keywords" => e.search += &format!(" {}", val.replace(';', " ")),
            "Terminal" => e.terminal = val == "true",
            "Path" => e.dir = val.to_string(),
            "Type" if val != "Application" => e.visible = false,
            "NoDisplay" | "Hidden" if val == "true" => e.visible = false,
            "OnlyShowIn" if !ours(val) => e.visible = false,
            "NotShowIn" if ours(val) => e.visible = false,
            "TryExec" if !on_path(val) => e.visible = false,
            _ => {}
        }
    }
    (!e.exec.is_empty()).then_some(e)
}

fn on_path(program: &str) -> bool {
    if program.starts_with('/') {
        return Path::new(program).is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file()))
}

fn basename(s: &str) -> &str {
    s.rsplit('/').next().unwrap_or(s)
}

/// 2 = same command line, 1 = same program launched without arguments.
fn match_quality(entry: &Entry, argv: &[String]) -> u8 {
    if entry.exec == argv {
        2
    } else if argv.len() == 1 && basename(&entry.exec[0]) == basename(&argv[0]) {
        1
    } else {
        0
    }
}

fn data_dirs() -> Vec<PathBuf> {
    let home = shell_common::paths::home();
    let mut dirs = vec![std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"))];
    let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let sys = if sys.is_empty() { "/usr/local/share:/usr/share".to_string() } else { sys };
    dirs.extend(sys.split(':').filter(|d| !d.is_empty()).map(PathBuf::from));
    dirs
}

/// Collects `(id, path)` of the desktop files below `dir`. Subdirectories
/// become part of the id, joined with dashes, as the specification says.
fn collect(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for f in rd.flatten() {
        let path = f.path();
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
        if path.extension().is_some_and(|e| e == "desktop") {
            out.push((format!("{prefix}{stem}"), path));
        } else if path.is_dir() && !path.is_symlink() {
            collect(&path, &format!("{prefix}{stem}-"), out);
        }
    }
}

/// Every installed entry, the user's own versions replacing the system's.
pub fn all_entries() -> Vec<Entry> {
    let mut files = Vec::new();
    for dir in data_dirs() {
        collect(&dir.join("applications"), "", &mut files);
    }
    let mut seen = std::collections::HashSet::new();
    files
        .into_iter()
        .filter(|(id, _)| seen.insert(id.clone()))
        .filter_map(|(id, path)| parse_entry(&id, &std::fs::read_to_string(path).ok()?))
        .collect()
}

pub fn find_entry(argv: &[String]) -> Option<Entry> {
    let argv = without_field_codes(argv.to_vec());
    let mut best: Option<Entry> = None;
    for entry in all_entries() {
        match match_quality(&entry, &argv) {
            2 => return Some(entry),
            1 if best.is_none() => best = Some(entry),
            _ => {}
        }
    }
    best
}

/// Best icon file for a name: the user's Papirus theme first, then hicolor.
pub fn find_icon(name: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|p| p.is_file());
    }
    const SIZES: [&str; 9] = [
        "scalable", "128x128", "96x96", "64x64", "256x256", "512x512", "48x48", "32x32", "24x24",
    ];
    let dirs = data_dirs();
    for theme in ["Papirus-Dark", "Papirus", "hicolor", "breeze-dark", "Adwaita"] {
        for dir in &dirs {
            let root = dir.join("icons").join(theme);
            if !root.is_dir() {
                continue;
            }
            for size in SIZES {
                if let Some(p) = with_ext(&root.join(size).join("apps"), name) {
                    return Some(p);
                }
            }
        }
    }
    dirs.iter().find_map(|d| with_ext(&d.join("pixmaps"), name))
}

fn with_ext(dir: &Path, name: &str) -> Option<PathBuf> {
    ["svg", "png"].iter().map(|e| dir.join(format!("{name}.{e}"))).find(|p| p.is_file())
}

impl Entry {
    /// The window classes, in lower case, that plausibly belong to this app.
    pub fn classes(&self) -> Vec<String> {
        let id = self.id.to_lowercase();
        let mut all = vec![
            self.wm_class.to_lowercase(),
            id.rsplit('.').next().unwrap_or_default().to_string(),
            id,
            basename(&self.exec[0]).to_lowercase(),
            self.name.to_lowercase(),
        ];
        all.retain(|c| !c.is_empty());
        all
    }

    pub fn owns_class(&self, class: &str) -> bool {
        self.classes().contains(&class.to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn splits_quotes_and_escapes() {
        assert_eq!(split_words(r#"a "b c" 'd e' f\ g """#), argv(&["a", "b c", "d e", "f g", ""]));
    }

    #[test]
    fn only_the_main_group_counts() {
        let e = parse_entry("firefox", "[Desktop Entry]\nName=Firefox\nExec=/usr/lib/firefox/firefox %u\nIcon=firefox\n[Desktop Action new]\nName=New\nExec=other\n").unwrap();
        assert_eq!(e.name, "Firefox");
        assert_eq!(e.exec, argv(&["/usr/lib/firefox/firefox"]));
    }

    #[test]
    fn arguments_must_match_unless_there_are_none() {
        let e = parse_entry("chrome", "[Desktop Entry]\nExec=/usr/bin/chrome %U\n").unwrap();
        assert_eq!(match_quality(&e, &argv(&["/usr/bin/chrome"])), 2);
        assert_eq!(match_quality(&e, &argv(&["chrome"])), 1);
        assert_eq!(match_quality(&e, &argv(&["chrome", "--version"])), 0);
    }

    #[test]
    fn hidden_entries_are_not_shown() {
        let visible = |extra: &str| {
            parse_entry("x", &format!("[Desktop Entry]\nType=Application\nExec=x\n{extra}\n")).unwrap().visible
        };
        assert!(visible(""));
        assert!(visible("NoDisplay=false"));
        assert!(!visible("NoDisplay=true"));
        assert!(!visible("Hidden=true"));
        assert!(!visible("OnlyShowIn=SomeOtherDesktop;"));
        assert!(!visible("TryExec=/nonexistent/program"));
    }

    #[test]
    fn overrides_show_the_real_command() {
        let e = parse_entry("x", "[Desktop Entry]\nExec=/a/app-open.sh x /usr/lib/x/x --new %u\n").unwrap();
        assert_eq!(e.exec, argv(&["/usr/lib/x/x", "--new"]));
    }

    #[test]
    fn class_matching() {
        let e = parse_entry("org.xfce.Thunar", "[Desktop Entry]\nName=Files\nExec=thunar\nStartupWMClass=Xyz\n").unwrap();
        for c in ["thunar", "Thunar", "xyz", "org.xfce.Thunar", "files"] {
            assert!(e.owns_class(c), "{c}");
        }
        assert!(!e.owns_class("firefox"));
        assert!(!e.owns_class(""));
    }
}
