//! launch-splash - an instant placeholder window for slow-starting apps.
//!
//! `launch-splash firefox` starts Firefox right away and, unless its window is
//! there almost immediately, opens a frosted window with the app's icon.
//! `hyprland.lua` next to `src/` puts the app's window exactly in its place, and
//! the placeholder dissolves into it (veil.rs). Closing the placeholder cancels
//! the start.
//!
//! The app must never depend on the splash: whenever anything here is not
//! possible (no Hyprland, unknown command, no icon) the command is exec'd as is.

mod desktop;
mod hypr;
mod memory;
mod menu;
mod veil;

use hypr::Line;
use desktop::Entry;
use memory::Shape;
use shell_common::font::{FontCache, FontWeight};
use shell_common::theme::ThemeConfig;
use shell_common::wayland;
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_shm, delegate_xdg_shell,
    delegate_xdg_window,
    globals::GlobalData,
    output::{OutputHandler, OutputState},
    reexports::calloop_wayland_source::WaylandSource,
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::{
        xdg::{
            window::{Window, WindowConfigure, WindowDecorations, WindowHandler},
            XdgShell,
        },
        wlr_layer::{LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_output, wl_surface},
    Connection, Dispatch, QueueHandle,
};
use veil::{Fader, Picture, Veil};
use wayland_protocols::wp::alpha_modifier::v1::client::{
    wp_alpha_modifier_surface_v1::{self, WpAlphaModifierSurfaceV1},
    wp_alpha_modifier_v1::{self, WpAlphaModifierV1},
};

/// Also in hyprland.lua.
const APP_ID: &str = "launch-splash";
/// Apps that open faster than this never get a splash.
const GRACE: Duration = Duration::from_millis(100);
/// A second window of a running app usually opens quickly; wait longer.
const GRACE_RUNNING: Duration = Duration::from_millis(700);
/// Give up on apps that never open a window (tray-only, for example).
const TIMEOUT: Duration = Duration::from_secs(20);
/// When a window opens but Hyprland does not say it was put in place.
const FALLBACK: Duration = Duration::from_millis(500);
/// Putting the window in place causes events of its own; ignore those.
const SETTLE: Duration = Duration::from_millis(300);
/// After the window is there, watch this long what becomes of it (memory.rs).
const LEARN_TIME: Duration = Duration::from_secs(12);
/// A cancelled app that opens a window anyway within this time gets it closed.
const CANCEL_TIME: Duration = Duration::from_secs(10);
/// How long a failed start stays readable.
const ERROR_TIME: Duration = Duration::from_secs(4);
/// Lets Hyprland's window animations (200 ms) finish before the picture.
const VEIL_DELAY: Duration = Duration::from_millis(280);
const ICON_SIZE: u32 = 112;
/// Same translucency as kitty's `background_opacity`.
const GLASS_ALPHA: f32 = 0.7;

enum Event {
    /// One of the app's windows opened.
    Opened(String),
    Closed(String),
    /// The app's window is about to take the placeholder's place.
    Coming,
    Placed(String),
    /// A loading window; the placeholder stays for the real one.
    Loader,
    /// The app has filled its window.
    Drawn,
    /// Windows moved, or another workspace is showing.
    ScreenChanged,
    /// Something else is being started.
    OtherSplash,
    /// A menu or overlay (its namespace) opened or closed.
    LayerOpened(String),
    LayerClosed(String),
    Photographed(Option<Picture>),
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Loading,
    /// The app is there; the veil fades and the window's shape is noted.
    Placed,
    Cancelled,
}

struct Splash {
    registry_state: RegistryState,
    output_state: OutputState,
    shm: Shm,
    pool: SlotPool,
    window: Option<Window>,
    size: (u32, u32),
    scale: u32,
    configured: bool,
    needs_draw: bool,
    icon: Option<Pixmap>,
    error: Option<String>,
    font: FontCache,
    theme: ThemeConfig,
    quit_at: Option<Instant>,
    compositor: CompositorState,
    fader: Option<Fader>,
    veil: Option<Veil>,
    veil_due: Option<Instant>,
    /// The picture being taken is already out of date.
    photo_stale: bool,
    phase: Phase,
    /// Ignore changes on screen until then.
    settle_until: Instant,
    fade_ends: Option<Instant>,
    running: bool,
    child: i32,
    /// The app's windows, the first being the one that counts.
    windows: Vec<String>,
    shape: Shape,
    /// When to look at the window's size.
    measure_at: Option<Instant>,
    measured: bool,
    /// Held while loading, so that impatient clicks do not start it again.
    lock: Option<std::fs::File>,
    /// Menus and overlays opened since the start.
    layers: Vec<String>,
    tx: calloop::channel::Sender<Event>,
}

