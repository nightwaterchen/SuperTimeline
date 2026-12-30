//! Period totals and their contributing schedules share one fixed grid of moving square dots.
use super::*;
use crate::waves::smooth;
use std::f32::consts::{FRAC_PI_2, TAU};

#[test]
fn dots_flow_and_lift_reverses_without_jumping_or_overshooting() {
    let grid = Dot::grid();
    assert!(grid.len() > 200);
    let sides = |phase: f32| {
        grid.iter()
            .map(|dot| dot.side(phase, 17, 0.))
            .collect::<Vec<_>>()
    };
    let start = sides(0.);
    assert_ne!(start, sides(TAU / 120.));
    assert!(
        start
            .iter()
            .zip(sides(TAU))
            .all(|(a, b)| (a - b).abs() < 0.001)
    );
    let arc = Arc::category(0., TAU / 2.);
    assert!(!arc.hit(Vec2::ZERO) && !arc.hit(vec2(0., -42.)));
    assert!(arc.hit(vec2(42., 0.)) && !arc.hit(vec2(-42., 0.)));
    let mut lift = Spring::default();
    for _ in 0..8 {
        assert!(lift.settle(1., 1. / 60., false));
    }
    let peak = lift.value;
    lift.settle(0., 1. / 60., false);
    assert!((lift.value - peak).abs() < 0.1);
    for _ in 0..60 {
        lift.settle(0., 1. / 60., false);
        assert!((0. ..=1.).contains(&lift.value));
    }
    assert_eq!(lift.value, 0.);
    assert!(!lift.settle(1., 1. / 60., true));
    assert_eq!(lift.value, 1.);
}

const SIZE: f32 = 136.;
const OUTER: f32 = SIZE * 0.41;
const INNER: f32 = OUTER * 0.64;
const LIFT: f32 = 10.;
pub(super) const DIAMETER: f32 = 52.;
const ZOOM: f32 = DIAMETER / SIZE;
const DOT_STEP: f32 = 1.9;

/// Month and year count their own rows. Unlike a timed projection, these
/// include entries without clock times and can represent several occurrences.
#[derive(Default)]
pub(super) struct Counts {
    pub totals: Vec<i64>,
    pub parts: Vec<Vec<Counted>>,
    pub done: i64,
    series: std::collections::HashMap<String, usize>,
}

pub(super) struct Counted {
    pub title: String,
    pub occurrences: i64,
    pub repeated: bool,
}

impl Counts {
    pub fn reset(&mut self, categories: usize) {
        self.totals.resize(categories, 0);
        self.totals.fill(0);
        self.parts.resize_with(categories, Vec::new);
        for parts in &mut self.parts {
            parts.clear();
        }
        self.done = 0;
        self.series.clear();
    }

    pub fn add(&mut self, cat: usize, title: &str, done: bool) {
        self.totals[cat] += 1;
        self.done += i64::from(done);
        self.parts[cat].push(Counted {
            title: title.to_owned(),
            occurrences: 1,
            repeated: false,
        });
    }

    pub fn event(&mut self, event: &EventItem) {
        if event.sleep || event.is_prep {
            return;
        }
        let cat = event.cat_idx;
        if event.repeat.is_some()
            && let Source::Schedule(id, _) = &event.source
        {
            // Count each occurrence, but keep one hover target per schedule id.
            if let Some(&index) = self.series.get(id) {
                self.parts[cat][index].occurrences += 1;
                self.totals[cat] += 1;
                self.done += i64::from(event.done);
            } else {
                let index = self.parts[cat].len();
                self.series.insert(id.clone(), index);
                self.add(cat, &event.title, event.done);
                self.parts[cat][index].repeated = true;
            }
        } else {
            self.add(cat, &event.title, event.done);
        }
    }

    pub fn waiting(&mut self, v: &View<'_>, items: &[week::Waiting]) {
        for item in items {
            if let Source::Schedule(id, _) = &item.key
                && data::schedule(v.snap, id)
                    .is_ok_and(|s| s.extra.get("sleep").and_then(|x| x.as_bool()) == Some(true))
            {
                continue;
            }
            self.add(item.cat, &item.title, false);
        }
    }
}

#[derive(Default)]
pub(super) struct Ring {
    slices: Vec<Slice>,
    dots: Vec<Dot>,
}

#[derive(Default)]
struct Slice {
    share: Spring,
    lift: Spring,
}

#[derive(Default)]
struct Spring {
    value: f32,
    velocity: f32,
}

impl Spring {
    // Critical damping preserves velocity if the pointer turns round mid-lift.
    fn settle(&mut self, target: f32, dt: f32, reduced: bool) -> bool {
        let k = TAU / 0.42;
        let left = self.value - target;
        let b = self.velocity + k * left;
        let decay = (-k * dt).exp();
        self.velocity = (self.velocity - k * b * dt) * decay;
        self.value = target + (left + b * dt) * decay;
        if reduced || ((target - self.value).abs() < 0.0005 && self.velocity.abs() < 0.01) {
            self.value = target;
            self.velocity = 0.;
            false
        } else {
            true
        }
    }
}

