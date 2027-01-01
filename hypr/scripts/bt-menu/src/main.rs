//! bt-menu - the Bluetooth menu behind the bar's Bluetooth icon.
//!
//! Looks like the rofi menus (see rofi/connections-menu.rasi) but stays open and
//! live: devices appear, connect and drop out while you watch, and a slow
//! operation never makes the menu disappear.

mod bluez;

use bluez::{Bluez, Device, Snapshot, Update};
use shell_common::font::{FontCache, FontWeight};
use shell_common::paint::{fill_rect, stroke_rect};
use shell_common::theme::ThemeConfig;
use shell_common::{paths, wayland};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_keyboard, delegate_layer, delegate_output, delegate_pointer,
    delegate_registry, delegate_seat, delegate_shm,
    output::{OutputHandler, OutputState},
    reexports::calloop_wayland_source::WaylandSource,
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers},
        pointer::{
            CursorIcon, PointerEvent, PointerEventKind, PointerHandler, ThemeSpec, ThemedPointer,
        },
        Capability, SeatHandler, SeatState,
    },
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};
use std::io::Write;
use std::sync::mpsc;
use std::time::Duration;
use tiny_skia::{Color, PixmapMut};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface},
    Connection, QueueHandle,
};

// Geometry and type size follow rofi/connections-menu.rasi.
const WIDTH: f32 = 520.0;
const PAD: f32 = 12.0;
const GAP: f32 = 10.0;
const BORDER: f32 = 2.0;
const FONT: f32 = 21.0;
const SMALL: f32 = 17.0;
const HEAD_H: f32 = 44.0;
const LINE_H: f32 = 28.0;
const ROW_H: f32 = 36.0;
const ROW_GAP: f32 = 4.0;
const MAX_ROWS: usize = 10;

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Info,
    Error,
}

struct Menu {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    compositor: CompositorState,
    shm: Shm,
    pool: SlotPool,
    layer: LayerSurface,
    pointer: Option<ThemedPointer>,
    size: (u32, u32),
    configured: bool,
    needs_draw: bool,
    quit: bool,

    font: FontCache,
    bold: FontCache,
    theme: ThemeConfig,

    bluez: Bluez,
    updates: calloop::channel::Sender<Update>,
    snap: Snapshot,
    loaded: bool,
    /// Path of the selected device, so the selection survives reordering.
    selected: Option<String>,
    scroll: usize,
    message: Option<(String, Tone)>,
    /// An operation is running; further ones wait until it is done.
    busy: bool,
    question: Option<mpsc::Sender<bool>>,
    /// Device whose removal was requested once and needs confirming.
    forgetting: Option<String>,
    /// Row rectangles of the last frame: (top, device index).
    rows: Vec<(f32, usize)>,
    panel: (f32, f32, f32, f32),
}

fn icon_for(kind: &str) -> &'static str {
    match kind {
        k if k.starts_with("audio-head") => "󰋋",
        k if k.starts_with("audio") => "󰓃",
        "input-keyboard" => "󰌌",
        "input-mouse" | "input-tablet" => "󰍽",
        "input-gaming" => "󰊴",
        "phone" => "󰏲",
        "computer" => "󰌢",
        k if k.starts_with("video") => "󰍹",
        _ => "󰂯",
    }
}

fn state_label(d: &Device) -> String {
    match (d.connected, d.battery) {
        (true, Some(b)) => format!("connected · {b}%"),
        (true, None) => "connected".into(),
        (false, _) if d.paired => "paired".into(),
        _ => String::new(),
    }
}