/// Everything visible on the splash.
struct Look<'a> {
    icon: Option<&'a Pixmap>,
    error: Option<&'a str>,
    font: &'a mut FontCache,
    theme: &'a ThemeConfig,
    scale: u32,
}

fn paint(pixmap: &mut Pixmap, look: Look) {
    let (w, h) = (pixmap.width(), pixmap.height());
    let mut bg = look.theme.term_bg;
    bg.set_alpha(GLASS_ALPHA);
    pixmap.fill(bg);

    let mut text_y = h as f32 / 2.0;
    if let Some(icon) = look.icon {
        let size = (ICON_SIZE * look.scale).min(w / 2).min(h / 2) as f32;
        let s = size / icon.width().max(icon.height()) as f32;
        let x = ((w as f32 - icon.width() as f32 * s) / 2.0).round();
        let y = ((h as f32 - icon.height() as f32 * s) / 2.0).round();
        pixmap.draw_pixmap(
            0,
            0,
            icon.as_ref(),
            &PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() },
            Transform::from_scale(s, s).post_translate(x, y),
            None,
        );
        text_y = y + size + 24.0 * look.scale as f32;
    }
    if let Some(msg) = look.error {
        let fs = 18.0 * look.scale as f32;
        let tw = look.font.measure_text(msg, fs);
        look.font.draw_text(&mut pixmap.as_mut(), msg, (w as f32 - tw) / 2.0, text_y, fs, look.theme.danger);
    }
}

