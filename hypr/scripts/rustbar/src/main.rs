//! ============================================================================
//! RUSTBAR - GTK-less Wayland Status Bar in Rust
//! ============================================================================

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_keyboard, delegate_layer, delegate_output,
    delegate_pointer, delegate_registry, delegate_seat, delegate_shm,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
        Capability, SeatHandler, SeatState,
    },
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler,
            LayerSurface, LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
    shm::{
        slot::SlotPool,
        Shm, ShmHandler,
    },
    reexports::calloop_wayland_source::WaylandSource,
};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface},
    Connection, QueueHandle,
};

use calloop::EventLoop;
use std::time::Duration;
use shell_common::paths;

mod api;
mod modules;
mod render;

use api::hyprland::{get_workspace_state, listen_hyprland_events, switch_workspace, HyprlandEvent, WorkspaceState};
use modules::{
    bluetooth, centerpiece, clock, controlcenter, cpu, network, ram, timer, volume, vpnlock, workspaces::render_workspaces,
};
use render::BarText;
use shell_common::font::{FontCache, FontWeight};
use shell_common::paint::{fill_rect, stroke_rect};
use shell_common::wayland;
use shell_common::theme::ThemeConfig;

#[derive(Debug, Clone, Copy)]
enum AppEvent {
    Update,
    RequestFocus,
    RestoreFocusIfActive,
    VpnLockUpdate,
    BluetoothUpdate,
    VolumeUpdate,
    TimerUpdate,
    SetHidden(bool),
}

#[derive(Debug, Clone, Copy)]
enum ModuleClickAction {
    Workspace(i32),
    Network,
    Bluetooth,
    VpnLock,
    Centerpiece,
    Volume,
    Battery,
    Clock,
    ControlCenter,
}

struct ClickRegion {
    x_min: f32,
    x_max: f32,
    action: ModuleClickAction,
}

struct RustBar {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    compositor_state: CompositorState,
    shm: Shm,
    layer_shell: LayerShell,
    _qh: QueueHandle<Self>,

    _seat: Option<wl_seat::WlSeat>,

    // Buffer pool
    pool: SlotPool,
    layer_surface: Option<LayerSurface>,

    width: u32,
    height: u32,
    configured: bool,
    needs_draw: bool,
    /// Out of the way while the workspace is fullscreen (tile-fullscreen.lua).
    hidden: bool,

    // App state
    theme: ThemeConfig,
    font_cache: FontCache,
    workspace_state: WorkspaceState,
    click_regions: Vec<ClickRegion>,
    mouse_x: f64,
    mouse_y: f64,
    // Cached system stats (updated once per second in timer, not in render path)
    cpu_usage: u32,
    ram_display: String,
    focused_region_idx: Option<usize>,
    centerpiece_state: centerpiece::CenterpieceState,
    vpnlock_state: vpnlock::VpnLockState,
    vpnlock_blink: bool,
    timer_state: timer::TimerState,
}

impl RustBar {
    /// Creates the bar's surface. Also used to bring it back after the
    /// compositor closed it because its monitor was unplugged or disabled.
    fn create_layer_surface(&mut self) {
        let surface = self.compositor_state.create_surface(&self._qh);
        let layer_surface = self.layer_shell.create_layer_surface(
            &self._qh,
            surface,
            Layer::Top,
            Some("rustbar"),
            None,
        );
        layer_surface.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
        layer_surface.set_size(0, 44);
        Self::place(&layer_surface, self.hidden);
        layer_surface.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer_surface.commit();
        self.layer_surface = Some(layer_surface);
    }

    /// Hidden means moved off the screen without reserving space. The surface
    /// stays mapped, so the bar keeps its monitor.
    fn place(layer_surface: &LayerSurface, hidden: bool) {
        if hidden {
            layer_surface.set_margin(-54, 10, 0, 10);
            layer_surface.set_exclusive_zone(0);
        } else {
            layer_surface.set_margin(10, 10, 0, 10);
            layer_surface.set_exclusive_zone(44);
        }
    }

