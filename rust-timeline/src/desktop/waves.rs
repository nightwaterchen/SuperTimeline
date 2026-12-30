use super::*;
use std::f32::consts::TAU;

const CLASSIC: usize = 3;
pub(super) const PATTERN_COUNT: usize = 18;
pub(super) const PRESET_GROUPS: [[usize; 6]; 3] = [
    [0, 5, 6, 9, 10, 11],
    [1, 4, 7, 12, 13, 14],
    [2, 8, 3, 15, 16, 17],
];

/// `f32::hypot` calls into libm; the point grids only need plain small-value lengths.
trait Hyp {
    fn hyp(self, other: f32) -> f32;
}
impl Hyp for f32 {
    #[inline]
    fn hyp(self, other: f32) -> f32 {
        (self * self + other * other).sqrt()
    }
}

pub(super) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn band(d: f32, k: f32) -> f32 {
    (-d * d * k).exp()
}

fn pulse(a: f32) -> f32 {
    0.5 + 0.5 * a.cos()
}

fn crest(pattern: usize, u: f32, v: f32, t: f32, tall: bool, center: Vec2, cut: f32) -> f32 {
    let (cx, cy) = (center.x, center.y);
    match pattern {
        0 => {
            let d = if tall {
                ((u + 0.32) / (1.1 + 2. * (cx - 0.5)).clamp(0.6, 1.16)).hyp((v - cy - 0.055) / 0.43)
            } else {
                ((u - cx - 0.54) / 0.57).hyp((1.24 - v) / 1.15)
            } - 1.;
            band(d, 12.) * (0.35 + 0.65 * pulse(14. * d - t).powi(2))
        }
        1 => {
            let dx = u - cx - 0.075;
            let dy = v - cy;
            let bend = 0.6 * (3.24 * dx).sin();
            let front = dy + bend + 0.074 * (6. * dx - t).sin();
            let back = dy - bend + 0.074 * (6. * dx + t).sin();
            (band(front, 34.) * (0.67 + 0.33 * pulse(11. * dx - t))).max(
                band(back, 34.) * (0.67 + 0.33 * pulse(11. * dx + t)) * (1. - band(front, 15.)),
            )
        }
        4 => {
            let x = u - cx - 0.11;
            let d = v - 0.14 - x.abs() * if x < 0. { 1.5 } else { 2.1 };
            band(d, if d < 0. { 68. } else { 13. }) * (0.58 + 0.42 * pulse(8. * v + t))
        }
        5 => pulse((16. + 2.5 * t.sin()) * (1.26 - v).atan2(u + 0.12) - 0.8 * t.cos()).powi(3),
        6 => {
            let x = (u - 0.80) * 1.85;
            let y = v - 1.06;
            pulse(2. * y.atan2(x) - 8. * x.hyp(y) - t).powi(4)
        }
        7 => {
            let d = u - 0.50 - 0.43 * (v - 0.48 - 0.10 * t.sin()).abs() - 0.105 * t.cos();
            band(d, 135.).max(0.72 * band(d - 0.205 + 0.06 * t.sin(), 290.))
        }
        8 => {
            let stripe = (u + 0.21 * v + cut * 0.065) * 6.;
            let k = stripe.round();
            let y = v - (2. + k.rem_euclid(2.)) * t / TAU + 0.33 * (k * 4.12 + cut).sin();
            let d = y - y.round();
            band(stripe - k, 24.)
                * band(d, if d < 0. { 12. } else { 42. })
                * (1. - smooth(0.35, 0.50, d.abs()))
        }
        9 => {
            let r1 = ((u + 0.22) * 0.9).hyp((v - 1.28) * 0.75) - 0.95;
            let r2 = ((u - 1.18) * 0.85).hyp((v + 0.32) * 0.8) - 1.02;
            let w1 = band(r1, 58.) * (0.28 + 0.72 * pulse(16. * r1 - t).powi(2));
            let w2 = band(r2, 54.) * (0.28 + 0.72 * pulse(15. * r2 + t * 0.8).powi(2));
            (w1 + w2 + 0.75 * (w1 * w2).max(0.).sqrt()).min(1.)
        }
        10 => {
            let a = ((u - 0.92) * 0.95).hyp((v - 1.35) * 0.82);
            let b = ((u - 0.80 - 0.03 * t.sin()) * 0.95).hyp((v - 1.22) * 0.82);
            let crescent = (band(a - 1.02, 26.) - 0.72 * band(b - 0.94, 38.)).max(0.);
            (crescent * 1.65 * (0.75 + 0.35 * pulse(4. * u - t))).min(1.)
        }
        11 => {
            let dx = (u + 0.18) * 1.25;
            let dy = (v + 0.22) * 0.92;
            let r = dx.hyp(dy);
            let ang = dy.atan2(dx) + 2.6 * (r + 0.35).ln() - t * 0.7;
            (band(r - 0.95, 2.6) * pulse(3.2 * ang).powi(2) * 1.15).min(1.)
        }
        12 => {
            let a = u * 3.4 + v * 1.35 + 0.08 * t.sin();
            let b = u * 2.1 - v * 1.85 - 0.07 * t.cos();
            let la = band((a - a.round()).abs(), 55.) * (0.55 + 0.45 * pulse(5. * v - t));
            let lb = band((b - b.round()).abs(), 42.) * (0.50 + 0.50 * pulse(4. * u + t));
            (la.max(lb) + 0.35 * la * lb).min(1.)
        }
        13 => {
            let s = u * 2.6 + 0.12 * t.sin();
            let fl = s.floor();
            let step = fl * 0.34 + smooth(0.62, 0.95, s - fl) * 0.34;
            let d = v - 0.82 + step * 0.95;
            (band(d, 75.) * (0.65 + 0.35 * pulse(10. * u - t)) + 0.45 * band(d + 0.24, 110.))
                .min(1.)
        }
        14 => {
            let split_x = 0.36 + 0.04 * t.sin();
            if u < split_x {
                band(v - (0.62 - (split_x - u) * 0.45), 110.)
            } else {
                let du = u - split_x;
                let d1 = v - (0.62 - du * 0.85);
                let d2 = v - (0.62 + du * 0.38);
                (band(d1, 95.) * (0.7 + 0.3 * pulse(9. * du - t))).max(0.82 * band(d2, 80.))
            }
        }
        15 => {
            let warp = v * 2.4 + 0.26 * (3.6 * u + 0.5 * (2. * v).sin()).sin() - t * 0.32;
            let frac = warp - warp.floor();
            band(frac - 0.5, 28. + 38. * u) * (0.5 + 0.5 * pulse(3.5 * u + v * 2.))
        }
        16 => {
            let inv = 1. - v;
            let bend = u + 0.28 * inv * inv * (1. + 0.28 * (t + u * 3.).sin());
            let lane = bend * 5.2;
            band(lane - lane.round(), 36.) * smooth(0.06, 0.42, v) * (0.45 + 0.55 * v)
        }
        17 => {
            let mist = 0.62 * band(v - 0.66 - 0.14 * (3.2 * u - t * 0.5).sin(), 18.);
            let gx = u * 9.5;
            let gy = v * 4.2;
            let ix = gx.floor();
            let iy = gy.floor();
            let h = (ix * 127.1 + iy * 311.7 + cut * 19.3).sin() * 43_758.547;
            let rnd = h - h.floor();
            let spark = if rnd > 0.68 {
                let px = (rnd * 7.13).fract();
                let py = (rnd * 13.37).fract();
                let dist = (gx - ix - px).hyp((gy - iy - py) * 1.3);
                band(dist, 26.) * (0.45 + 0.55 * pulse(t * (1. + rnd) + rnd * 6.))
            } else {
                0.
            };
            (mist + spark).min(1.)
        }
        _ => band(
            v - cy - 0.235 * (5. * (u - 0.58) - t).sin() - 0.036 * (9. * u - 2. * t).sin(),
            28.,
        ),
    }
}

