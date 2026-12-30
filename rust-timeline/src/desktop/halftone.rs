//! Shows how far a running item has come in its own picture: the part gone by is the plain
//! picture, the part still to come is the same picture in dots, and the line between them
//! keeps flowing. Works on any picture: the dots take their colours from it.
use super::waves::{Discs, smooth};
use super::*;
use std::{collections::HashMap, f32::consts::TAU};

/// Where the part still to come begins: right of an x, or below a y where a card is as tall
/// as it is long.
#[derive(Clone, Copy)]
pub(super) enum Edge {
    Across(f32),
    Down(f32),
}

type DotColors = HashMap<[usize; 2], Vec<[f32; 3]>>;

pub(super) struct Picture {
    texture: egui::TextureHandle,
    /// Small copy with its tones evened out, which the dots take their colours from.
    tones: image::RgbImage,
    /// For each card size: the part of the picture shown and the colour of every dot.
    cells: HashMap<[usize; 2], (Rect, Vec<[f32; 3]>)>,
    /// The same for a card whose size keeps changing, around the middle of what it shows.
    steady: Option<(Pos2, DotColors)>,
}

impl Picture {
    /// Covers come from the web: PNG, JPEG, WebP or GIF, and often far larger than a card.
    pub(super) fn read(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<Self> {
        let mut image = image::load_from_memory(bytes).ok()?;
        if image.width().max(image.height()) > 900 {
            image = image.thumbnail(900, 900);
        }
        let mut tones = image.thumbnail(360, 360).into_rgb8();
        even_out(&mut tones);
        let size = [image.width() as usize, image.height() as usize];
        let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &image.into_rgba8());
        let texture = ctx.load_texture(
            format!("timeline-{name}"),
            pixels,
            egui::TextureOptions::LINEAR,
        );
        Some(Self {
            texture,
            tones,
            cells: HashMap::new(),
            steady: None,
        })
    }