    fn set_hidden(&mut self, hidden: bool) {
        if self.hidden == hidden {
            return;
        }
        self.hidden = hidden;
        if hidden {
            self.focused_region_idx = None;
        }
        if let Some(ref ls) = self.layer_surface {
            Self::place(ls, hidden);
            if hidden {
                ls.set_keyboard_interactivity(KeyboardInteractivity::None);
            }
            ls.commit();
        }
        self.needs_draw = true;
    }

    pub fn redraw(&mut self) {
        if !self.configured {
            return;
        }

        let layer_surface = match self.layer_surface.as_ref() {
            Some(s) => s,
            None => return,
        };

        let width = if self.width > 10 { self.width } else { 1900 };
        let height = if self.height > 0 { self.height } else { 44 };
        let (buffer, canvas, mut pixmap) = match wayland::acquire(&mut self.pool, width, height) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("[RustBar] Cannot draw {}x{}: {}", width, height, e);
                return;
            }
        };

        // 1. Fill background box matching GTK window#waybar
        fill_rect(&mut pixmap.as_mut(), 0.0, 0.0, width as f32, height as f32, self.theme.bg_base);

        // 2. Draw 1px border around bar matching GTK border: 1px solid @waybar-border (if not transparent)
        if self.theme.waybar_border != tiny_skia::Color::TRANSPARENT {
            stroke_rect(&mut pixmap.as_mut(), 0.0, 0.0, width as f32, height as f32, self.theme.waybar_border, 1.0);
        }

        self.click_regions.clear();

        // GTK scaling calibration: 21.6 matches Waybar's CSS font-size under 1.25x scaling / 16pt DPI
        let font_size = 21.6;
        let box_h = 32.0; // 24px line height + 8px padding/border
        let top_y = (height as f32 - box_h) / 2.0; // 6.0px top margin

        // ── Render Left Group ──
        let mut left_x = 6.0;

        // Workspaces
        let (next_x, buttons) = render_workspaces(
            &mut pixmap.as_mut(),
            &mut self.font_cache,
            &self.workspace_state,
            &self.theme,
            left_x,
            top_y,
            font_size,
        );
        for btn in buttons {
            self.click_regions.push(ClickRegion {
                x_min: btn.x,
                x_max: btn.x + btn.width,
                action: ModuleClickAction::Workspace(btn.id),
            });
        }
        left_x = next_x + 4.0;

        // VPN lock (only shown while the lock mode is active)
        let vpn_w = vpnlock::render_vpnlock(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, self.vpnlock_state, self.vpnlock_blink, left_x, top_y, font_size);
        if vpn_w > 0.0 {
            self.click_regions.push(ClickRegion {
                x_min: left_x,
                x_max: left_x + vpn_w,
                action: ModuleClickAction::VpnLock,
            });
            left_x += vpn_w + 4.0;
        }

        // Network
        let net_w = network::render_network(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, left_x, top_y, font_size);
        self.click_regions.push(ClickRegion {
            x_min: left_x,
            x_max: left_x + net_w,
            action: ModuleClickAction::Network,
        });
        left_x += net_w + 4.0;

        // Bluetooth
        let bt_w = bluetooth::render_bluetooth(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, left_x, top_y, font_size);
        self.click_regions.push(ClickRegion {
            x_min: left_x,
            x_max: left_x + bt_w,
            action: ModuleClickAction::Bluetooth,
        });

        // ── Render Right Group ──
        let mut right_x = width as f32 - 6.0;

        // Control Center icon (rightmost)
        let cc_w = self.font_cache.draw_gtk_box(&mut pixmap.as_mut(), "", 0.0, -100.0, font_size, self.theme.accent_color, self.theme.border, 0.0, true);
        right_x -= cc_w;
        controlcenter::render_controlcenter(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, right_x, top_y, font_size);
        self.click_regions.push(ClickRegion {
            x_min: right_x,
            x_max: right_x + cc_w,
            action: ModuleClickAction::ControlCenter,
        });
        right_x -= 4.0;

        // Clock
        let clock_w = clock::render_clock(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, 0.0, -100.0, font_size);
        right_x -= clock_w;
        clock::render_clock(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, right_x, top_y, font_size);
        self.click_regions.push(ClickRegion {
            x_min: right_x,
            x_max: right_x + clock_w,
            action: ModuleClickAction::Clock,
        });
        right_x -= 4.0;

        // Battery
        let bat_w = modules::battery::render_battery(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, 0.0, -100.0, font_size);
        right_x -= bat_w;
        modules::battery::render_battery(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, right_x, top_y, font_size);
        self.click_regions.push(ClickRegion {
            x_min: right_x,
            x_max: right_x + bat_w,
            action: ModuleClickAction::Battery,
        });
        right_x -= 4.0;

        // Volume
        let vol_w = volume::render_volume(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, 0.0, -100.0, font_size);
        right_x -= vol_w;
        volume::render_volume(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, right_x, top_y, font_size);
        self.click_regions.push(ClickRegion {
            x_min: right_x,
            x_max: right_x + vol_w,
            action: ModuleClickAction::Volume,
        });

        // ── Render Center Group ──
        let center_x_mid = width as f32 / 2.0;

        let cp_w = centerpiece::render_centerpiece(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, &self.centerpiece_state, 0.0, -100.0, font_size);
        let cpu_w = cpu::render_cpu(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, 0.0, -100.0, font_size, self.cpu_usage);
        let ram_w = ram::render_ram(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, 0.0, -100.0, font_size, &self.ram_display);

        let total_center_w = cpu_w + 4.0 + cp_w + 4.0 + ram_w;
        let mut center_start_x = center_x_mid - (total_center_w / 2.0);

        // Render CPU
        cpu::render_cpu(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, center_start_x, top_y, font_size, self.cpu_usage);
        center_start_x += cpu_w + 4.0;

        // Render Centerpiece
        centerpiece::render_centerpiece(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, &self.centerpiece_state, center_start_x, top_y, font_size);
        self.timer_state.render(&mut pixmap.as_mut(), &self.theme, center_start_x, top_y, cp_w, box_h);
        self.click_regions.push(ClickRegion {
            x_min: center_start_x,
            x_max: center_start_x + cp_w,
            action: ModuleClickAction::Centerpiece,
        });
        center_start_x += cp_w + 4.0;

        // Render RAM
        ram::render_ram(&mut pixmap.as_mut(), &mut self.font_cache, &self.theme, center_start_x, top_y, font_size, &self.ram_display);

        // Sort click regions by X coordinate to make Tab/Arrow navigation follow physical left-to-right order
        self.click_regions.sort_by(|a, b| a.x_min.partial_cmp(&b.x_min).unwrap_or(std::cmp::Ordering::Equal));

        // Draw highlight overlay around focused region if keyboard focus is active
        if let Some(idx) = self.focused_region_idx {
            if idx < self.click_regions.len() {
                let region = &self.click_regions[idx];
                stroke_rect(
                    &mut pixmap.as_mut(),
                    region.x_min,
                    top_y,
                    region.x_max - region.x_min,
                    box_h,
                    self.theme.accent_color,
                    2.0,
                );
            } else if !self.click_regions.is_empty() {
                self.focused_region_idx = Some(self.click_regions.len() - 1);
                let region = &self.click_regions[self.click_regions.len() - 1];
                stroke_rect(
                    &mut pixmap.as_mut(),
                    region.x_min,
                    top_y,
                    region.x_max - region.x_min,
                    box_h,
                    self.theme.accent_color,
                    2.0,
                );
            } else {
                self.focused_region_idx = None;
            }
        }

        wayland::present(&buffer, canvas, layer_surface.wl_surface(), &pixmap, width, height);
        self.needs_draw = false;
    }

    pub fn execute_action(&self, action: ModuleClickAction) {
        match action {
            ModuleClickAction::Workspace(id) => switch_workspace(id),
            ModuleClickAction::Network => network::handle_click(),
            ModuleClickAction::Bluetooth => bluetooth::handle_click(),
            ModuleClickAction::VpnLock => vpnlock::handle_click(),
            ModuleClickAction::Centerpiece => centerpiece::handle_click(),
            ModuleClickAction::Volume => volume::handle_click(),
            ModuleClickAction::Battery => modules::battery::handle_click(),
            ModuleClickAction::Clock => clock::handle_click(),
            ModuleClickAction::ControlCenter => controlcenter::handle_click(),
        }
    }

    pub fn handle_pointer_click(&mut self) {
        let x = self.mouse_x as f32;
        for region in self.click_regions.iter() {
            if x >= region.x_min && x <= region.x_max {
                // Mouse clicks execute the action but do NOT enter keyboard navigation mode
                self.execute_action(region.action);
                break;
            }
        }
    }
}