pub(super) fn paint(
    ui: &Ui,
    rect: Rect,
    origin: Pos2,
    color: Color32,
    pattern: usize,
    active: bool,
    reduced: bool,
) {
    paint_field(
        ui,
        rect,
        Rect::from_min_max(origin, rect.max),
        color,
        FieldPattern {
            pattern,
            active,
            reduced,
            seed: 0,
            center: Vec2::splat(0.5),
            labels: &[],
        },
    );
}

pub(super) struct FieldPattern<'a> {
    pub pattern: usize,
    pub active: bool,
    pub reduced: bool,
    pub seed: u64,
    pub center: Vec2,
    pub labels: &'a [Rect],
}

pub(super) fn paint_field(
    ui: &Ui,
    rect: Rect,
    field: Rect,
    color: Color32,
    FieldPattern {
        pattern,
        active,
        reduced,
        seed,
        center,
        labels,
    }: FieldPattern<'_>,
) {
    let visible = rect.shrink(1.).intersect(ui.clip_rect());
    if !visible.is_positive() {
        return;
    }
    let classic = active || pattern == CLASSIC;
    let phase = if reduced {
        0.
    } else {
        let fps = if active { 30 } else { 20 };
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(1000 / fps));
        ui.input(|input| (input.time % 120.) as f32) * TAU / 120.
    };
    let size = field.size().max(vec2(1., 1.));
    let step = if active {
        (size.x.min(size.y) / 18.).clamp(3.2, 6.8)
    } else if size.x < 260. {
        3.5
    } else {
        4.
    };
    let mut mesh = egui::Mesh::default();
    let x0 = ((visible.left() - field.left()) / step).floor() as i32;
    let x1 = ((visible.right() - field.left()) / step).ceil() as i32;
    let y0 = ((visible.top() - field.top()) / step).floor() as i32;
    let y1 = ((visible.bottom() - field.top()) / step).ceil() as i32;
    let cut = (seed % 1999) as f32 / 999. - 1.;
    let painter = ui.painter().with_clip_rect(visible);
    let noise = classic.then(|| Noise::new(seed));
    // Round dots become textured quads in one mesh, like egui's own small circles,
    // instead of thousands of separately tessellated circle shapes per frame.
    let ppp = ui.ctx().pixels_per_point();
    let discs = (!classic).then(|| Discs::get(ui.ctx()));
    let mut round = egui::Mesh::with_texture(
        discs
            .as_ref()
            .map_or_else(Default::default, |d| d.texture.id()),
    );
    // One quad per grid cell at most; reserving up front avoids repeated regrowth.
    let cells = ((x1 - x0).max(0) * (y1 - y0).max(0)) as usize;
    let target = if classic { &mut mesh } else { &mut round };
    target.vertices.reserve(cells * 4);
    target.indices.reserve(cells * 6);
    for i in x0..x1 {
        let x = (i as f32 + 0.5) * step;
        let u = x / size.x;
        let column = noise.as_ref().map(|n| n.column(u, phase, x, size.x));
        for j in y0..y1 {
            let y = (j as f32 + 0.5) * step;
            let v = y / size.y;
            let point = field.min + vec2(x, y);
            let fade = labels.iter().fold(1_f32, |gain, label| {
                let dx = (label.left() - point.x)
                    .max(point.x - label.right())
                    .max(0.);
                let dy = (label.top() - point.y)
                    .max(point.y - label.bottom())
                    .max(0.);
                let strength = if classic {
                    let distance = dx.hyp(dy);
                    0.70_f32.powi(
                        [9., 6., 4., 2., 0.]
                            .into_iter()
                            .filter(|p| distance <= *p)
                            .count() as i32,
                    )
                } else {
                    0.16 + 0.84
                        * smooth(
                            0.,
                            1.,
                            (dx / (rect.width() * 0.18).min(44.))
                                .hyp(dy / (rect.height() * 0.25).min(18.)),
                        )
                };
                gain.min(strength)
            });
            if let Some((noise, column)) = noise.as_ref().zip(column) {
                let (side, bright) = noise.dot(column, u, v, i, j, phase);
                if active && side == 0. {
                    continue;
                }
                let side = side.max(0.14);
                let dot = Rect::from_center_size(point, Vec2::splat(step * side));
                mesh.add_colored_rect(dot, color.gamma_multiply(fade * 0.83));
                if bright {
                    let light = color.lerp_to_gamma(Color32::from_rgb(255, 243, 213), 0.86);
                    mesh.add_colored_rect(
                        dot.shrink(step * side * 0.21),
                        light.gamma_multiply(fade * 0.52),
                    );
                }
            } else {
                let k = crest(
                    pattern,
                    u,
                    v,
                    phase * 5.,
                    size.y > size.x * 0.75,
                    center,
                    cut,
                );
                let strength = 0.20 + 0.80 * k * (1.4 - 0.4 * k);
                let radius = step * 0.46 * (0.115 + (strength - 0.115) * fade);
                let fill = color.gamma_multiply(0.57);
                let radius_px = radius * ppp;
                let cutoff = radius_px * 2_f32.powf(0.25);
                let disc = discs
                    .as_ref()
                    .and_then(|d| d.discs.iter().find(|x| cutoff <= x.0));
                match disc {
                    Some(&(r, w, uv)) => round.add_rect_with_uv(
                        Rect::from_center_size(point, Vec2::splat(radius_px * w / (ppp * r))),
                        uv,
                        fill,
                    ),
                    None => {
                        painter.circle_filled(point, radius, fill);
                    }
                }
            }
        }
    }
    if !mesh.indices.is_empty() {
        painter.add(egui::Shape::mesh(mesh));
    }
    if !round.indices.is_empty() {
        painter.add(egui::Shape::mesh(round));
    }
}