impl Splash {
    fn draw(&mut self) {
        let Some(window) = &self.window else { return };
        let (w, h) = (self.size.0 * self.scale, self.size.1 * self.scale);
        let (buffer, canvas, mut pixmap) = match wayland::acquire(&mut self.pool, w, h) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("[launch-splash] cannot draw: {e}");
                return;
            }
        };
        paint(&mut pixmap, Look {
            icon: self.icon.as_ref(),
            error: self.error.as_deref(),
            font: &mut self.font,
            theme: &self.theme,
            scale: self.scale,
        });
        let surface = window.wl_surface();
        surface.set_buffer_scale(self.scale as i32);
        wayland::present(&buffer, canvas, surface, &pixmap, w, h);
        self.needs_draw = false;
    }

    /// Takes the picture for the veil, in the background.
    fn photograph(&mut self) {
        let me = std::process::id() as i32;
        let clients = hypr::clients();
        let Some(splash) = clients.iter().find(|c| c.pid == me && c.on_screen) else { return };
        // Whatever is in front would be frozen into the picture. When it goes
        // away that is a change on screen, and this runs again.
        let covered = !self.layers.is_empty()
            || clients.iter().any(|c| c.pid != me && c.on_screen && c.floating && overlap(c.rect, splash.rect));
        if self.fader.is_none() || self.error.is_some() || covered {
            return;
        }
        let rect = splash.rect;
        self.photo_stale = false;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Event::Photographed(veil::photograph(rect)));
        });
    }

    fn put_veil(&mut self, picture: Picture, qh: &QueueHandle<Self>) {
        let Some(fader) = &self.fader else { return };
        if self.photo_stale || self.phase != Phase::Loading || self.settling() || self.error.is_some() {
            return;
        }
        let r = picture.rect;
        let centre = (r.0 + r.2 / 2, r.1 + r.3 / 2);
        for output in self.output_state.outputs() {
            let Some(info) = self.output_state.info(&output) else { continue };
            let (Some(pos), Some(size)) = (info.logical_position, info.logical_size) else { continue };
            if (pos.0..pos.0 + size.0).contains(&centre.0) && (pos.1..pos.1 + size.1).contains(&centre.1) {
                self.veil = Veil::new(fader, &self.compositor, qh, &output, pos, picture);
                return;
            }
        }
    }

    fn settling(&self) -> bool {
        Instant::now() < self.settle_until
    }

    /// Takes the veil away and, while loading, makes a new one once things have
    /// settled.
    fn screen_changed(&mut self) {
        if self.settling() || self.phase == Phase::Cancelled {
            return;
        }
        self.veil = None;
        if self.phase == Phase::Loading {
            self.photo_stale = true;
            self.veil_due = Some(Instant::now() + VEIL_DELAY);
        }
    }

    fn handle(&mut self, event: Event, qh: &QueueHandle<Self>) {
        match (event, self.phase) {
            (Event::Coming, Phase::Loading) => self.settle_until = Instant::now() + SETTLE,
            (Event::Placed(address), Phase::Loading) => self.placed(address),
            (Event::Loader, Phase::Loading) => {
                self.shape.loader = true;
                self.quit_at = Some(Instant::now() + TIMEOUT);
                self.settle_until = Instant::now();
                self.screen_changed();
            }
            (Event::Drawn, Phase::Placed) => {
                if self.veil.as_mut().is_some_and(|v| v.start(qh)) {
                    self.fade_ends = Some(Instant::now() + veil::FADE + Duration::from_millis(50));
                } else {
                    self.veil = None;
                }
            }
            (Event::Opened(address), Phase::Cancelled) => hypr::close_window(&address),
            (Event::OtherSplash, Phase::Cancelled) => self.quit_at = Some(Instant::now()),
            // Its windows could be taken for ours, so stop watching.
            (Event::OtherSplash, Phase::Placed) => {
                self.quit_at = Some(self.fade_ends.unwrap_or_else(Instant::now));
            }
            (Event::Opened(address), phase) => {
                if phase == Phase::Loading && !self.shape.loader {
                    self.quit_at = Some(Instant::now() + FALLBACK);
                }
                if !self.windows.contains(&address) {
                    self.windows.push(address);
                    if self.windows.len() == 1 && phase == Phase::Placed {
                        self.succeeded();
                    }
                }
                if phase == Phase::Placed {
                    self.screen_changed();
                }
            }
            (Event::Closed(address), phase) => {
                self.window_closed(&address);
                if phase != Phase::Cancelled {
                    self.screen_changed();
                }
            }
            (Event::LayerOpened(name), _) => {
                self.layers.push(name);
                self.screen_changed();
            }
            (Event::LayerClosed(name), _) => {
                if let Some(i) = self.layers.iter().position(|l| *l == name) {
                    self.layers.remove(i);
                }
                self.screen_changed();
            }
            (Event::Photographed(Some(picture)), Phase::Loading) => self.put_veil(picture, qh),
            (Event::ScreenChanged | Event::OtherSplash, _) => self.screen_changed(),
            _ => {}
        }
    }

    fn placed(&mut self, address: String) {
        self.phase = Phase::Placed;
        self.settle_until = Instant::now() + SETTLE;
        self.window = None;
        self.lock = None;
        self.quit_at = Some(Instant::now() + LEARN_TIME);
        self.measure_at = Some(Instant::now() + Duration::from_millis(500));
        self.windows.retain(|w| *w != address);
        self.windows.insert(0, address.clone());

        // Only fade where the window really is below the veil.
        let below = hypr::clients().into_iter().find(|c| {
            c.address == address && c.on_screen && self.veil.as_ref().is_some_and(|v| v.picture.rect == c.rect)
        });
        let Some(app) = below else {
            self.veil = None;
            return;
        };
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            veil::wait_until_drawn(&app.stable_id);
            let _ = tx.send(Event::Drawn);
        });
    }

    /// If the first window was only a loader, the next one is what counts.
    fn window_closed(&mut self, address: &str) {
        let main = self.windows.first().is_some_and(|w| w == address);
        self.windows.retain(|w| w != address);
        if main && self.phase == Phase::Placed {
            self.measure_at = None;
            if !self.windows.is_empty() {
                self.succeeded();
            }
        }
    }

    /// Another window follows the first one, which is gone.
    fn succeeded(&mut self) {
        self.shape.loader |= self.shape.floating.is_some();
        self.measured = false;
        self.measure_at = Some(Instant::now() + Duration::from_millis(500));
    }

    fn measure(&mut self) {
        let Some(address) = self.windows.first() else { return };
        if let Some(c) = hypr::clients().iter().find(|c| c.address == *address) {
            self.shape.floating = c.floating.then_some((c.rect.2.max(1) as u32, c.rect.3.max(1) as u32));
            self.measured = true;
        }
    }

    /// The placeholder was closed: the app is not wanted any more.
    fn cancel(&mut self) {
        self.quit_at = Some(Instant::now());
        if self.phase != Phase::Loading || self.error.is_some() {
            return;
        }
        self.phase = Phase::Cancelled;
        self.quit_at = Some(Instant::now() + CANCEL_TIME);
        self.veil = None;
        self.window = None;
        self.lock = None;
        hypr::terminate(self.child);
        for address in std::mem::take(&mut self.windows) {
            hypr::close_window(&address);
        }
    }
}