// ── Wayland Handler Implementations ──────────────────────────────────────────

impl CompositorHandler for RustBar {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for RustBar {
    fn output_state(&mut self) -> &mut OutputState { &mut self.output_state }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for RustBar {
    fn shm_state(&mut self) -> &mut Shm { &mut self.shm }
}

impl SeatHandler for RustBar {
    fn seat_state(&mut self) -> &mut SeatState { &mut self.seat_state }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _conn: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Pointer {
            let _ = self.seat_state.get_pointer(qh, &seat);
            self._seat = Some(seat.clone());
        }
        if capability == Capability::Keyboard {
            let _ = self.seat_state.get_keyboard(qh, &seat, None);
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, _: Capability) {}
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for RustBar {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {
        eprintln!("[RustBar] Keyboard focus entered!");
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {
        eprintln!("[RustBar] Keyboard focus left!");
    }
    fn press_key(&mut self, conn: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        eprintln!("[RustBar] Key pressed: keysym={:?}, keycode={}", event.keysym, event.raw_code);
        if event.keysym == Keysym::Escape {
            eprintln!("[RustBar] Escape pressed! Releasing keyboard focus.");
            self.focused_region_idx = None;
            if let Some(ref ls) = self.layer_surface {
                ls.set_keyboard_interactivity(KeyboardInteractivity::None);
                ls.commit();
                let _ = conn.flush();
            }
            self.needs_draw = true;
        } else if event.keysym == Keysym::Tab || event.keysym == Keysym::Right {
            let num_regions = self.click_regions.len();
            if num_regions > 0 {
                if let Some(idx) = self.focused_region_idx {
                    self.focused_region_idx = Some((idx + 1) % num_regions);
                } else {
                    self.focused_region_idx = Some(0);
                }
                eprintln!("[RustBar] Focus moved to region: {:?}", self.focused_region_idx);
                self.needs_draw = true;
            }
        } else if event.keysym == Keysym::ISO_Left_Tab || event.keysym == Keysym::Left {
            let num_regions = self.click_regions.len();
            if num_regions > 0 {
                if let Some(idx) = self.focused_region_idx {
                    self.focused_region_idx = Some((idx + num_regions - 1) % num_regions);
                } else {
                    self.focused_region_idx = Some(num_regions - 1);
                }
                eprintln!("[RustBar] Focus moved back to region: {:?}", self.focused_region_idx);
                self.needs_draw = true;
            }
        } else if event.keysym == Keysym::Return {
            if let Some(idx) = self.focused_region_idx {
                if idx < self.click_regions.len() {
                    let action = self.click_regions[idx].action;
                    eprintln!("[RustBar] Executing action for focused region: {:?}", action);

                    if matches!(action, ModuleClickAction::Network | ModuleClickAction::Bluetooth | ModuleClickAction::Centerpiece | ModuleClickAction::ControlCenter) {
                        // Pause Rustbar interactivity while popup panel is open
                        if let Some(ref ls) = self.layer_surface {
                            ls.set_keyboard_interactivity(KeyboardInteractivity::None);
                            ls.commit();
                            let _ = conn.flush();
                        }
                    }

                    self.execute_action(action);
                    let _ = conn.flush();
                    self.needs_draw = true;
                }
            }
        } else if event.keysym == Keysym::space {
            if let Some(idx) = self.focused_region_idx {
                if idx < self.click_regions.len() {
                    let action = self.click_regions[idx].action;

                    if matches!(action, ModuleClickAction::Centerpiece) && centerpiece::is_showing_track() {
                        eprintln!("[RustBar] Space on Centerpiece: toggling lyrics mode.");
                        centerpiece::toggle(&mut self.centerpiece_state);
                        self.needs_draw = true;
                    } else {
                        eprintln!("[RustBar] Executing action for focused region (space=enter): {:?}", action);

                        if matches!(action, ModuleClickAction::Network | ModuleClickAction::Bluetooth | ModuleClickAction::Centerpiece | ModuleClickAction::ControlCenter) {
                            if let Some(ref ls) = self.layer_surface {
                                ls.set_keyboard_interactivity(KeyboardInteractivity::None);
                                ls.commit();
                                let _ = conn.flush();
                            }
                        }

                        self.execute_action(action);
                        let _ = conn.flush();
                        self.needs_draw = true;
                    }
                }
            }
        }
    }
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: Modifiers, _: u32) {}
}

impl PointerHandler for RustBar {
    fn pointer_frame(&mut self, _: &Connection, _qh: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for event in events {
            match event.kind {
                PointerEventKind::Motion { .. } => {
                    self.mouse_x = event.position.0;
                    self.mouse_y = event.position.1;
                }
                PointerEventKind::Press { button, .. } => {
                    if button == 0x110 { // BTN_LEFT
                        self.mouse_x = event.position.0;
                        self.mouse_y = event.position.1;
                        self.handle_pointer_click();
                        self.needs_draw = true;
                    }
                }
                _ => {}
            }
        }
    }
}

impl LayerShellHandler for RustBar {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        // The one-second timer opens a new one on whichever monitor is left.
        self.layer_surface = None;
        self.configured = false;
        self.focused_region_idx = None;
    }
    fn configure(&mut self, _: &Connection, _qh: &QueueHandle<Self>, _layer_surface: &LayerSurface, configure: LayerSurfaceConfigure, _: u32) {
        let (mut w, mut h) = configure.new_size;
        if w == 0 {
            w = 1900;
        }
        if h == 0 {
            h = 44;
        }
        self.width = w;
        self.height = h;
        self.configured = true;
        self.needs_draw = true;
        eprintln!("[RustBar] Configured layer surface size: {}x{}", self.width, self.height);
    }
}

delegate_compositor!(RustBar);
delegate_output!(RustBar);
delegate_shm!(RustBar);
delegate_seat!(RustBar);
delegate_keyboard!(RustBar);
delegate_pointer!(RustBar);
delegate_layer!(RustBar);
delegate_registry!(RustBar);

impl ProvidesRegistryState for RustBar {
    fn registry(&mut self) -> &mut RegistryState { &mut self.registry_state }
    registry_handlers![OutputState, SeatState];
}

fn main() {
    let conn = Connection::connect_to_env().expect("Failed to connect to Wayland display");
    let (globals, event_queue) = registry_queue_init(&conn).expect("Failed to initialize Wayland registry");
    let qh = event_queue.handle();

    let mut event_loop: EventLoop<RustBar> = EventLoop::try_new().expect("Failed to create Calloop event loop");
    let loop_handle = event_loop.handle();

    WaylandSource::new(conn.clone(), event_queue)
        .insert(loop_handle.clone())
        .expect("Failed to insert WaylandSource into EventLoop");

    let compositor = CompositorState::bind(&globals, &qh).expect("wl_compositor unavailable");
    let layer_shell = LayerShell::bind(&globals, &qh).expect("zwlr_layer_shell_v1 unavailable");
    let shm = Shm::bind(&globals, &qh).expect("wl_shm unavailable");

    let pool = SlotPool::new(3840 * 100 * 4, &shm).expect("Failed to create SlotPool");

    let mut app = RustBar {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        compositor_state: compositor,
        shm,
        layer_shell,
        _qh: qh.clone(),
        _seat: None,
        pool,
        layer_surface: None,
        width: 1900,
        height: 44,
        configured: false,
        needs_draw: false,
        hidden: false,
        theme: ThemeConfig::load(),
        font_cache: FontCache::new(FontWeight::Regular),
        workspace_state: get_workspace_state(),
        click_regions: Vec::new(),
        mouse_x: 0.0,
        mouse_y: 0.0,
        cpu_usage: 0,
        ram_display: api::stats::get_ram_display(),
        focused_region_idx: None,
        centerpiece_state: centerpiece::CenterpieceState::default(),
        vpnlock_state: vpnlock::read_state(),
        vpnlock_blink: true,
        timer_state: timer::TimerState::default(),
    };

    // Bind pointer and keyboard for all seats initialized in registry
    for seat in app.seat_state.seats() {
        let _ = app.seat_state.get_pointer(&qh, &seat);
        let _ = app.seat_state.get_keyboard(&qh, &seat, None);
        app._seat = Some(seat);
    }

    // Pick up a timer that was already running before a restart
    app.timer_state.reload();

    // Create LayerSurface on app instance
    app.create_layer_surface();

    let (tx, rx) = calloop::channel::channel::<AppEvent>();
    let tx_focus = tx.clone();

    let tx_volume = tx.clone();
    volume::start(move || {
        let _ = tx_volume.send(AppEvent::VolumeUpdate);
    });
    
    // Spawn background thread to listen for focus trigger on Unix socket
    std::thread::spawn(move || {
        let socket_path = paths::rustbar_socket();
        let _ = std::fs::remove_file(&socket_path);
        match std::os::unix::net::UnixListener::bind(&socket_path) {
            Ok(listener) => {
                for stream in listener.incoming() {
                    if let Ok(mut s) = stream {
                        use std::io::Read;
                        let mut buf = [0u8; 32];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let msg = String::from_utf8_lossy(&buf[..n]);
                        let msg_str = msg.trim();
                        if msg_str == "panel_closed" {
                            let _ = tx_focus.send(AppEvent::RestoreFocusIfActive);
                        } else if msg_str == "vpnlock_update" {
                            let _ = tx_focus.send(AppEvent::VpnLockUpdate);
                        } else if msg_str == "timer_update" {
                            let _ = tx_focus.send(AppEvent::TimerUpdate);
                        } else if msg_str == "volume_update" {
                            volume::refresh();
                        } else if msg_str == "bt_update" {
                            let tx = tx_focus.clone();
                            api::connectivity::refresh_bt(move || {
                                let _ = tx.send(AppEvent::BluetoothUpdate);
                            });
                        } else {
                            let _ = tx_focus.send(AppEvent::RequestFocus);
                        }
                    }
                }
            }
            Err(e) => {
                eprintln!("[RustBar] Socket bind error: {:?}", e);
            }
        }
    });

    let conn_clone = conn.clone();
    loop_handle.insert_source(rx, move |event, _, state: &mut RustBar| {
        match event {
            calloop::channel::Event::Msg(AppEvent::Update) => {
                state.workspace_state = get_workspace_state();
                state.theme = ThemeConfig::load();
                state.needs_draw = true;
            }
            calloop::channel::Event::Msg(AppEvent::VpnLockUpdate) => {
                state.vpnlock_state = vpnlock::read_state();
                state.needs_draw = true;
            }
            calloop::channel::Event::Msg(AppEvent::TimerUpdate) => {
                state.timer_state.reload();
                state.needs_draw = true;
            }
            calloop::channel::Event::Msg(AppEvent::BluetoothUpdate | AppEvent::VolumeUpdate) => {
                state.needs_draw = true;
            }
            calloop::channel::Event::Msg(AppEvent::SetHidden(hidden)) => {
                state.set_hidden(hidden);
                let _ = conn_clone.flush();
            }
            // Keyboard navigation on an invisible bar would just swallow keys
            calloop::channel::Event::Msg(AppEvent::RequestFocus) if state.hidden => {}
            calloop::channel::Event::Msg(AppEvent::RequestFocus) => {
                eprintln!("[RustBar] Focus command received. Requesting Wayland keyboard focus.");
                if let Some(ref ls) = state.layer_surface {
                    ls.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
                    ls.commit();
                    let _ = conn_clone.flush();
                }
                // Pre-focus the first interactive element when keyboard focus is acquired
                eprintln!("[RustBar] Setting focused_region_idx = Some(0) unconditionally. click_regions len = {}", state.click_regions.len());
                state.focused_region_idx = Some(0);
                state.needs_draw = true;
            }
            calloop::channel::Event::Msg(AppEvent::RestoreFocusIfActive) => {
                if state.focused_region_idx.is_some() {
                    eprintln!("[RustBar] Restoring keyboard focus to rustbar as navigation mode is active.");
                    if let Some(ref ls) = state.layer_surface {
                        ls.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
                        ls.commit();
                        let _ = conn_clone.flush();
                    }
                    state.needs_draw = true;
                }
            }
            _ => {}
        }
    }).expect("Failed to insert channel source");

    let tx_clone = tx.clone();
    listen_hyprland_events(move |event| {
        let _ = tx_clone.send(match event {
            HyprlandEvent::Workspaces => AppEvent::Update,
            HyprlandEvent::SetHidden(hidden) => AppEvent::SetHidden(hidden),
        });
    });

    // 1-second interval timer for stat updates and dynamic theme reloading
    let timer = calloop::timer::Timer::from_duration(Duration::from_secs(1));
    loop_handle.insert_source(timer, move |_, _, state: &mut RustBar| {
        if state.layer_surface.is_none() {
            state.create_layer_surface();
        }
        let new_theme = ThemeConfig::load();
        if new_theme != state.theme {
            state.theme = new_theme;
        }
        // Update system stats here (once per second) — NOT in the render path
        // This prevents double-calling get_cpu_usage() which would always return 0
        state.cpu_usage = api::stats::get_cpu_usage();
        state.ram_display = api::stats::get_ram_display();
        // VPN lock: catches tunnel drops even without a socket message
        state.vpnlock_state = vpnlock::read_state();
        state.vpnlock_blink = !state.vpnlock_blink;
        state.needs_draw = true;
        calloop::timer::TimeoutAction::ToDuration(Duration::from_secs(1))
    }).expect("Failed to insert timer source");

    // Fast timer driving lyrics line-sync + slide animation and the countdown border
    let lyrics_timer = calloop::timer::Timer::from_duration(Duration::from_millis(33));
    loop_handle.insert_source(lyrics_timer, move |_, _, state: &mut RustBar| {
        if centerpiece::tick(&mut state.centerpiece_state) {
            state.needs_draw = true;
        }
        if state.timer_state.tick() {
            state.needs_draw = true;
        }
        calloop::timer::TimeoutAction::ToDuration(Duration::from_millis(33))
    }).expect("Failed to insert lyrics timer source");

    loop {
        let res = event_loop.dispatch(Duration::from_millis(16), &mut app);
        if let Err(e) = res {
            eprintln!("[RustBar] EventLoop error: {:?}", e);
            break;
        }

        if app.configured && app.needs_draw {
            app.redraw();
            let _ = conn.flush();
        }
    }
}