struct Dot {
    pos: Vec2,
    radius: f32,
    angle: f32,
    density: f32,
    noise: f64,
}

impl Dot {
    fn grid() -> Vec<Self> {
        let step = DOT_STEP / ZOOM;
        let count = (SIZE / step).ceil() as usize;
        let mut dots = Vec::new();
        for row in 0..count {
            for column in 0..count {
                let pos =
                    vec2(column as f32 + 0.5, row as f32 + 0.5) * step - Vec2::splat(SIZE / 2.);
                let radius = pos.length();
                if !(INNER..=OUTER).contains(&radius) {
                    continue;
                }
                dots.push(Self {
                    pos,
                    radius,
                    angle: (pos.angle() + FRAC_PI_2).rem_euclid(TAU),
                    density: smooth(0.38, 1., (radius - INNER) / (OUTER - INNER)),
                    noise: column as f64 * 12.9898 + row as f64 * 78.233,
                });
            }
        }
        dots.sort_by(|a, b| a.angle.total_cmp(&b.angle));
        dots
    }

    fn side(&self, phase: f32, seed: usize, lift: f32) -> f32 {
        let wave = (self.radius * 0.22 - phase * 3.).sin()
            + ((self.angle - FRAC_PI_2) * 3. + phase * 5.).sin()
            + ((self.pos.x + self.pos.y + SIZE) * 0.075 + phase * 7.).sin();
        let noise = ((self.noise + seed as f64 * 37.719).sin() * 43758.5453).rem_euclid(1.) as f32;
        let scale = 0.30 + self.density * 0.34 + smooth(-1.55, 1.55, wave) * 0.22 + lift * 0.10;
        DOT_STEP * (scale * (0.84 + noise * 0.28)).clamp(0.24, 0.94)
    }
}

#[derive(Clone, Copy)]
struct Arc {
    start: f32,
    end: f32,
}

impl Arc {
    fn category(start: f32, sweep: f32) -> Self {
        let gap = (sweep * 0.18).clamp(0.012, 0.075).min(sweep * 0.5);
        Self {
            start: start + gap / 2.,
            end: start + sweep - gap / 2.,
        }
    }

    fn contains(self, angle: f32) -> bool {
        self.start <= angle && angle < self.end
    }

    fn offset(self, lift: f32) -> Vec2 {
        Vec2::angled((self.start + self.end) / 2. - FRAC_PI_2) * (lift * LIFT)
    }

    fn hit(self, pointer: Vec2) -> bool {
        (INNER - 3.4..=OUTER + LIFT + 3.4).contains(&pointer.length())
            && self.contains((pointer.angle() + FRAC_PI_2).rem_euclid(TAU))
    }

    // Round the inner and outer corners by trimming a quadratic curve from each end.
    fn covers(self, dot: &Dot, left: f32, right: f32) -> bool {
        let span = self.end - self.start;
        let r = dot.radius;
        let corner = |distance: f32, size: f32| (size.sqrt() - distance.sqrt()).max(0.).powi(2);
        let trim = corner(OUTER - r, ((OUTER - INNER) * 0.34).min(OUTER * span * 0.18))
            + corner(r - INNER, ((OUTER - INNER) * 0.28).min(INNER * span * 0.24));
        (dot.angle - self.start) * r >= trim * left && (self.end - dot.angle) * r >= trim * right
    }
}