/// Anti-aliased discs rasterized the way egui's font atlas prepares them
/// (radii 0.5 to 8 px in half-octave steps), kept in a small texture of their own.
#[derive(Clone)]
pub(super) struct Discs {
    pub(super) texture: egui::TextureHandle,
    mode: egui::epaint::AlphaFromCoverage,
    /// Radius and width in texels, and the UV rectangle.
    pub(super) discs: std::sync::Arc<Vec<(f32, f32, Rect)>>,
}
impl Discs {
    pub(super) fn get(ctx: &egui::Context) -> Self {
        let id = egui::Id::new("wave-discs");
        let mode = ctx.style().visuals.text_alpha_from_coverage;
        if let Some(found) = ctx
            .data(|d| d.get_temp::<Self>(id))
            .filter(|d| d.mode == mode)
        {
            return found;
        }
        let radii: Vec<f32> = (0..)
            .map(|i| 2_f32.powf(i as f32 / 2. - 1.))
            .take_while(|r| *r <= 8.)
            .collect();
        let sizes: Vec<usize> = radii
            .iter()
            .map(|r| 2 * (r + 0.5).ceil() as usize + 1)
            .collect();
        let (width, height) = (
            sizes.iter().map(|w| w + 1).sum::<usize>(),
            sizes[sizes.len() - 1],
        );
        let mut image = egui::ColorImage::filled([width, height], Color32::TRANSPARENT);
        let mut discs = Vec::with_capacity(radii.len());
        let mut x0 = 0;
        for (&r, &w) in radii.iter().zip(&sizes) {
            let hw = (w / 2) as i32;
            for dx in -hw..=hw {
                for dy in -hw..=hw {
                    let distance = ((dx * dx + dy * dy) as f32).sqrt();
                    let coverage = (r + 0.5 - distance).clamp(0., 1.);
                    image[((x0 as i32 + hw + dx) as usize, (hw + dy) as usize)] =
                        mode.color_from_coverage(coverage);
                }
            }
            let uv = Rect::from_min_max(
                pos2(x0 as f32 / width as f32, 0.),
                pos2((x0 + w) as f32 / width as f32, w as f32 / height as f32),
            );
            discs.push((r, w as f32, uv));
            x0 += w + 1;
        }
        let made = Self {
            texture: ctx.load_texture("wave-discs", image, egui::TextureOptions::LINEAR),
            mode,
            discs: std::sync::Arc::new(discs),
        };
        ctx.data_mut(|d| d.insert_temp(id, made.clone()));
        made
    }
}

