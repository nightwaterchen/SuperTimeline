//! Keep the previous frame outside an expanding circle. The new theme underneath
//! is the live UI, so events, text layout and window controls never move.
use super::*;
use std::sync::{Arc, OnceLock};

pub(super) struct Reveal {
    pub(super) center: Pos2,
    screen: Rect,
    old: Arc<OnceLock<egui::TextureHandle>>,
    start: Option<f64>,
}

impl Reveal {
    pub fn capture(ctx: &egui::Context, center: Pos2) -> Self {
        let screen = ctx.viewport_rect();
        let old = Arc::new(OnceLock::new());
        let frame = old.clone();
        let ui = ctx.clone();
        // This callback runs last, including the partially revealed frame on a
        // fast second click. It reads this window only, once, without disk I/O.
        ctx.debug_painter().add(egui::PaintCallback {
            rect: screen,
            callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |info, painter| {
                let size = info.screen_size_px;
                let limit = ui.input(|i| i.max_texture_side);
                if size.iter().all(|&n| n > 0 && n as usize <= limit) {
                    let image = painter.read_screen_rgba(size);
                    let _ = frame.set(ui.load_texture(
                        "theme-before",
                        image,
                        egui::TextureOptions::NEAREST,
                    ));
                }
            })),
        });
        ctx.request_repaint();
        Self {
            center,
            screen,
            old,
            start: None,
        }
    }

    pub fn paint(&mut self, ctx: &egui::Context) -> bool {
        let Some(old) = self.old.get() else {
            return false;
        };
        if self.screen != ctx.viewport_rect() {
            return false;
        }
        let now = ctx.input(|i| i.time);
        let progress = ((now - *self.start.get_or_insert(now)) / 0.38) as f32;
        if progress >= 1. {
            return false;
        }
        let extent = (self.center - self.screen.min)
            .max(self.screen.max - self.center)
            .length()
            + 2.;
        let radius = egui::lerp(12.0..=extent, egui::emath::easing::quadratic_out(progress));
        let pixel = ctx.pixels_per_point().recip();
        let mut mesh = egui::Mesh::with_texture(old.id());
        // Two strips: one physical pixel of antialiasing, then the opaque
        // remainder. Screen-space UVs keep the old image pinned to the window.
        const SEGMENTS: u32 = 192;
        for i in 0..SEGMENTS {
            let dir = Vec2::angled(std::f32::consts::TAU * i as f32 / SEGMENTS as f32);
            for (distance, color) in [
                (radius, Color32::TRANSPARENT),
                (radius + pixel, Color32::WHITE),
                (extent * 1.01, Color32::WHITE),
            ] {
                let pos = self.center + dir * distance;
                let uv = ((pos - self.screen.min) / self.screen.size()).to_pos2();
                mesh.vertices.push(egui::epaint::Vertex { pos, uv, color });
            }
            for band in [0, 1] {
                let a = i * 3 + band;
                let b = (i + 1) % SEGMENTS * 3 + band;
                mesh.add_triangle(a, b, a + 1);
                mesh.add_triangle(b, b + 1, a + 1);
            }
        }
        ctx.debug_painter().add(mesh);
        ctx.request_repaint();
        true
    }
}