fn overlap(a: veil::Rect, b: veil::Rect) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

fn load_icon(path: &Path) -> Option<Pixmap> {
    // Rasterise at twice the size so scaled outputs stay sharp.
    let target = (ICON_SIZE * 2) as f32;
    if path.extension().is_some_and(|e| e == "svg") {
        let data = std::fs::read(path).ok()?;
        let opt = resvg::usvg::Options { resources_dir: path.parent().map(Into::into), ..Default::default() };
        let tree = resvg::usvg::Tree::from_data(&data, &opt).ok()?;
        let s = target / tree.size().width().max(tree.size().height());
        let mut pm = Pixmap::new(
            (tree.size().width() * s).ceil() as u32,
            (tree.size().height() * s).ceil() as u32,
        )?;
        resvg::render(&tree, Transform::from_scale(s, s), &mut pm.as_mut());
        Some(pm)
    } else {
        Pixmap::load_png(path).ok()
    }
}

fn command(argv: &[String], dir: &str) -> Command {
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]);
    if !dir.is_empty() {
        cmd.current_dir(dir);
    }
    cmd
}

fn spawn_app(argv: &[String], dir: &str) -> std::io::Result<Child> {
    let mut cmd = command(argv, dir);
    cmd.stdin(Stdio::null());
    // Own session, so the app outlives the splash and whatever started it.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    cmd.spawn()
}

/// Replaces this process with the app: the fallback whenever a splash is not
/// possible.
fn exec_directly(argv: &[String], dir: &str) -> ! {
    let err = command(argv, dir).exec();
    eprintln!("[launch-splash] {}: {err}", argv[0]);
    std::process::exit(127);
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match argv.first().map(String::as_str) {
        None => {
            eprintln!("usage: launch-splash <command> [args...] | --id <desktop id> | --open <desktop id> <command> [args...] | --rofi");
            std::process::exit(2);
        }
        Some("--rofi") => menu::run(),
        Some("--id") => {
            let id = argv.get(1).cloned().unwrap_or_default();
            let Some(mut entry) = desktop::all_entries().into_iter().find(|e| e.id == id) else {
                eprintln!("[launch-splash] no such application: {id}");
                std::process::exit(1);
            };
            let mut argv = entry.exec.clone();
            if entry.terminal {
                argv.splice(0..0, ["kitty".to_string(), "-e".to_string()]);
                entry.is_terminal_emulator = true;
            }
            launch(&argv, Some(entry));
        }
        Some("--open") if argv.len() > 2 => {
            launch(&argv[2..], desktop::all_entries().into_iter().find(|e| e.id == argv[1]))
        }
        Some(_) => launch(&argv, desktop::find_entry(&argv)),
    }
}

/// Files the running placeholders share with hyprland.lua and each other.
fn runtime_dir() -> std::path::PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into());
    Path::new(&dir).join("launch-splash")
}

/// Locks this command line; `None` if it is being started already.
fn lock(argv: &[String]) -> Option<std::fs::File> {
    use std::hash::{Hash, Hasher};
    use std::os::fd::AsRawFd;
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    argv.hash(&mut hash);
    let file = std::fs::File::create(runtime_dir().join(format!("{:x}.lock", hash.finish()))).ok()?;
    (unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0).then_some(file)
}

/// The note hyprland.lua reads about this placeholder; gone when dropped.
struct Note(std::path::PathBuf);

impl Note {
    fn write(entry: &Entry, shape: Shape) -> Self {
        let path = runtime_dir().join(std::process::id().to_string());
        let text = format!("{}\n{}\n", entry.classes().join("\t"), if shape.loader { "loader" } else { "" });
        let _ = std::fs::write(&path, text);
        Note(path)
    }
}

impl Drop for Note {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn launch(argv: &[String], entry: Option<Entry>) {
    let dir = entry.as_ref().map(|e| e.dir.clone()).unwrap_or_default();
    let entry = entry.filter(|e| !e.is_terminal_emulator);
    let (Some(entry), Some(events)) = (entry, hypr::events()) else { exec_directly(argv, &dir) };