// Match the UTF-16 identifier and the five independent noise channels in waves.js.
pub(super) fn seed_of(id: &str) -> u64 {
    id.encode_utf16().fold(0x811c9dc5u64, |h, c| {
        ((h ^ u64::from(c)) * 0x01000193) & 0x7fffffff
    })
}
struct Noise([[f32; 8]; 5]);
impl Noise {
    fn new(seed: u64) -> Self {
        let unit = |n: u64| {
            let mut x = seed ^ (n * 0x45d9f3b);
            for _ in 0..2 {
                x = ((x ^ (x >> 16)) * 0x45d9f3b) & 0x7fffffff;
            }
            (x ^ (x >> 16)) as f32 / 0x7fffffffu32 as f32
        };
        Self([17, 91, 233, 419, 587].map(|c| {
            let mut a = [0.; 8];
            for (i, f) in [0.72, 1.31, 2.18, 3.77].into_iter().enumerate() {
                a[2 * i] = f * (0.88 + 0.24 * unit(c + i as u64 * 41)) * TAU;
                a[2 * i + 1] = unit(c + i as u64 * 67 + 13) * TAU;
            }
            a
        }))
    }
    fn sample(&self, x: f32, c: usize, p: f32) -> f32 {
        let a = &self.0[c];
        ((x * a[0] + p + a[1]).sin()
            + 0.52 * (x * a[2] - 2. * p + a[3]).sin()
            + 0.28 * (x * a[4] + 3. * p + a[5]).sin()
            + 0.14 * (x * a[6] - 4. * p + a[7]).sin())
            / 1.94
    }
    fn column(&self, u: f32, p: f32, x: f32, w: f32) -> [f32; 3] {
        let center = 0.70 - u * 0.36
            + self.sample(u, 0, p) * 0.15
            + self.sample(u * 0.64 + 0.21, 1, p) * 0.045;
        let half = 0.25 + (self.sample(u * 0.82 + 0.37, 2, p) + 1.) * 0.055;
        let quiet = (0.64 + 0.36 * smooth(0.24, 0.60, u))
            .min(1. - 0.46 * smooth((w - 104.).max(w * 0.76), w, x));
        [center, half, quiet]
    }
    fn dot(
        &self,
        [center, half, quiet]: [f32; 3],
        u: f32,
        v: f32,
        i: i32,
        j: i32,
        p: f32,
    ) -> (f32, bool) {
        let edge = self.sample(u * 1.34 + v * 0.22, 3, p) * 0.13;
        let distance = (v - center).abs() / half;
        let profile = 1. - smooth(0.45, 1.08, distance + edge);
        if profile <= 0. {
            return (0., false);
        }
        let ridge = 1. - smooth(0.05, 0.64, distance);
        let density = (self.sample(u * 1.72 + v * 0.16, 4, p) + 1.) * 0.5;
        let coverage = ((0.10 + profile * 0.54 + ridge * 0.24 + density * 0.10) * quiet).min(0.96);
        let random = |s: f64| {
            let n =
                (f64::from(i) * 12.9898 + f64::from(j) * 78.233 + s * 37.719).sin() * 43758.5453;
            (n - n.floor()) as f32
        };
        if random(73.) > coverage {
            return (0., false);
        }
        let side = (0.18 + profile * 0.40 + ridge * 0.27 + density * 0.08)
            * (0.86 + random(109.) * 0.20)
            * quiet.sqrt();
        (side.clamp(0.14, 0.94), ridge > 0.66 && random(151.) > 0.58)
    }
}

#[test]
fn classic_wave_matches_reference_schedule() {
    // Counts, highlights and side lengths sampled from waves.js on a 308 by 65 card.
    let seed = seed_of("demo-schedule-6");
    assert_eq!(seed, 2139318563);
    let noise = Noise::new(seed);
    for (second, expected, highlights, total) in [
        (0, 510, 80, 306.64202),
        (17, 500, 84, 298.57167),
        (45, 446, 79, 267.88693),
        (90, 468, 75, 289.59630),
        (120, 510, 80, 306.64202),
    ] {
        let p = second as f32 * TAU / 120.;
        let (mut count, mut bright, mut sum) = (0, 0, 0_f64);
        for i in 0..85 {
            let x = (i as f32 + 0.5) * 65. / 18.;
            let u = x / 308.;
            let col = noise.column(u, p, x, 308.);
            for j in 0..18 {
                let (side, light) = noise.dot(col, u, (j as f32 + 0.5) / 18., i, j, p);
                count += i32::from(side > 0.);
                bright += i32::from(light);
                sum += f64::from(side);
            }
        }
        assert_eq!((count, bright), (expected, highlights), "t={second}");
        assert!((sum - total).abs() < 0.001, "t={second}, sum={sum}");
    }
}
