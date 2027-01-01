//! What an app's window looked like last time, so the placeholder can match it.

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Shape {
    /// Size of the window if it floats, `None` if it is tiled.
    pub floating: Option<(u32, u32)>,
    /// A small loading or update window comes before the real one.
    pub loader: bool,
}

fn file() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| shell_common::paths::home().join(".cache"))
        .join("launch-splash.windows")
}

/// `<tiled | 300x200> [loader] <app id>`
fn parse(line: &str) -> Option<(&str, Shape)> {
    let (shape, rest) = line.split_once(' ')?;
    let (loader, id) = rest.strip_prefix("loader ").map_or((false, rest), |id| (true, id));
    let floating = match shape {
        "tiled" => None,
        size => {
            let (w, h) = size.split_once('x')?;
            Some((w.parse().ok().filter(|w| *w > 0)?, h.parse().ok().filter(|h| *h > 0)?))
        }
    };
    Some((id, Shape { floating, loader }))
}

fn line(id: &str, shape: Shape) -> String {
    let size = shape.floating.map_or("tiled".into(), |(w, h)| format!("{w}x{h}"));
    format!("{size} {}{id}\n", if shape.loader { "loader " } else { "" })
}

pub fn recall(id: &str) -> Shape {
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    text.lines().filter_map(parse).find(|(i, _)| *i == id).map(|(_, s)| s).unwrap_or_default()
}

pub fn remember(id: &str, shape: Shape) {
    if recall(id) == shape {
        return;
    }
    let old = std::fs::read_to_string(file()).unwrap_or_default();
    let mut text: String =
        old.lines().filter_map(parse).filter(|(i, _)| *i != id).map(|(i, s)| line(i, s)).collect();
    text += &line(id, shape);
    let tmp = file().with_extension("new");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, file());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_survive_a_round_trip() {
        for shape in [
            Shape::default(),
            Shape { floating: Some((300, 200)), loader: false },
            Shape { floating: None, loader: true },
        ] {
            let l = line("org.x.App", shape);
            assert_eq!(parse(l.trim_end()), Some(("org.x.App", shape)));
        }
        assert_eq!(parse("0x5 a"), None);
        assert_eq!(parse("rubbish"), None);
    }
}