/// Greedy word wrap for a monospaced font.
fn wrap(text: &str, columns: usize) -> Vec<String> {
    let mut lines: Vec<String> = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().unwrap();
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > columns {
            lines.push(word.to_string());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn shorten(text: &str, columns: usize) -> String {
    if text.chars().count() <= columns {
        return text.to_string();
    }
    let mut s: String = text.chars().take(columns.saturating_sub(1)).collect();
    s.push('…');
    s
}

fn with_alpha(mut c: Color, a: f32) -> Color {
    c.set_alpha(a);
    c
}

impl Menu {
    // ── State ───────────────────────────────────────────────────────────────

    fn selected_index(&self) -> usize {
        self.selected
            .as_ref()
            .and_then(|p| self.snap.devices.iter().position(|d| &d.path == p))
            .unwrap_or(0)
    }

    fn current(&self) -> Option<Device> {
        self.snap.devices.get(self.selected_index()).cloned()
    }

    fn select(&mut self, index: usize) {
        if let Some(d) = self.snap.devices.get(index) {
            if self.selected.as_ref() != Some(&d.path) {
                self.selected = Some(d.path.clone());
                self.forgetting = None;
                self.needs_draw = true;
            }
        }
        self.keep_visible();
    }

    fn keep_visible(&mut self) {
        let i = self.selected_index();
        if i < self.scroll {
            self.scroll = i;
        } else if i >= self.scroll + MAX_ROWS {
            self.scroll = i + 1 - MAX_ROWS;
        }
        self.scroll = self.scroll.min(self.snap.devices.len().saturating_sub(MAX_ROWS));
    }

    fn step(&mut self, delta: isize) {
        let n = self.snap.devices.len() as isize;
        if n > 0 {
            self.select((self.selected_index() as isize + delta).rem_euclid(n) as usize);
        }
    }

    fn say(&mut self, text: impl Into<String>, tone: Tone) {
        let text = text.into();
        self.message = (!text.is_empty()).then_some((text, tone));
        self.needs_draw = true;
    }

    fn update(&mut self, update: Update) {
        match update {
            Update::Snapshot(snap) => {
                let bar_relevant = |s: &Snapshot| {
                    let c: Vec<_> = s.devices.iter().filter(|d| d.connected).cloned()
                        .map(|d| (d.path, d.battery)).collect();
                    (s.powered, c)
                };
                if self.loaded && bar_relevant(&snap) != bar_relevant(&self.snap) {
                    notify_bar();
                }
                let first = !self.loaded;
                self.snap = snap;
                self.loaded = true;
                if self.selected.is_none() || self.current().is_none() {
                    self.selected = self.snap.devices.first().map(|d| d.path.clone());
                }
                self.keep_visible();
                // Nothing known yet: whoever opens this wants to pair something.
                // Otherwise scanning waits for a key press, because it disturbs
                // both running audio and a device that is just reconnecting.
                if first && self.snap.powered && self.snap.devices.iter().all(|d| !d.paired) {
                    self.scan(true);
                }
            }
            Update::Progress(text) => self.say(text, Tone::Info),
            Update::Done(result) => {
                self.busy = false;
                self.question = None;
                match result {
                    Ok(t) => self.say(t, Tone::Info),
                    Err(t) => self.say(t, Tone::Error),
                }
            }
            Update::Prompt(text, answer) => {
                self.question = answer;
                self.say(text, Tone::Info);
            }
        }
        self.needs_draw = true;
    }

    /// Runs an operation on a worker thread; its result arrives as `Done`.
    fn run(&mut self, op: impl FnOnce(&Bluez, &dyn Fn(String)) -> Result<String, String> + Send + 'static) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.forgetting = None;
        let bluez = self.bluez.clone();
        let tx = self.updates.clone();
        std::thread::spawn(move || {
            let progress = |t: String| {
                let _ = tx.send(Update::Progress(t));
            };
            let result = op(&bluez, &progress);
            let _ = tx.send(Update::Done(result));
        });
    }

    fn scan(&mut self, on: bool) {
        self.run(move |b, _| b.set_discovering(on));
    }

    fn activate(&mut self) {
        if !self.snap.powered {
            return self.toggle_power();
        }
        let Some(dev) = self.current() else { return self.scan(true) };
        self.run(move |b, p| {
            if dev.connected { b.disconnect_device(&dev, p) } else { b.connect_device(&dev, p) }
        });
    }

    fn toggle_power(&mut self) {
        let on = !self.snap.powered;
        self.run(move |b, p| {
            if on {
                p("Turning on…".into());
            }
            b.set_powered(on)
        });
    }

    fn forget(&mut self) {
        let Some(dev) = self.current().filter(|d| d.paired && !self.busy) else { return };
        if self.forgetting.as_ref() == Some(&dev.path) {
            self.run(move |b, _| b.forget(&dev));
        } else {
            self.say(format!("Forget {}? Press d again.", dev.name), Tone::Error);
            self.forgetting = Some(dev.path);
        }
    }

    fn fix_audio(&mut self) {
        match self.snap.devices.iter().find(|d| d.connected && d.audio).cloned() {
            Some(dev) => self.run(move |b, p| b.fix_audio(&dev, p)),
            None => self.say("No headphones or speakers connected.", Tone::Info),
        }
    }

    fn key(&mut self, key: Keysym) {
        if let Some(answer) = self.question.take() {
            match key {
                Keysym::Return | Keysym::KP_Enter | Keysym::y => {
                    let _ = answer.send(true);
                    self.say("Pairing…", Tone::Info);
                }
                Keysym::Escape | Keysym::n => {
                    let _ = answer.send(false);
                }
                _ => self.question = Some(answer),
            }
            return;
        }
        match key {
            Keysym::Escape | Keysym::q => self.quit = true,
            Keysym::Down | Keysym::Tab | Keysym::j => self.step(1),
            Keysym::Up | Keysym::ISO_Left_Tab | Keysym::k => self.step(-1),
            Keysym::Return | Keysym::KP_Enter | Keysym::space => self.activate(),
            // r, d and x also cover the old menu's alt+r, alt+d and alt+x.
            Keysym::s | Keysym::r if self.snap.powered => self.scan(!self.snap.discovering),
            Keysym::d | Keysym::Delete => self.forget(),
            Keysym::a => self.fix_audio(),
            Keysym::x => self.toggle_power(),
            _ => {}
        }
    }

    // ── Drawing ─────────────────────────────────────────────────────────────

    fn hints(&self) -> &'static str {
        if self.question.is_some() {
            "enter yes   esc no"
        } else if !self.snap.powered {
            "enter turn on   esc close"
        } else if self.snap.devices.iter().any(|d| d.connected && d.audio) {
            "s scan   d forget   a fix audio   x turn off"
        } else {
            "s scan   d forget   x turn off   esc close"
        }
    }

    fn body_text(&self) -> Option<&'static str> {
        if !self.loaded {
            Some("…")
        } else if self.snap.adapter.is_none() {
            Some("No Bluetooth adapter found.")
        } else if !self.snap.powered {
            Some("Bluetooth is off.")
        } else if self.snap.devices.is_empty() {
            Some(if self.snap.discovering { "Looking for devices…" } else { "No devices. Press s to scan." })
        } else {
            None
        }
    }

    fn draw(&mut self) {
        let (w, h) = self.size;
        let body = self.body_text();
        let selected = self.selected_index();
        let hints = self.hints();
        let (buffer, canvas, mut pixmap) = match wayland::acquire(&mut self.pool, w, h) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("[bt-menu] cannot draw: {e}");
                return;
            }
        };
        let theme = self.theme;
        let inner_w = WIDTH - 2.0 * PAD;
        let columns = |font: &mut FontCache, size: f32, w: f32| (w / font.measure_text("0", size)) as usize;

        let msg_cols = columns(&mut self.font, FONT, inner_w - 20.0);
        let msg = self.message.as_ref().map(|(t, tone)| (wrap(t, msg_cols), *tone));
        let shown = if body.is_some() { 0 } else { self.snap.devices.len().min(MAX_ROWS) };

        let msg_h = msg.as_ref().map_or(0.0, |(l, _)| l.len() as f32 * LINE_H + 12.0 + GAP);
        let list_h = if shown == 0 { ROW_H } else { shown as f32 * (ROW_H + ROW_GAP) - ROW_GAP };
        let height = PAD + HEAD_H + GAP + msg_h + list_h + GAP + 22.0 + PAD;
        let x0 = ((w as f32 - WIDTH) / 2.0).round();
        // Fixed top edge, so the panel does not jump as devices appear.
        let y0 = (h as f32 * 0.26).min((h as f32 - height) / 2.0).max(0.0).round();
        self.panel = (x0, y0, WIDTH, height);

        let pm = &mut pixmap.as_mut();
        fill_rect(pm, x0, y0, WIDTH, height, theme.bg_base);
        stroke_rect(pm, x0, y0, WIDTH, height, theme.border, BORDER);
        let x = x0 + PAD;
        let mut y = y0 + PAD;

        // Header
        boxed(pm, x, y, inner_w, HEAD_H, theme.border);
        let ty = centered(&mut self.bold, FONT, y, HEAD_H);
        self.bold.draw_text(pm, "[ bluetooth ]", x + 12.0, ty, FONT, theme.accent_color);
        let status = if self.busy {
            "working…"
        } else if self.snap.discovering {
            "scanning…"
        } else {
            ""
        };
        let sw = self.font.measure_text(status, SMALL);
        let sy = centered(&mut self.font, SMALL, y, HEAD_H);
        self.font.draw_text(pm, status, x + inner_w - 12.0 - sw, sy, SMALL, theme.fg_muted);
        y += HEAD_H + GAP;

        // Message
        if let Some((lines, tone)) = &msg {
            let mh = lines.len() as f32 * LINE_H + 12.0;
            let color = if *tone == Tone::Error { theme.danger } else { theme.text_color };
            boxed(pm, x, y, inner_w, mh, if *tone == Tone::Error { theme.danger } else { theme.inner_border });
            for (i, line) in lines.iter().enumerate() {
                let ly = centered(&mut self.font, FONT, y + 6.0 + i as f32 * LINE_H, LINE_H);
                self.font.draw_text(pm, line, x + 10.0, ly, FONT, color);
            }
            y += mh + GAP;
        }

        // Devices
        self.rows.clear();
        if let Some(text) = body {
            let ly = centered(&mut self.font, FONT, y, ROW_H);
            self.font.draw_text(pm, text, x + 10.0, ly, FONT, theme.fg_muted);
        }
        for i in self.scroll..self.scroll + shown {
            let Some(d) = self.snap.devices.get(i) else { break };
            let ry = y + (i - self.scroll) as f32 * (ROW_H + ROW_GAP);
            self.rows.push((ry, i));
            let (fg, dim) = if i == selected {
                fill_rect(pm, x, ry, inner_w, ROW_H, theme.accent_color);
                (theme.bg_base, theme.bg_base)
            } else if d.connected {
                fill_rect(pm, x, ry, inner_w, ROW_H, with_alpha(theme.accent_color, 0.25));
                (theme.accent_color, theme.accent_color)
            } else {
                (theme.text_color, theme.fg_muted)
            };
            let label = state_label(d);
            let lw = self.font.measure_text(&label, SMALL);
            let ly = centered(&mut self.font, SMALL, ry, ROW_H);
            self.font.draw_text(pm, &label, x + inner_w - 10.0 - lw, ly, SMALL, dim);
            let ny = centered(&mut self.font, FONT, ry, ROW_H);
            self.font.draw_text(pm, icon_for(&d.kind), x + 10.0, ny, FONT, fg);
            let cols = columns(&mut self.font, FONT, inner_w - 40.0 - 24.0 - lw);
            self.font.draw_text(pm, &shorten(&d.name, cols), x + 40.0, ny, FONT, fg);
        }
        y += list_h + GAP;

        self.font.draw_text(pm, hints, x + 2.0, y, SMALL, theme.fg_muted);

        wayland::present(&buffer, canvas, self.layer.wl_surface(), &pixmap, w, h);
        self.needs_draw = false;
    }

    fn row_at(&self, x: f64, y: f64) -> Option<usize> {
        let (px, _, pw, _) = self.panel;
        let (x, y) = (x as f32, y as f32);
        if x < px + PAD || x > px + pw - PAD {
            return None;
        }
        self.rows.iter().find(|(top, _)| y >= *top && y < top + ROW_H).map(|(_, i)| *i)
    }

    fn inside(&self, x: f64, y: f64) -> bool {
        let (px, py, pw, ph) = self.panel;
        let (x, y) = (x as f32, y as f32);
        x >= px && x < px + pw && y >= py && y < py + ph
    }
}