    if std::fs::create_dir_all(runtime_dir()).is_err() {
        exec_directly(argv, &dir);
    }
    let Some(lock) = lock(argv) else { return };
    let running = hypr::clients().iter().any(|c| entry.owns_class(&c.class));
    let mut child = match spawn_app(argv, &dir) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[launch-splash] {}: {e}", argv[0]);
            std::process::exit(127);
        }
    };

    let (tx, rx) = calloop::channel::channel::<Event>();
    let (early_tx, early_rx) = std::sync::mpsc::channel::<()>();
    let watcher_tx = tx.clone();
    watch_windows(events, entry.clone(), child.id() as i32, move |event| {
        if matches!(event, Event::Opened(_)) {
            let _ = early_tx.send(());
        }
        let _ = watcher_tx.send(event);
    });

    let grace = if running { GRACE_RUNNING } else { GRACE };
    if early_rx.recv_timeout(grace).is_ok() {
        return;
    }
    // The running instance took over (a new tab, say): nothing left to wait for.
    if running && matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }
    if let Err(e) = run(entry, running, child, lock, tx, rx) {
        eprintln!("[launch-splash] {e}");
    }
}

/// Reports the launched app's windows and every change on screen.
fn watch_windows(
    events: std::io::BufReader<std::os::unix::net::UnixStream>,
    entry: Entry,
    child: i32,
    report: impl Fn(Event) + Send + 'static,
) {
    let me = std::process::id() as i32;
    std::thread::spawn(move || {
        hypr::for_each_line(events, |line| {
            report(match line {
                Line::Opened { class: APP_ID, address } => {
                    if hypr::clients().iter().any(|c| c.address == address && c.pid == me) {
                        return;
                    }
                    Event::OtherSplash
                }
                Line::Opened { address, class } => {
                    let ours = entry.owns_class(class)
                        || hypr::clients()
                            .iter()
                            .any(|c| c.address == address && hypr::descends_from(c.pid, child));
                    if ours { Event::Opened(address.to_string()) } else { Event::ScreenChanged }
                }
                Line::Closed(address) => Event::Closed(address.to_string()),
                Line::Told { what, pid, address } if pid == me => match what {
                    "coming" => Event::Coming,
                    "placed" => Event::Placed(address.to_string()),
                    "loader" => Event::Loader,
                    _ => return,
                },
                Line::Told { .. } | Line::LayerOpened(APP_ID) | Line::LayerClosed(APP_ID) => return,
                Line::LayerOpened(name) => Event::LayerOpened(name.to_string()),
                Line::LayerClosed(name) => Event::LayerClosed(name.to_string()),
                Line::Changed => Event::ScreenChanged,
            });
        });
    });
}

