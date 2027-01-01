//! The cross-fade from the splash into the real window.
//!
//! Once the splash is up it takes a picture of itself, blurred background
//! included, and puts that on the layer above, exactly in place: the veil. When
//! the app's window opens it appears underneath. Many apps start with a window
//! that is too small or empty, so the veil waits for the finished picture and
//! only then fades out.
//!
//! The veil has to be there beforehand, because showing it only when the window
//! opens is a frame too late and flickers. As it does not belong to a
//! workspace, it goes away whenever the windows on screen change.

use crate::Splash;
use smithay_client_toolkit::{
    compositor::{CompositorState, Region},
    globals::GlobalData,
    shell::{
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerSurface},
        WaylandSurface,
    },
    shm::slot::{Buffer, SlotPool},
};
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use wayland_client::{
    globals::GlobalList,
    protocol::{wl_output::WlOutput, wl_shm, wl_surface::WlSurface},
    QueueHandle,
};
use wayland_protocols::wp::alpha_modifier::v1::client::{
    wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1, wp_alpha_modifier_v1::WpAlphaModifierV1,
};

pub const FADE: Duration = Duration::from_millis(250);

/// Position (global, logical) and size of a window.
pub type Rect = (i32, i32, i32, i32);

pub struct Picture {
    pub rect: Rect,
    width: usize,
    height: usize,
    rgb: Vec<u8>,
}