fn boxed(pm: &mut PixmapMut, x: f32, y: f32, w: f32, h: f32, border: Color) {
    fill_rect(pm, x, y, w, h, with_alpha(border, border.alpha() * 0.25));
    stroke_rect(pm, x, y, w, h, border, BORDER);
}

fn centered(font: &mut FontCache, size: f32, y: f32, h: f32) -> f32 {
    y + (h - font.text_height(size)) / 2.0
}

/// Tells rustbar to refresh its Bluetooth icon now instead of at the next poll.
fn notify_bar() {
    if let Ok(mut s) = std::os::unix::net::UnixStream::connect(paths::rustbar_socket()) {
        let _ = s.write_all(b"bt_update");
    }
}

/// Only one menu at a time. The lock lasts as long as the returned file.
fn single_instance() -> Option<std::fs::File> {
    use std::os::fd::AsRawFd;
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let file = std::fs::File::create(format!("{dir}/bt-menu.lock")).ok()?;
    (unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0).then_some(file)
}

fn main() {
    let Some(_lock) = single_instance() else { return };
    if let Err(e) = run() {
        eprintln!("[bt-menu] {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let bluez = Bluez::connect()?;
    let conn = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init(&conn)?;
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh)?;
    let layer_shell = LayerShell::bind(&globals, &qh)?;
    let shm = Shm::bind(&globals, &qh)?;

    // Covers the screen so that a click next to the menu closes it.
    let layer = layer_shell.create_layer_surface(
        &qh,
        compositor.create_surface(&qh),
        Layer::Overlay,
        Some("bt-menu"),
        None,
    );
    layer.set_anchor(Anchor::all());
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.commit();

    let (tx, rx) = calloop::channel::channel::<Update>();
    let snap_tx = tx.clone();
    bluez.watch(move |s| snap_tx.send(Update::Snapshot(s)).is_ok());
    let agent_tx = tx.clone();
    let _agent = bluez::register_agent(move |u| {
        let _ = agent_tx.send(u);
    })
    .inspect_err(|e| eprintln!("[bt-menu] no pairing agent: {e}"));

    let mut menu = Menu {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        compositor,
        pool: SlotPool::new(1920 * 1080 * 4, &shm)?,
        shm,
        layer,
        pointer: None,
        size: (1920, 1080),
        configured: false,
        needs_draw: true,
        quit: false,
        font: FontCache::new(FontWeight::Regular),
        bold: FontCache::new(FontWeight::Medium),
        theme: ThemeConfig::load(),
        bluez,
        updates: tx,
        snap: Snapshot::default(),
        loaded: false,
        selected: None,
        scroll: 0,
        message: None,
        busy: false,
        question: None,
        forgetting: None,
        rows: Vec::new(),
        panel: (0.0, 0.0, 0.0, 0.0),
    };

    let mut event_loop: calloop::EventLoop<Menu> = calloop::EventLoop::try_new()?;
    WaylandSource::new(conn, queue).insert(event_loop.handle())?;
    event_loop.handle().insert_source(rx, |event, _, menu: &mut Menu| {
        if let calloop::channel::Event::Msg(update) = event {
            menu.update(update);
        }
    })?;

    while !menu.quit {
        event_loop.dispatch(None::<Duration>, &mut menu)?;
        if menu.configured && menu.needs_draw {
            menu.draw();
        }
    }
    Ok(())
}

// ── Wayland plumbing ────────────────────────────────────────────────────────

impl LayerShellHandler for Menu {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.quit = true;
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface, c: LayerSurfaceConfigure, _: u32) {
        if c.new_size.0 > 0 && c.new_size.1 > 0 {
            self.size = c.new_size;
        }
        self.configured = true;
        self.needs_draw = true;
    }
}

