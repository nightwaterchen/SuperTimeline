//! The original Flutter SolarCycleHeader, drawn in the navigation row itself.
use super::*;
use std::f32::consts::{PI, TAU};
use super_timeline_rust::domain::solar::{
    DeviceLocation, LunarTimes, SolarTimes, lunar_illumination,
};

#[derive(Clone)]
struct Sky {
    sun: SolarTimes,
    moon: LunarTimes,
    region: String,
    minute: NaiveDateTime,
    offset: i32,
}

#[cfg(windows)]
fn region() -> Option<String> {
    let mut code = [0_u16; 16];
    // The Windows region preference is sufficient for the offline estimate.
    // GetUserDefaultGeoName returns a count including the trailing NUL.
    let len = unsafe { windows::Win32::Globalization::GetUserDefaultGeoName(&mut code) };
    (len > 1).then(|| String::from_utf16_lossy(&code[..len as usize - 1]))
}
#[cfg(not(windows))]
fn region() -> Option<String> {
    None
}

impl Sky {
    fn get(ctx: &egui::Context, now: NaiveDateTime, demo: bool) -> Self {
        let id = egui::Id::new(("solar-cycle", demo));
        let minute = now.date().and_hms_opt(now.hour(), now.minute(), 0).unwrap();
        let offset = if demo {
            480
        } else {
            chrono::Local::now().offset().local_minus_utc() / 60
        };
        // Lunar rise/set search is independent of the frame rate of the schedule animations.
        if let Some(sky) = ctx.data(|d| d.get_temp::<Self>(id))
            && sky.minute == minute
            && sky.offset == offset
        {
            return sky;
        }
        let code = if demo { None } else { region() };
        let location = DeviceLocation::fallback(code.as_deref(), offset);
        let date = minute.date();
        let sun = if demo {
            SolarTimes {
                sunrise: date.and_hms_opt(6, 12, 0).unwrap(),
                sunset: date.and_hms_opt(18, 18, 0).unwrap(),
            }
        } else {
            SolarTimes::calculate(date, offset, &location)
        };
        let mut moon = LunarTimes::calculate(minute, offset, &location, sun);
        if demo {
            moon.moonrise = date.and_hms_opt(16, 42, 0).unwrap();
        }
        let region = if demo {
            "演示".to_owned()
        } else if location.region_label == "本机地区" {
            "时区估算".to_owned()
        } else {
            format!("{} · 估算", location.region_label)
        };
        let sky = Self {
            sun,
            moon,
            region,
            minute,
            offset,
        };
        ctx.data_mut(|d| d.insert_temp(id, sky.clone()));
        sky
    }
}

fn day_ratio(t: NaiveDateTime) -> f32 {
    t.time().num_seconds_from_midnight() as f32 / 86_400.
}

struct Track {
    rise: f32,
    set: f32,
    horizon: Rect,
    above: f32,
    below: f32,
    color: Color32,
}
impl Track {
    fn point(&self, time: f32) -> Pos2 {
        let duration = (self.set - self.rise).rem_euclid(1.).max(0.08);
        let elapsed = (time - self.rise).rem_euclid(1.);
        let dy = if elapsed <= duration {
            -(PI * elapsed / duration).sin() * self.above
        } else {
            (PI * (elapsed - duration) / (1. - duration).max(0.08)).sin() * self.below
        };
        pos2(
            self.horizon.left() + time * self.horizon.width(),
            self.horizon.top() + dy,
        )
    }

    fn draw(&self, p: &egui::Painter, primary: bool) {
        let (first, last) = (self.rise.min(self.set), self.rise.max(self.set));
        let wraps = self.rise > self.set;
        for (begin, end, up) in [(0., first, wraps), (first, last, !wraps), (last, 1., wraps)] {
            if end - begin <= 0.001 {
                continue;
            }
            let count = if up {
                90
            } else {
                ((end - begin) * 120.).round().max(12.) as usize
            };
            let points: Vec<_> = (0..=count)
                .map(|i| self.point(begin + (end - begin) * i as f32 / count as f32))
                .collect();
            let (weight, opacity): (f32, f32) = match (up, primary) {
                (true, true) => (1.7, 0.9),
                (true, false) => (0.9, 0.24),
                (false, true) => (1.25, 0.5),
                (false, false) => (0.8, 0.16),
            };
            let stroke = Stroke::new(weight, self.color.gamma_multiply(opacity));
            if up {
                p.add(egui::Shape::line(points, stroke));
            } else {
                let (dash, gap) = if primary { (5.6, 4.2) } else { (4.2, 5.4) };
                p.extend(egui::Shape::dashed_line(&points, stroke, dash, gap));
            }
        }
        for at in [self.rise, self.set] {
            let center = self.point(at);
            if primary {
                p.circle_filled(center, 2.15, self.color.gamma_multiply(0.94));
            } else {
                p.circle_stroke(
                    center,
                    1.45,
                    Stroke::new(0.8_f32, self.color.gamma_multiply(0.38)),
                );
            }
        }
    }

    fn guide(&self, p: &egui::Painter, center: Pos2, color: Color32) {
        let base = pos2(center.x, self.horizon.top());
        p.line_segment(
            [base, center],
            Stroke::new(0.9_f32, color.gamma_multiply(0.42)),
        );
        p.circle_filled(base, 1.7, color.gamma_multiply(0.78));
    }
}

