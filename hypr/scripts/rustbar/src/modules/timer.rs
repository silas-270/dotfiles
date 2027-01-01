//! Countdown drawn as the centerpiece's border.
//!
//! The `timer` command writes "<start> <end>" (unix seconds) and pokes the
//! socket. The accent line then grows counterclockwise around the box and blinks
//! for a moment once it is complete.

use shell_common::paint::stroke_rect_share;
use shell_common::paths;
use shell_common::theme::ThemeConfig;
use std::time::{SystemTime, UNIX_EPOCH};
use tiny_skia::PixmapMut;

/// How long the border blinks after the end, in seconds.
const BLINK_SECS: f64 = 10.0;
/// Redraw granularity: about half a pixel on a typical centerpiece.
const STEPS: f64 = 1200.0;

#[derive(Default)]
pub struct TimerState {
    span: Option<(f64, f64)>,
    last_step: Option<i32>,
}

/// Share of the border to draw (0.0 = nothing, 1.0 = all the way round).
fn elapsed_at((start, end): (f64, f64), now: f64) -> Option<f64> {
    if now < end {
        Some(((now - start) / (end - start)).clamp(0.0, 1.0))
    } else if now < end + BLINK_SECS {
        Some(if (now - end).fract() < 0.5 { 1.0 } else { 0.0 })
    } else {
        None
    }
}

fn parse(text: &str) -> Option<(f64, f64)> {
    let mut nums = text.split_whitespace().map(|n| n.parse::<f64>().ok());
    let (start, end) = (nums.next()??, nums.next()??);
    (end > start).then_some((start, end))
}

impl TimerState {
    pub fn reload(&mut self) {
        self.span = std::fs::read_to_string(paths::timer_file()).ok().and_then(|t| parse(&t));
    }

    fn elapsed(&self) -> Option<f64> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs_f64();
        elapsed_at(self.span?, now)
    }

    /// Returns true when the line has visibly moved since the last call.
    pub fn tick(&mut self) -> bool {
        let step = self.elapsed().map(|e| (e * STEPS) as i32);
        let moved = step != self.last_step;
        self.last_step = step;
        moved
    }

    pub fn render(&self, pixmap: &mut PixmapMut, theme: &ThemeConfig, x: f32, y: f32, w: f32, h: f32) {
        if let Some(elapsed) = self.elapsed() {
            stroke_rect_share(pixmap, x, y, w, h, theme.accent_color, 2.0, elapsed as f32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_up_blinks_and_disappears() {
        let span = (100.0, 200.0);
        assert_eq!(elapsed_at(span, 100.0), Some(0.0));
        assert_eq!(elapsed_at(span, 150.0), Some(0.5));
        assert_eq!(elapsed_at(span, 200.2), Some(1.0));
        assert_eq!(elapsed_at(span, 200.7), Some(0.0));
        assert_eq!(elapsed_at(span, 211.0), None);
    }

    #[test]
    fn rejects_broken_files() {
        assert_eq!(parse("1.5 2.5\n"), Some((1.5, 2.5)));
        for bad in ["", "5", "a b", "2 1", "1 1"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }
}