    /// Fills the card with the picture. A running item gives `edge`. A card that is being
    /// opened and closed is `steady`: the picture must not jump while the size changes.
    pub(super) fn paint(
        &mut self,
        ui: &Ui,
        r: Rect,
        corner: f32,
        edge: Option<Edge>,
        steady: bool,
        reduced: bool,
    ) {
        let ppp = ui.ctx().pixels_per_point();
        // Whole pixels, or the dots beat against the screen's grid.
        let coarse = if steady {
            4.0
        } else {
            (r.width().min(r.height()) / 22.0).clamp(3.0, 6.0)
        };
        let step = (coarse * ppp).round() / ppp;
        let [cols, rows] = [
            (r.width() / step).ceil() as usize,
            (r.height() / step).ceil() as usize,
        ];
        // A window being resized passes through many sizes.
        if self.cells.len() > 40 {
            self.cells.clear();
        }
        let tones = &self.tones;
        let (uv, cells): (Rect, &[[f32; 3]]) = if steady {
            let (middle, sizes) = self
                .steady
                .get_or_insert_with(|| (crop(tones, vec2(300.0, 90.0)).center(), HashMap::new()));
            let size = vec2(tones.width() as f32, tones.height() as f32);
            let shown = (r.size() * (size.x / r.width()).min(size.y / r.height()) / size)
                .min(Vec2::splat(0.9999));
            let uv = Rect::from_center_size(
                middle.clamp((shown / 2.0).to_pos2(), pos2(1.0, 1.0) - shown / 2.0),
                shown,
            );
            if sizes.len() > 200 {
                sizes.clear();
            }
            let cells: &[_] = match edge {
                Some(_) => sizes
                    .entry([cols, rows])
                    .or_insert_with(|| sample(tones, uv, [cols, rows])),
                None => &[],
            };
            (uv, cells)
        } else {
            let (uv, cells) = self.cells.entry([cols, rows]).or_insert_with(|| {
                let uv = crop(tones, r.size());
                (uv, sample(tones, uv, [cols, rows]))
            });
            (*uv, cells)
        };
        let picture = egui::epaint::RectShape::filled(r, corner, Color32::WHITE);
        ui.painter()
            .add(picture.with_texture(self.texture.id(), uv));
        let Some(edge) = edge else { return };

        // Whole turns in 120 s, so the loop has no seam.
        let turn = if reduced {
            0.0
        } else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(33));
            ui.input(|i| (i.time % 120.0) as f32) * TAU / 120.0
        };
        // How far a point lies in the part still to come, across the flowing line.
        let ahead = |p: Pos2| match edge {
            Edge::Across(x) => {
                let v = (p.y - r.top()) / r.height();
                p.x - x - 9.5 * (v * 7.0 + 21.0 * turn).sin() - 6.5 * (v * 13.0 - 15.0 * turn).sin()
            }
            // An hour is a finger high here, so the line stays close to its minute.
            Edge::Down(y) => {
                let u = p.x - r.left();
                2.4 * (p.y - y)
                    - 7.0 * (u / 17.0 + 21.0 * turn).sin()
                    - 4.0 * (u / 8.0 - 15.0 * turn).sin()
            }
        };
        // Half the width of the card at a height, inside its rounded corners.
        let half = |y: f32| {
            let into = (corner - (y - r.top()).min(r.bottom() - y)).clamp(0.0, corner);
            r.width() / 2.0 - corner + (corner * corner - into * into).sqrt()
        };

        // The picture steps back behind the dots.
        let mut shade = egui::Mesh::default();
        let (across, down) = (cols as u32, 2 * rows as u32);
        for j in 0..=down {
            let y = egui::lerp(r.y_range(), j as f32 / down as f32);
            for i in 0..=across {
                let x = r.center().x + half(y) * (2.0 * i as f32 / across as f32 - 1.0);
                let depth = smooth(-10.0, 54.0, ahead(pos2(x, y)));
                shade.colored_vertex(pos2(x, y), Color32::from_black_alpha((130.0 * depth) as u8));
                if i < across && j < down {
                    let n = j * (across + 1) + i;
                    shade.add_triangle(n, n + 1, n + across + 1);
                    shade.add_triangle(n + 1, n + across + 2, n + across + 1);
                }
            }
        }
        ui.painter().add(shade);

        let discs = Discs::get(ui.ctx());
        let mut dots = egui::Mesh::with_texture(discs.texture.id());
        for (n, color) in cells.iter().enumerate() {
            let at = r.min + vec2((n % cols) as f32 + 0.5, (n / cols) as f32 + 0.5) * step;
            let ahead = ahead(at);
            let shown = smooth(-10.0, 38.0, ahead);
            let wave = 0.5
                + 0.5 * ((at.x - r.left()) / 16.8 + (at.y - r.top()) / 17.6 - 25.0 * turn).sin();
            let radius = step * egui::lerp(0.50..=0.33 + 0.13 * wave, smooth(-5.0, 80.0, ahead));
            // Whole dots only, along the edge and in the corners.
            let whole = (at.y - r.center().y).abs() + radius <= r.height() / 2.0
                && (at.x - r.center().x).abs() + radius <= half(at.y);
            if shown == 0.0 || !whole {
                continue;
            }
            let px = radius * ppp;
            let &(size, width, uv) = discs
                .discs
                .iter()
                .find(|d| px <= d.0 * 1.19)
                .unwrap_or(&discs.discs[discs.discs.len() - 1]);
            let [red, green, blue] = color.map(|c| (c * 1.12 + 6.0).clamp(0.0, 255.0) as u8);
            dots.add_rect_with_uv(
                Rect::from_center_size(at, Vec2::splat(px * width / (ppp * size))),
                uv,
                Color32::from_rgb(red, green, blue).gamma_multiply(shown),
            );
        }
        ui.painter().add(dots);
    }
}