fn draw_moon(p: &egui::Painter, center: Pos2, phase: f64, blue: Color32, light: Color32) {
    let radius = 5.2;
    p.circle_filled(center, 9.2, blue.gamma_multiply(0.14));
    p.circle_filled(center, radius, blue.gamma_multiply(0.16));
    let lit = lunar_illumination(phase);
    let fill = light.gamma_multiply(0.94);
    if lit >= 0.99 {
        p.circle_filled(center, radius, fill);
    } else if lit > 0.01 {
        // Pair points on the circular limb with the Flutter cubic terminator.
        // Triangles also work for a concave crescent (a convex polygon does not).
        let side = if phase < 0.5 { radius } else { -radius };
        let control = side * (phase as f32 * TAU).cos() * 4. / 3.;
        let mut mesh = egui::Mesh::default();
        for i in 0..=24 {
            let f = i as f32 / 24.;
            let y = 2. * f * f * (3. - 2. * f) - 1.;
            let edge = side * (1. - y * y).max(0.).sqrt();
            let terminator = 3. * f * (1. - f) * control;
            for x in [edge, terminator] {
                mesh.colored_vertex(center + vec2(x, y * radius), fill);
            }
            if i > 0 {
                let j = i * 2;
                mesh.add_triangle(j - 2, j - 1, j);
                mesh.add_triangle(j - 1, j, j + 1);
            }
        }
        p.add(mesh);
    }
    p.circle_stroke(
        center,
        radius,
        Stroke::new(0.72_f32, light.gamma_multiply(0.58)),
    );
}

pub(super) fn paint(ui: &Ui, r: Rect, v: &View, demo: bool) {
    if r.width() < 54. {
        return;
    }
    let sky = Sky::get(ui.ctx(), v.now, demo);
    let t = v.theme;
    let day = sky.sun.is_daylight_at(v.now);
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let compact = r.width() < 320.;
    let inset = if compact { 10. } else { 18. };
    let h = 34.;
    let horizon = Rect::from_min_size(
        pos2(r.left() + inset, r.top() + h * 0.54 + 3.),
        vec2(r.width() - 2. * inset, 0.),
    );
    p.line_segment(
        [horizon.min, horizon.max],
        Stroke::new(0.8_f32, t.muted.gamma_multiply(0.56)),
    );
    let solar = Track {
        rise: day_ratio(sky.sun.sunrise),
        set: day_ratio(sky.sun.sunset),
        horizon,
        above: (h * 0.36).min(horizon.width() * 0.1),
        below: h * 0.19,
        color: t.ink,
    };
    let lunar = Track {
        rise: day_ratio(sky.moon.moonrise),
        set: day_ratio(sky.moon.moonset),
        horizon,
        above: (h * 0.29).min(horizon.width() * 0.08),
        below: h * 0.14,
        color: style::rgb(if t.dark { 0x55a9e8 } else { 0x22679d }),
    };
    let (main, other, labels) = if day {
        (
            &solar,
            &lunar,
            [(sky.sun.sunrise, "日出"), (sky.sun.sunset, "日落")],
        )
    } else {
        (
            &lunar,
            &solar,
            [(sky.moon.moonrise, "月出"), (sky.moon.moonset, "月落")],
        )
    };
    other.draw(&p, false);
    main.draw(&p, true);
    let at = day_ratio(v.now);
    if day {
        let center = solar.point(at);
        let gold = style::rgb(if t.dark { 0xf2c500 } else { 0xb97900 });
        solar.guide(&p, center, gold);
        p.circle_filled(center, 9.2, gold.gamma_multiply(0.18));
        p.circle_filled(center, 4., gold);
        for i in 0..8 {
            let ray = Vec2::angled(i as f32 * PI / 4.);
            p.line_segment(
                [center + ray * 6., center + ray * 8.],
                Stroke::new(1.15_f32, gold),
            );
        }
    }
    let opacity = if day { 0.46 } else { 1. }
        * if sky.moon.is_above_horizon_at(v.now) {
            1.
        } else {
            0.55
        };
    let center = lunar.point(at);
    let blue = lunar.color.gamma_multiply(opacity);
    lunar.guide(&p, center, blue);
    draw_moon(
        &p,
        center,
        sky.moon.phase,
        blue,
        t.ink.gamma_multiply(opacity),
    );

    let mut center_free = !compact;
    for (time, name) in labels {
        let x = main
            .point(day_ratio(time))
            .x
            .clamp(r.left() + 27., r.right() - 27.);
        center_free &= (x - r.center().x).abs() > 65.;
        p.text(
            pos2(x, r.bottom() - 8.),
            Align2::CENTER_CENTER,
            format!("{} {name}", time.format("%H:%M")),
            FontId::proportional(11.0),
            t.ink,
        );
    }
    if center_free {
        p.text(
            pos2(r.center().x, r.bottom() - 8.),
            Align2::CENTER_CENTER,
            sky.region,
            FontId::proportional(11.0),
            t.muted,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overnight_track_meets_the_horizon_and_joins_at_midnight() {
        let arc = Track {
            rise: 0.75,
            set: 0.25,
            horizon: Rect::from_min_size(pos2(10., 20.), vec2(300., 0.)),
            above: 10.,
            below: 6.,
            color: Color32::WHITE,
        };
        assert_eq!(arc.point(0.75), pos2(235., 20.));
        assert!((arc.point(0.25).y - 20.).abs() < 0.001);
        assert_eq!(arc.point(0.).y, arc.point(1.).y);
        assert_eq!(arc.point(0.).y, 10.);
        assert_eq!(arc.point(0.5).y, 26.);
    }
}