impl SeatHandler for Menu {
    fn seat_state(&mut self) -> &mut SeatState { &mut self.seat_state }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Keyboard {
            let _ = self.seat_state.get_keyboard(qh, &seat, None);
        }
        if cap == Capability::Pointer && self.pointer.is_none() {
            let surface = self.compositor.create_surface(qh);
            self.pointer = self
                .seat_state
                .get_pointer_with_theme(qh, &seat, self.shm.wl_shm(), surface, ThemeSpec::System)
                .ok();
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, _: Capability) {}
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for Menu {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {}
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {}
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        self.key(event.keysym);
    }
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: Modifiers, _: u32) {}
}

impl PointerHandler for Menu {
    fn pointer_frame(&mut self, conn: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for event in events {
            let (x, y) = event.position;
            match event.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    let row = self.row_at(x, y);
                    if let Some(p) = &self.pointer {
                        let icon = if row.is_some() { CursorIcon::Pointer } else { CursorIcon::Default };
                        let _ = p.set_cursor(conn, icon);
                    }
                    if let (Some(i), PointerEventKind::Motion { .. }) = (row, &event.kind) {
                        self.select(i);
                    }
                }
                PointerEventKind::Press { button: 0x110, .. } => {
                    if let Some(i) = self.row_at(x, y) {
                        self.select(i);
                        self.activate();
                    } else if !self.inside(x, y) {
                        self.quit = true;
                    } else if !self.snap.powered {
                        self.activate();
                    }
                }
                PointerEventKind::Axis { vertical, .. } if vertical.absolute != 0.0 => {
                    self.step(if vertical.absolute > 0.0 { 1 } else { -1 });
                }
                _ => {}
            }
        }
    }
}

impl CompositorHandler for Menu {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for Menu {
    fn output_state(&mut self) -> &mut OutputState { &mut self.output_state }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for Menu {
    fn shm_state(&mut self) -> &mut Shm { &mut self.shm }
}

impl ProvidesRegistryState for Menu {
    fn registry(&mut self) -> &mut RegistryState { &mut self.registry_state }
    registry_handlers![OutputState, SeatState];
}

delegate_compositor!(Menu);
delegate_output!(Menu);
delegate_shm!(Menu);
delegate_seat!(Menu);
delegate_keyboard!(Menu);
delegate_pointer!(Menu);
delegate_layer!(Menu);
delegate_registry!(Menu);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_at_words() {
        assert_eq!(wrap("aa bb cc", 5), ["aa bb", "cc"]);
        assert_eq!(wrap("", 5), [""]);
    }

    #[test]
    fn shortens_with_ellipsis() {
        assert_eq!(shorten("abcdef", 4), "abc…");
        assert_eq!(shorten("abc", 4), "abc");
    }
}