impl Ring {
    pub(super) fn show(&mut self, ui: &Ui, v: &View<'_>, center: Pos2, counts: Option<&Counts>) {
        let totals = if let Some(counts) = counts {
            &counts.totals[..]
        } else if v.cat_totals.is_empty() {
            &v.totals[..]
        } else {
            v.cat_totals
        };
        let rect = Rect::from_center_size(center, Vec2::splat(DIAMETER));
        if !ui.is_rect_visible(rect) {
            return;
        }
        if self.dots.is_empty() {
            self.dots = Dot::grid();
        }
        let response = ui.interact(rect, ui.id().with("totals-ring"), Sense::hover());
        let pointer = response.hover_pos().map(|p| (p - center) / ZOOM);
        let (time, dt) = ui.input(|i| (i.time, i.stable_dt.min(0.1)));
        let phase = if v.reduced {
            0.
        } else {
            (time % 120.) as f32 * TAU / 120.
        };
        let total = totals.iter().sum::<i64>();
        let empty = total == 0;
        let count = if empty { 5 } else { totals.len() };
        let reset = self.slices.len() != count;
        self.slices.resize_with(count, Slice::default);
        let mut arcs = Vec::with_capacity(count);
        let mut moving = false;
        let mut start = 0.;
        for (i, slice) in self.slices.iter_mut().enumerate() {
            let share = if empty {
                0.2
            } else {
                totals[i] as f32 / total as f32
            };
            moving |= slice.share.settle(share, dt, v.reduced || empty || reset);
            let sweep = slice.share.value * TAU;
            arcs.push(Arc::category(start, sweep));
            start += sweep;
        }
        let hit = pointer.filter(|_| !empty).and_then(|p| {
            // Follow the lifted segment even when its ends move across a neighbour.
            arcs.iter()
                .zip(&self.slices)
                .position(|(arc, slice)| {
                    let lift = slice.lift.value;
                    lift > 0.5
                        && arc.hit(p - arc.offset(lift))
                        && (p - arc.offset(lift)).length() <= OUTER + 3.4
                })
                .or_else(|| arcs.iter().position(|arc| arc.hit(p)))
        });
        let mut strongest = 0_f32;
        for (i, slice) in self.slices.iter_mut().enumerate() {
            moving |=
                slice
                    .lift
                    .settle(if hit == Some(i) { 1. } else { 0. }, dt, v.reduced || empty);
            strongest = strongest.max(slice.lift.value);
        }
        if moving {
            ui.ctx().request_repaint();
        } else if !v.reduced {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
        let mut mesh = egui::Mesh::default();
        let min_side = 1. / ui.pixels_per_point();
        let mut detail = None;
        for (i, arc) in arcs.iter().copied().enumerate() {
            if arc.end <= arc.start {
                continue;
            }
            let lift = self.slices[i].lift.value;
            let offset = arc.offset(lift);
            let base = if empty { v.theme.hair } else { v.cat_color(i) };
            let alpha = if empty {
                0.46
            } else {
                0.88 * (1. - strongest * 0.72) + lift * 0.72
            };
            let seed = if empty { 101 } else { 17 + i * 41 };
            let visible_parts = if !empty && totals[i] > 0 && (lift > 0.001 || hit == Some(i)) {
                counts.map_or_else(|| v.parts[i].len(), |c| c.parts[i].len())
            } else {
                0
            };
            let family = style::color_family(base, v.theme.dark);
            let mut start = arc.start;
            for n in 0..visible_parts.max(1) {
                let mut color = base;
                let mut sweep = arc.end - arc.start;
                if n < visible_parts {
                    let (title, amount, color_hint, repeated) = if let Some(c) = counts {
                        let item = &c.parts[i][n];
                        (&item.title, item.occurrences, None, item.repeated)
                    } else {
                        let (index, minutes) = v.parts[i][n];
                        let event = &v.events[index];
                        (&event.title, minutes, event.color, false)
                    };
                    sweep *= amount as f32 / totals[i] as f32;
                    let target = v
                        .theme
                        .mono
                        .or(color_hint)
                        .unwrap_or(family[n % family.len()]);
                    color = base.lerp_to_gamma(target, lift);
                    if hit == Some(i)
                        && let Some(p) = pointer
                    {
                        let local = p - offset;
                        let at = if arc.hit(local) { local } else { p };
                        let angle = (at.angle() + FRAC_PI_2).rem_euclid(TAU);
                        if (start..start + sweep).contains(&angle) {
                            detail = Some((i, title, amount, totals[i], repeated));
                        }
                    }
                }
                let gap = (sweep * 0.22).min(0.032) * lift / 2.;
                let first = n == 0;
                let last = n + 1 >= visible_parts;
                let section = Arc {
                    start: start + if first { 0. } else { gap },
                    end: start + sweep - if last { 0. } else { gap },
                };
                start += sweep;
                let color = color.gamma_multiply(alpha);
                let a = self.dots.partition_point(|d| d.angle < section.start);
                let b = self.dots.partition_point(|d| d.angle < section.end);
                for dot in &self.dots[a..b] {
                    if !section.covers(
                        dot,
                        if first { 1. } else { lift },
                        if last { 1. } else { lift },
                    ) {
                        continue;
                    }
                    let side = dot.side(phase, seed, lift);
                    // Keep subpixel dots visible on a 1x display.
                    let square = Rect::from_center_size(
                        center + (offset + dot.pos) * ZOOM,
                        Vec2::splat(side.max(min_side)),
                    );
                    mesh.add_colored_rect(square, color.gamma_multiply((side / min_side).min(1.)));
                }
            }
        }
        ui.painter().add(egui::Shape::mesh(mesh));
        if let Some((i, title, amount, total, repeated)) = detail {
            let percent = (amount * 100 + total / 2) / total;
            if counts.is_some() {
                egui::Tooltip::for_widget(&response).show(|ui| {
                    let unit = if repeated { "次" } else { "件" };
                    ui.label(egui::RichText::new(format!("{title} · {amount} {unit}")).strong());
                    ui.colored_label(
                        v.cat_color(i),
                        format!("{} · 共 {total} 件 · 占该类 {percent}%", v.cats[i].name),
                    );
                });
                return;
            }
            let duration = match (amount / 60, amount % 60) {
                (0, m) => format!("{m}分钟"),
                (h, 0) => format!("{h}小时"),
                (h, m) => format!("{h}小时{m}分"),
            };
            egui::Tooltip::for_widget(&response).show(|ui| {
                ui.label(egui::RichText::new(title).strong());
                ui.colored_label(
                    v.cat_color(i),
                    format!("{} · {percent}% · {duration}", v.cats[i].name),
                );
            });
        }
    }
}