fn run(
    entry: Entry,
    running: bool,
    mut child: Child,
    lock: std::fs::File,
    tx: calloop::channel::Sender<Event>,
    rx: calloop::channel::Channel<Event>,
) -> Result<(), Box<dyn std::error::Error>> {
    let conn = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init(&conn)?;
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh)?;
    let xdg = XdgShell::bind(&globals, &qh)?;
    let shm = Shm::bind(&globals, &qh)?;

    let window = xdg.create_window(compositor.create_surface(&qh), WindowDecorations::None, &qh);
    window.set_app_id(APP_ID);
    window.set_title(entry.name.clone());
    let shape = memory::recall(&entry.id);
    // A fixed size makes Hyprland float the placeholder like the app itself.
    if shape.floating.is_some() {
        window.set_min_size(shape.floating);
        window.set_max_size(shape.floating);
    }
    let _note = Note::write(&entry, shape);
    window.commit();

    let mut app = Splash {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        pool: SlotPool::new(1920 * 1080 * 4, &shm)?,
        shm,
        window: Some(window),
        size: shape.floating.unwrap_or((800, 600)),
        scale: 1,
        configured: false,
        needs_draw: false,
        icon: desktop::find_icon(&entry.icon).and_then(|p| load_icon(&p)),
        error: None,
        font: FontCache::new(FontWeight::Regular),
        theme: ThemeConfig::load(),
        quit_at: Some(Instant::now() + TIMEOUT),
        fader: Fader::bind(&globals, &qh),
        compositor,
        veil: None,
        veil_due: None,
        photo_stale: false,
        phase: Phase::Loading,
        settle_until: Instant::now(),
        fade_ends: None,
        running,
        child: child.id() as i32,
        windows: Vec::new(),
        shape,
        measure_at: None,
        measured: false,
        lock: Some(lock),
        layers: Vec::new(),
        tx,
    };

    let mut event_loop: calloop::EventLoop<Splash> = calloop::EventLoop::try_new()?;
    WaylandSource::new(conn, queue).insert(event_loop.handle())?;
    let event_qh = qh.clone();
    event_loop.handle().insert_source(rx, move |event, _, app: &mut Splash| {
        if let calloop::channel::Event::Msg(event) = event {
            app.handle(event, &event_qh);
        }
    })?;

    let mut exited = false;
    loop {
        event_loop.dispatch(Duration::from_millis(50), &mut app)?;
        let due = |t: Option<Instant>| t.is_some_and(|t| Instant::now() >= t);
        if due(app.quit_at) {
            if app.phase == Phase::Placed && app.measured {
                memory::remember(&entry.id, app.shape);
            } else if app.phase == Phase::Loading && app.shape.loader {
                // Waited in vain: what came first was the real window after all.
                memory::remember(&entry.id, Shape::default());
            }
            return Ok(());
        }
        if due(app.fade_ends) {
            app.fade_ends = None;
            app.veil = None;
        }
        if due(app.measure_at) {
            app.measure_at = None;
            app.measure();
        }
        if !exited {
            if let Some(status) = child.try_wait()? {
                exited = true;
                if app.phase != Phase::Loading {
                    // Not the placeholder's business any more.
                } else if !status.success() {
                    let why = status.code().map_or("crashed".into(), |c| format!("exit code {c}"));
                    app.error = Some(format!("{} did not start ({why})", entry.name));
                    app.quit_at = Some(Instant::now() + ERROR_TIME);
                    app.needs_draw = true;
                } else if app.running {
                    // Handed over to the running instance without a new window.
                    app.quit_at = Some(Instant::now() + FALLBACK);
                }
                // Otherwise it was a wrapper that detached the real app; that
                // window is still to come.
            }
        }
        if app.configured && app.needs_draw {
            app.draw();
            app.screen_changed();
        }
        if due(app.veil_due) {
            app.veil_due = None;
            app.photograph();
        }
    }
}

impl WindowHandler for Splash {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.cancel();
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window, c: WindowConfigure, _: u32) {
        let size = (
            c.new_size.0.map_or(self.size.0, |v| v.get()),
            c.new_size.1.map_or(self.size.1, |v| v.get()),
        );
        if size != self.size || !self.configured {
            self.size = size;
            self.needs_draw = true;
        }
        self.configured = true;
    }
}

impl CompositorHandler for Splash {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, f: i32) {
        if f > 0 && f as u32 != self.scale {
            self.scale = f as u32;
            self.needs_draw = true;
        }
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, surface: &wl_surface::WlSurface, _: u32) {
        if let Some(veil) = self.veil.as_mut().filter(|v| v.is_surface(surface)) {
            veil.step(qh);
        }
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl LayerShellHandler for Splash {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.veil = None;
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface, _: LayerSurfaceConfigure, _: u32) {
        if let Some(veil) = self.veil.as_mut().filter(|v| v.is(layer)) {
            veil.draw(&mut self.pool);
        }
    }
}

impl Dispatch<WpAlphaModifierV1, GlobalData> for Splash {
    fn event(_: &mut Self, _: &WpAlphaModifierV1, _: wp_alpha_modifier_v1::Event, _: &GlobalData, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<WpAlphaModifierSurfaceV1, GlobalData> for Splash {
    fn event(_: &mut Self, _: &WpAlphaModifierSurfaceV1, _: wp_alpha_modifier_surface_v1::Event, _: &GlobalData, _: &Connection, _: &QueueHandle<Self>) {}
}

impl OutputHandler for Splash {
    fn output_state(&mut self) -> &mut OutputState { &mut self.output_state }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for Splash {
    fn shm_state(&mut self) -> &mut Shm { &mut self.shm }
}

impl ProvidesRegistryState for Splash {
    fn registry(&mut self) -> &mut RegistryState { &mut self.registry_state }
    registry_handlers![OutputState];
}

delegate_compositor!(Splash);
delegate_layer!(Splash);
delegate_output!(Splash);
delegate_shm!(Splash);
delegate_xdg_shell!(Splash);
delegate_xdg_window!(Splash);
delegate_registry!(Splash);