/// The part of the picture a card shows: its full width or height, moved along the other
/// side to where the picture has the most detail, with a slight pull towards the middle.
fn crop(image: &image::RgbImage, card: Vec2) -> Rect {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let size = vec2(w as f32, h as f32);
    let shown = card * (size.x / card.x).min(size.y / card.y) / size;
    let upright = shown.y < shown.x;
    let at = |x: usize, y: usize| luma(image.get_pixel(x as u32, y as u32).0.map(f32::from));
    let lines = if upright { h } else { w };
    let mut detail = vec![0.0_f32; lines];
    for y in 1..h {
        for x in 1..w {
            let edge = (at(x, y) - at(x - 1, y)).abs() + (at(x, y) - at(x, y - 1)).abs();
            detail[if upright { y } else { x }] += edge;
        }
    }
    let span = ((if upright { shown.y } else { shown.x }) * lines as f32).round() as usize;
    let room = lines.saturating_sub(span);
    let score = |from: usize| {
        let off = if room == 0 {
            0.0
        } else {
            (from as f32 / room as f32 - 0.5).abs() * 2.0
        };
        detail[from..from + span].iter().sum::<f32>() * (1.0 - 0.25 * off * off)
    };
    let from = (0..=room)
        .max_by(|&a, &b| score(a).total_cmp(&score(b)))
        .unwrap_or(0) as f32
        / lines as f32;
    let min = if upright {
        pos2((1.0 - shown.x) * 0.5, from)
    } else {
        pos2(from, (1.0 - shown.y) * 0.5)
    };
    Rect::from_min_size(min, shown)
}

fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Spreads a flat, dark or washed-out picture over the full range and lifts pure black, so
/// that a dot stands out from the gap around it in every picture.
fn even_out(image: &mut image::RgbImage) {
    let mut levels: Vec<f32> = image.pixels().map(|p| luma(p.0.map(f32::from))).collect();
    levels.sort_by(f32::total_cmp);
    let low = levels[levels.len() * 2 / 100];
    let high = levels[levels.len() * 98 / 100];
    let gain = (205.0 / (high - low).max(1.0)).clamp(1.0, 1.5);
    let middle = (low + high) * 0.5;
    let center = middle.clamp(105.0, 150.0);
    for p in image.pixels_mut() {
        p.0 = p.0.map(|c| {
            (34.0 + ((f32::from(c) - middle) * gain + center) * 0.87).clamp(0.0, 255.0) as u8
        });
    }
}

/// Mean colour of every cell, with the edges between cells sharpened.
fn sample(image: &image::RgbImage, uv: Rect, [cols, rows]: [usize; 2]) -> Vec<[f32; 3]> {
    let size = vec2(image.width() as f32, image.height() as f32);
    let span = |from: f32, to: f32, limit: u32| {
        let a = (from as u32).min(limit - 1);
        a..(to.ceil() as u32).clamp(a + 1, limit)
    };
    let cell = uv.size() * size / vec2(cols as f32, rows as f32);
    let origin = uv.min.to_vec2() * size;
    let mut mean = Vec::with_capacity(cols * rows);
    for row in 0..rows {
        for col in 0..cols {
            let from = origin + cell * vec2(col as f32, row as f32);
            let (mut sum, mut count) = ([0.0; 3], 0.0);
            for y in span(from.y, from.y + cell.y, image.height()) {
                for x in span(from.x, from.x + cell.x, image.width()) {
                    let p = image.get_pixel(x, y).0;
                    sum = std::array::from_fn(|i| sum[i] + f32::from(p[i]));
                    count += 1.0;
                }
            }
            mean.push(sum.map(|c| c / count));
        }
    }
    (0..mean.len())
        .map(|n| {
            let (col, row) = (n % cols, n / cols);
            let around = [
                row * cols + col.saturating_sub(1),
                row * cols + (col + 1).min(cols - 1),
                row.saturating_sub(1) * cols + col,
                (row + 1).min(rows - 1) * cols + col,
            ];
            std::array::from_fn(|i| {
                let near = around.iter().map(|&m| mean[m][i]).sum::<f32>() / 4.0;
                mean[n][i] + 0.5 * (mean[n][i] - near)
            })
        })
        .collect()
}