/// Photographs a part of the screen. Blocks, so not for the main thread.
pub fn photograph(rect: Rect) -> Option<Picture> {
    let region = format!("{},{} {}x{}", rect.0, rect.1, rect.2, rect.3);
    // grim waits forever for an output that is switched off.
    let mut grim = Command::new("timeout")
        .args(["2", "grim", "-t", "ppm", "-g", &region, "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut data = Vec::new();
    let read = grim.stdout.take()?.read_to_end(&mut data);
    let ok = grim.wait().ok()?.success();
    read.ok().filter(|_| ok)?;
    let (width, height, rgb) = parse_ppm(data)?;
    Some(Picture { rect, width, height, rgb })
}

/// Apps get this long to fill their window, and to draw something in it.
const FILL_TIME: Duration = Duration::from_millis(2000);
const EMPTY_TIME: Duration = Duration::from_millis(700);

/// Waits until a window has drawn its whole area. Blocks.
pub fn wait_until_drawn(stable_id: &str) {
    let start = Instant::now();
    let mut filled_since = None;
    while start.elapsed() < FILL_TIME {
        let shot = Command::new("timeout")
            .args(["1", "grim", "-T", stable_id, "-t", "png", "-l", "0", "-"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        let Some(shot) = shot.ok().and_then(|o| tiny_skia::Pixmap::decode_png(&o.stdout).ok()) else {
            return;
        };
        if is_filled(&shot) {
            let since = *filled_since.get_or_insert_with(Instant::now);
            if has_content(&shot) || since.elapsed() > EMPTY_TIME {
                return;
            }
        } else {
            filled_since = None;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// Whether the window's picture reaches its right and bottom edge; what the app
/// has not covered yet is transparent.
fn is_filled(p: &tiny_skia::Pixmap) -> bool {
    let (w, h) = (p.width(), p.height());
    if w < 16 || h < 16 {
        return true;
    }
    let drawn = |x, y| p.pixel(x, y).is_some_and(|c| c.alpha() > 0);
    let right = (1..20).filter(|i| drawn(w - 6, h * i / 20)).count();
    let bottom = (1..20).filter(|i| drawn(w * i / 20, h - 6)).count();
    right >= 17 && bottom >= 17
}

/// Whether there is more than one plain colour.
fn has_content(p: &tiny_skia::Pixmap) -> bool {
    let first = p.pixels()[p.pixels().len() / 2];
    // Every 7th pixel: finds text and icons, and is quick.
    p.pixels().iter().step_by(7).filter(|c| **c != first).count() > 50
}

/// Binary PPM without comments, as grim writes it.
fn parse_ppm(mut data: Vec<u8>) -> Option<(usize, usize, Vec<u8>)> {
    let mut pos = 0;
    let mut fields = Vec::new();
    while fields.len() < 4 {
        let len = data.get(pos..)?.iter().position(u8::is_ascii_whitespace)?;
        fields.push(std::str::from_utf8(&data[pos..pos + len]).ok()?.to_string());
        pos += len + 1;
    }
    let (w, h) = (fields[1].parse().ok()?, fields[2].parse().ok()?);
    let rgb = data.split_off(pos);
    (fields[0] == "P6" && fields[3] == "255" && w > 0 && h > 0 && rgb.len() == w * h * 3).then_some((w, h, rgb))
}

/// The compositor features the veil needs. Without them the app fades in by itself.
pub struct Fader {
    layers: LayerShell,
    alpha: WpAlphaModifierV1,
}

impl Fader {
    pub fn bind(globals: &GlobalList, qh: &QueueHandle<Splash>) -> Option<Self> {
        Some(Self {
            layers: LayerShell::bind(globals, qh).ok()?,
            alpha: globals.bind(qh, 1..=1, GlobalData).ok()?,
        })
    }
}

pub struct Veil {
    layer: LayerSurface,
    alpha: WpAlphaModifierSurfaceV1,
    pub picture: Picture,
    buffer: Option<Buffer>,
    started: Option<Instant>,
}

impl Veil {
    pub fn new(
        fader: &Fader,
        compositor: &CompositorState,
        qh: &QueueHandle<Splash>,
        output: &WlOutput,
        origin: (i32, i32),
        picture: Picture,
    ) -> Option<Self> {
        let rect = picture.rect;
        let surface = compositor.create_surface(qh);
        let alpha = fader.alpha.get_surface(&surface, qh, GlobalData);
        alpha.set_multiplier(u32::MAX);
        let layer =
            fader.layers.create_layer_surface(qh, surface, Layer::Top, Some("launch-splash"), Some(output));
        layer.set_anchor(Anchor::TOP | Anchor::LEFT);
        layer.set_exclusive_zone(-1);
        layer.set_margin(rect.1 - origin.1, 0, 0, rect.0 - origin.0);
        layer.set_size(rect.2 as u32, rect.3 as u32);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        // Clicks go to the window below.
        layer.set_input_region(Some(Region::new(compositor).ok()?.wl_region()));
        layer.commit();
        Some(Self { layer, alpha, picture, buffer: None, started: None })
    }

    pub fn is(&self, layer: &LayerSurface) -> bool {
        self.layer.wl_surface() == layer.wl_surface()
    }

    pub fn is_surface(&self, surface: &WlSurface) -> bool {
        self.layer.wl_surface() == surface
    }

    pub fn draw(&mut self, pool: &mut SlotPool) {
        let p = &self.picture;
        let (w, h) = (p.width as i32, p.height as i32);
        let Ok((buffer, canvas)) = pool.create_buffer(w, h, w * 4, wl_shm::Format::Xrgb8888) else { return };
        for (to, from) in canvas.chunks_exact_mut(4).zip(p.rgb.chunks_exact(3)) {
            to.copy_from_slice(&[from[2], from[1], from[0], 255]);
        }
        let surface = self.layer.wl_surface();
        surface.set_buffer_scale((w / p.rect.2.max(1)).max(1));
        surface.attach(Some(buffer.wl_buffer()), 0, 0);
        surface.damage_buffer(0, 0, w, h);
        surface.commit();
        self.buffer = Some(buffer);
    }

    /// Starts fading; false if the veil was not on screen yet.
    pub fn start(&mut self, qh: &QueueHandle<Splash>) -> bool {
        if self.buffer.is_none() {
            return false;
        }
        self.started = Some(Instant::now());
        self.step(qh);
        true
    }

    /// One frame of the fade.
    pub fn step(&mut self, qh: &QueueHandle<Splash>) {
        let Some(started) = self.started else { return };
        let t = (started.elapsed().as_secs_f64() / FADE.as_secs_f64()).min(1.0);
        // Smoothstep: no visible start or stop.
        let left = 1.0 - t * t * (3.0 - 2.0 * t);
        self.alpha.set_multiplier((left * u32::MAX as f64) as u32);
        let surface = self.layer.wl_surface();
        // Hyprland repaints only what is reported as changed, and a new
        // multiplier alone does not count.
        surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
        if t < 1.0 {
            surface.frame(qh, surface.clone());
        }
        surface.commit();
    }
}

impl Drop for Veil {
    fn drop(&mut self) {
        self.alpha.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::{has_content, is_filled, parse_ppm};
    use tiny_skia::{Color, Pixmap, Rect, Transform};

    #[test]
    fn recognises_unfinished_windows() {
        let mut p = Pixmap::new(400, 300).unwrap();
        let mut paint = tiny_skia::Paint::default();
        paint.set_color(Color::from_rgba8(43, 42, 51, 255));
        p.fill_rect(Rect::from_xywh(0.0, 0.0, 200.0, 300.0).unwrap(), &paint, Transform::identity(), None);
        assert!(!is_filled(&p));
        p.fill(Color::from_rgba8(43, 42, 51, 255));
        assert!(is_filled(&p) && !has_content(&p));
        paint.set_color(Color::WHITE);
        p.fill_rect(Rect::from_xywh(10.0, 10.0, 80.0, 20.0).unwrap(), &paint, Transform::identity(), None);
        assert!(has_content(&p));
    }

    #[test]
    fn reads_grim_pictures() {
        let good = b"P6\n2 1\n255\nabcdef".to_vec();
        assert_eq!(parse_ppm(good), Some((2, 1, b"abcdef".to_vec())));
        assert_eq!(parse_ppm(b"P6\n2 1\n255\nabc".to_vec()), None);
        assert_eq!(parse_ppm(b"P6\n2".to_vec()), None);
        assert_eq!(parse_ppm(Vec::new()), None);
    }
}
