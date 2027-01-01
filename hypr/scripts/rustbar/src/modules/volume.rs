use shell_common::api::audio::get_volume_and_mute;
use crate::render::BarText;
use shell_common::font::FontCache;
use shell_common::theme::ThemeConfig;
use tiny_skia::PixmapMut;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Fallback for changes nobody announces (headphone buttons, pavucontrol).
/// The volume keys and the control center send `volume_update` instead.
const POLL_INTERVAL: Duration = Duration::from_secs(3);
/// How long the percentage stays visible after a change.
const SHOW_DURATION: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, Default)]
struct Snapshot {
    pct: u32,
    muted: bool,
    show_pct: bool,
}

static STATE: Mutex<Snapshot> = Mutex::new(Snapshot { pct: 0, muted: false, show_pct: false });
static REFRESH: OnceLock<Sender<()>> = OnceLock::new();
static SHOW_PERCENT: Mutex<bool> = Mutex::new(false);

fn read_volume() -> (u32, bool) {
    let (vol, muted) = get_volume_and_mute();
    ((vol * 100.0).round() as u32, muted)
}

/// Starts the thread that owns all volume reads, so `wpctl` never runs in the
/// render path. `redraw` is called whenever the module has to look different.
pub fn start(redraw: impl Fn() + Send + 'static) {
    let (tx, rx) = channel();
    if REFRESH.set(tx).is_err() {
        return;
    }
    std::thread::spawn(move || {
        let (pct, muted) = read_volume();
        *STATE.lock().unwrap() = Snapshot { pct, muted, show_pct: false };
        redraw();

        let mut next_poll = Instant::now() + POLL_INTERVAL;
        let mut hide_at: Option<Instant> = None;
        loop {
            let wake = hide_at.map_or(next_poll, |h| h.min(next_poll));
            let requested = match rx.recv_timeout(wake.saturating_duration_since(Instant::now())) {
                Ok(()) => {
                    // A held key queues several requests; one read covers them.
                    while rx.try_recv().is_ok() {}
                    true
                }
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => return,
            };

            let mut changed = false;
            if requested || Instant::now() >= next_poll {
                let (pct, muted) = read_volume();
                next_poll = Instant::now() + POLL_INTERVAL;
                let mut state = STATE.lock().unwrap();
                if (state.pct, state.muted) != (pct, muted) {
                    *state = Snapshot { pct, muted, show_pct: true };
                    hide_at = Some(Instant::now() + SHOW_DURATION);
                    changed = true;
                }
            }
            if hide_at.is_some_and(|h| Instant::now() >= h) {
                hide_at = None;
                STATE.lock().unwrap().show_pct = false;
                changed = true;
            }
            if changed {
                redraw();
            }
        }
    });
}

/// Reads the volume right away (socket message `volume_update`).
pub fn refresh() {
    if let Some(tx) = REFRESH.get() {
        let _ = tx.send(());
    }
}

pub fn render_volume(
    pixmap: &mut PixmapMut,
    font_cache: &mut FontCache,
    theme: &ThemeConfig,
    start_x: f32,
    top_y: f32,
    font_size: f32,
) -> f32 {
    let Snapshot { pct, muted, show_pct } = *STATE.lock().unwrap();
    let show_pct = show_pct || *SHOW_PERCENT.lock().unwrap();

    let icon = if muted {
        "󰝟"
    } else if pct == 0 {
        "󰕿"
    } else if pct < 50 {
        "󰖀"
    } else {
        "󰕾"
    };
    let text = if show_pct {
        format!("{} {}%", icon, pct)
    } else {
        icon.to_string()
    };

    font_cache.draw_module_box(pixmap, &text, start_x, top_y, font_size, theme.fg_muted, theme.border, false)
}

pub fn handle_click() {
    let mut show = SHOW_PERCENT.lock().unwrap();
    *show = !*show;
}
