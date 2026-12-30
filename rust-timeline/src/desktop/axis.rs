//! The week axis and the expandable rows shared by week and year.
use super::week::{GUTTER, bold, line, row_heights};
use super::*;
use egui::Rangef;

pub(super) const HEAD: f32 = 46.;
/// Trackpad or finger movement that goes to the next category.
const TURN: f32 = 50.;

/// Days on the week axis are numbered from the common era.
pub(super) fn date_of(n: i32) -> NaiveDate {
    NaiveDate::from_num_days_from_ce_opt(n).unwrap_or(NaiveDate::MAX)
}
/// Points of wheel that move one day.
const WHEEL: f64 = 44.;

/// Cell edges across the page.
pub(super) struct Axis {
    field: Rangef,
    at: f64,
    /// How wide a cell opens under the pointer.
    open: f32,
    first: i32,
    edges: Vec<f32>,
}

impl Axis {
    /// The week moves freely through the calendar, keeping its focus at the centre.
    fn week(field: Rangef, at: f64) -> Self {
        let first = (at - 3.5).floor() as i32 - 1;
        let last = (at + 3.5).ceil() as i32 + 1;
        let edges = (first..=last)
            .map(|d| {
                let u = (f64::from(d) - at) as f32 / 3.5;
                field.center() + u * field.span() / 2. * 1.9 / (1. + 0.9 * u.abs())
            })
            .collect();
        Self {
            field,
            at,
            open: 230_f32.min(field.span() * 0.24),
            first,
            edges,
        }
    }

    fn drag_offset(field: Rangef, x: f32) -> f64 {
        let y = ((x - field.center()) / (field.span() / 2.)).clamp(-1., 1.);
        f64::from(y * 3.5 / (1.9 - 0.9 * y.abs()))
    }

    /// Widens the day around `lens`. The other days on its side of the middle give way
    /// evenly, so the pointer stays on the day it opened and the middle does not move.
    pub fn widen(&mut self, lens: f64, open: f32) {
        if open <= 0. {
            return;
        }
        let want = self.open;
        let middle = (self.at.floor() as i32 - self.first) as usize;
        let last = self.edges.len() - 1;
        let ends = (self.edges[0], self.edges[last]);
        for right in [true, false] {
            let cells: Vec<usize> = if right {
                (middle + 1..last).collect()
            } else {
                (0..middle).rev().collect()
            };
            let clip = |x: f32| x.clamp(self.field.min, self.field.max);
            let widths: Vec<f32> = cells
                .iter()
                .map(|&i| clip(self.edges[i + 1]) - clip(self.edges[i]))
                .collect();
            let extra: Vec<f32> = cells
                .iter()
                .zip(&widths)
                .map(|(&i, w)| {
                    let off = (f64::from(self.first + i as i32) + 0.5 - lens).abs() as f32;
                    if *w > 0. {
                        open * (1. - off).max(0.) * (want - w).max(0.)
                    } else {
                        0.
                    }
                })
                .collect();
            let room: f32 = widths.iter().sum();
            let more: f32 = extra.iter().sum();
            if more <= 0. || room <= more {
                continue;
            }
            let keep = (room - more) / room;
            let mut x = if right {
                self.edges[middle + 1]
            } else {
                self.edges[middle]
            };
            for ((&i, w), e) in cells.iter().zip(&widths).zip(&extra) {
                if *w <= 0. {
                    break;
                }
                let w = w * keep + e;
                if right {
                    x += w;
                    self.edges[i + 1] = x;
                } else {
                    x -= w;
                    self.edges[i] = x;
                }
            }
        }
        // Fractional widths must not move an endpoint past the first or last hit area.
        (self.edges[0], self.edges[last]) = ends;
    }
    /// Left edge of a day; days out of view stay just outside.
    pub fn x(&self, day: i32) -> f32 {
        let i = day - self.first;
        if i < 0 {
            self.edges[0] - 60.
        } else {
            self.edges
                .get(i as usize)
                .copied()
                .unwrap_or(self.edges[self.edges.len() - 1] + 60.)
        }
    }

    pub fn day(&self, x: f32) -> Option<i32> {
        if !self.field.contains(x) {
            return None;
        }
        let i = self.edges.iter().rposition(|e| *e <= x)?;
        Some(self.first + i.min(self.edges.len() - 2) as i32)
    }
    pub fn days(&self) -> impl Iterator<Item = (i32, Rangef)> {
        self.edges
            .windows(2)
            .enumerate()
            .filter(|(_, e)| e[1] > self.field.min && e[0] < self.field.max)
            .map(|(i, e)| (self.first + i as i32, Rangef::new(e[0], e[1])))
    }
}

/// The names down the side, with their colours, and the least height each row gets.
pub(super) struct Names {
    pub list: Vec<(String, Color32)>,
    pub least: f32,
}
impl Names {
    pub fn categories(v: &View<'_>) -> Self {
        let color = |i| v.theme.mono.unwrap_or_else(|| v.cat_color(i));
        Self {
            list: v
                .cats
                .iter()
                .enumerate()
                .map(|(i, c)| (c.name.clone(), color(i)))
                .collect(),
            least: super::week::MIN_ROW,
        }
    }
}
/// What a row takes: as it is, made small, and enlarged.
pub(super) struct Need {
    pub plain: f32,
    pub small: f32,
    pub large: f32,
}
/// A row on screen.
#[derive(Clone, Copy)]
pub(super) struct Row {
    pub y: Rangef,
    /// 0 as it is, 1 made small beside an enlarged one.
    pub small: f32,
    /// 0 as it is, 1 enlarged.
    pub large: f32,
}

/// Week focus and row expansion. The year page only uses the rows.
#[derive(Default)]
pub(super) struct Motion {
    /// What is in the middle, in cells, and where it is heading.
    at: f64,
    goal: f64,
    /// The app's date as last seen here; it follows moves made on this page.
    seen: Option<NaiveDate>,
    follow: bool,
    grab: Option<f64>,
    wheeled: Option<f64>,
    /// The day widened under the pointer, and how far it has opened.
    lens: f64,
    lens_open: f32,
    /// Cards on screen; the pointer on one of them widens nothing.
    pub cards: Vec<Rect>,
    /// Where a click left the pointer; it widens nothing until it moves.
    still: Option<Pos2>,
    pass: u64,
    /// The enlarged category, how far each one has grown, and all of them together.
    pub focus: Option<usize>,
    grown: Vec<f32>,
    opened: Vec<f32>,
    /// A day kept wide while what it holds is open.
    pub pin: Option<i32>,
    any: f32,
    /// Wheel movement over the names not yet worth a step.
    turn: f32,
    /// How far the rows are scrolled, and where to.
    y: f32,
    y_goal: f32,
}

impl Motion {
    /// A date set elsewhere (the arrows, another page) becomes the focus.
    pub fn arrive(&mut self, ui: &Ui, v: &View<'_>) {
        let pass = ui.ctx().cumulative_pass_nr();
        let back = self.pass == 0 || pass > self.pass + 2;
        self.pass = pass;
        if self.seen != Some(v.date) {
            self.seen = Some(v.date);
            self.goal = f64::from(v.date.num_days_from_ce()) + 0.5;
            self.follow = false;
            self.grab = None;
            self.wheeled = None;
        }
        if back {
            self.at = self.goal;
            self.lens_open = 0.;
        }
    }

    /// The moment in the middle of the page, in cells.
    pub fn middle(&self) -> f64 {
        self.at
    }

    /// Goes to the next category, or first to the rest of one taller than the page.
    fn turn(&mut self, rows: &[Row], body: Rect, down: bool, from: usize) {
        let Some(i) = self.focus else {
            self.focus = Some(from);
            return;
        };
        let settled = self.grown.get(i).is_some_and(|f| *f > 0.98);
        let rest = match rows.get(i).filter(|_| settled) {
            Some(r) if down => r.y.max - body.bottom(),
            Some(r) => body.top() - r.y.min,
            None => 0.,
        };
        if rest > 1. {
            self.y_goal += rest.min(90.) * if down { 1. } else { -1. };
        } else if down {
            self.focus = Some((i + 1).min(rows.len() - 1));
        } else {
            self.focus = Some(i.saturating_sub(1));
        }
    }

    /// Lays out the rows and draws their names. The wheel over the names, a click
    /// on one, or the up and down keys enlarge a category; Esc lets it go.
    pub fn rows(
        &mut self,
        ui: &mut Ui,
        v: &View<'_>,
        names: &Names,
        needs: &[Need],
        // What an opened stack adds to each row.
        opened: &[f32],
        body: Rect,
    ) -> Vec<Row> {
        self.focus = self.focus.filter(|c| *c < needs.len());
        let plain: Vec<f32> = needs.iter().map(|n| n.plain).collect();
        let plain = row_heights(&plain, opened, body.height(), names.least);
        self.grown.resize(needs.len(), 0.);
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        let k = if v.reduced {
            1.
        } else {
            1. - (-dt * 14.).exp()
        };
        let moving = std::cell::Cell::new(false);
        let ease = |value: &mut f32, goal: f32| {
            if (goal - *value).abs() > 0.004 {
                *value += (goal - *value) * k;
                moving.set(true);
            } else {
                *value = goal;
            }
        };
        ease(&mut self.any, if self.focus.is_some() { 1. } else { 0. });
        for (i, f) in self.grown.iter_mut().enumerate() {
            ease(f, if self.focus == Some(i) { 1. } else { 0. });
        }
        // The enlarged one takes all the room the others can spare. A long list is cut short
        // before it pushes them off the page; an opened stack never is.
        let small = |(n, more): (&Need, &f32)| (n.small + more).max(names.least);
        let others: f32 = needs.iter().zip(opened).map(small).sum();
        let mut least: Vec<f32> = needs
            .iter()
            .zip(opened)
            .zip(&self.grown)
            .map(|((n, more), f)| {
                let a = small((n, more));
                let b = (n.large + more)
                    .min((body.height() - others + a).max(n.plain + more))
                    .max(a);
                a + (b - a) * f
            })
            .collect();
        let spare = (body.height() - least.iter().sum::<f32>()).max(0.);
        let sum: f32 = self.grown.iter().sum();
        if sum > 0.001 {
            for (h, f) in least.iter_mut().zip(&self.grown) {
                *h += spare * f / sum;
            }
        }
        let heights: Vec<f32> = plain
            .iter()
            .zip(&least)
            .map(|(a, b)| a + (b - a) * self.any)
            .collect();
        let total: f32 = heights.iter().sum();
        // An opened stack that does not fit is brought into view, like a category just enlarged.
        let grew =
            (0..opened.len()).find(|&i| opened[i] > self.opened.get(i).map_or(0., |h| *h) + 1.);
        self.opened = opened.to_vec();
        if let Some(i) = grew.or(self.focus.filter(|_| moving.get())) {
            let top: f32 = heights[..i].iter().sum();
            self.y_goal = self.y_goal.max(top + heights[i] - body.height()).min(top);
        }
        self.y_goal = self.y_goal.clamp(0., (total - body.height()).max(0.));
        ease(&mut self.y, self.y_goal);
        self.y = self.y.clamp(0., (total - body.height()).max(0.));
        if moving.get() {
            ui.ctx().request_repaint();
        }
        let mut y = body.top() - self.y;
        let rows: Vec<Row> = heights
            .iter()
            .zip(&self.grown)
            .map(|(h, f)| {
                let top = y;
                y += h;
                Row {
                    y: Rangef::new(top, y),
                    small: (self.any - f).clamp(0., 1.),
                    large: f * self.any,
                }
            })
            .collect();

        let side = Rect::from_min_max(body.min, pos2(body.left() + GUTTER, body.bottom()));
        let bar = ui
            .interact(side, ui.id().with("names"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let pointer = ui
            .input(|i| i.pointer.latest_pos())
            .filter(|p| side.contains(*p));
        let at = pointer.and_then(|p| rows.iter().position(|r| r.y.contains(p.y)));
        if bar.clicked() && at.is_some() {
            self.focus = if self.focus == at { None } else { at };
        }
        if ui.is_enabled() && !rows.is_empty() {
            let mut by = if bar.dragged() {
                bar.drag_delta().y / TURN
            } else {
                0.
            };
            if pointer.is_some() {
                for e in ui.input(|i| i.events.clone()) {
                    if let egui::Event::MouseWheel { unit, delta, .. } = e {
                        let n = if unit == egui::MouseWheelUnit::Point {
                            delta.y / TURN
                        } else {
                            delta.y
                        };
                        by += n.clamp(-1., 1.);
                    }
                }
            } else if !bar.dragged() {
                self.turn = 0.;
            }
            if by * self.turn < 0. {
                self.turn = 0.;
            }
            self.turn += by;
            while self.turn.abs() >= 0.999 {
                self.turn(&rows, body, self.turn < 0., at.unwrap_or(0));
                self.turn -= self.turn.signum();
            }
            if ui.memory(|m| m.focused().is_none()) {
                let pressed = |key| ui.input(|i| i.key_pressed(key));
                if pressed(egui::Key::ArrowDown) {
                    self.turn(&rows, body, true, 0);
                }
                if pressed(egui::Key::ArrowUp) {
                    self.turn(&rows, body, false, rows.len() - 1);
                }
            }
        }

        let mut inner = ui.new_child(egui::UiBuilder::new().id_salt("names").max_rect(body));
        inner.set_clip_rect(ui.clip_rect().intersect(body));
        for (i, r) in rows.iter().enumerate() {
            let (name, color) = &names.list[i];
            inner.painter().rect_filled(
                Rect::from_min_size(pos2(body.left() + 2., r.y.min + 9.), vec2(3., 18.)),
                2,
                *color,
            );
            line(
                &inner,
                pos2(body.left() + 11., r.y.min + 9.),
                GUTTER - 16.,
                name,
                if self.focus == Some(i) {
                    bold(13.)
                } else {
                    FontId::proportional(13.)
                },
                if at == Some(i) || self.focus.is_none_or(|f| f == i) {
                    v.theme.ink
                } else {
                    v.theme.muted
                },
            );
            inner
                .painter()
                .hline(body.x_range(), r.y.max, Stroke::new(1_f32, v.theme.hair));
        }
        rows
    }

    /// Moves time across the page and widens the cell under the pointer.
    pub fn cells(
        &mut self,
        ui: &mut Ui,
        v: &View<'_>,
        days_rect: Rect,
        rows: &[Row],
    ) -> (Axis, Option<Action>) {
        let field = days_rect.x_range();
        let mut action = None;
        // Moving the days: a drag holds the day it started on, the wheel pushes them along,
        // and either way they settle with a whole day in the middle.
        let hold = ui.interact(days_rect, ui.id().with("cells"), Sense::click_and_drag());
        let time = ui.input(|i| i.time);
        let pointer = ui
            .input(|i| i.pointer.latest_pos())
            .filter(|p| ui.is_enabled() && days_rect.contains(*p));
        let offset = |x| Axis::drag_offset(field, x);
        if hold.drag_started() || (hold.dragged() && self.grab.is_none()) {
            let from = ui.input(|i| i.pointer.press_origin());
            self.grab = from.map(|p| self.at + offset(p.x));
        }
        if let (Some(day), Some(p)) = (
            self.grab,
            hold.interact_pointer_pos().filter(|_| hold.dragged()),
        ) {
            self.at = day - offset(p.x);
            self.goal = self.at;
            self.follow = true;
        } else if self.grab.take().is_some() {
            self.goal = self.at.floor() + 0.5;
        }
        let scroll = ui.input(|i| i.smooth_scroll_delta);
        let push = match pointer {
            Some(_) if scroll.x.abs() > scroll.y.abs() => scroll.x,
            Some(_) => scroll.y,
            None => 0.,
        };
        if push != 0. {
            self.at -= f64::from(push) / WHEEL;
            self.goal = self.at;
            self.follow = true;
            self.wheeled = Some(time);
        } else if let Some(at) = self.wheeled {
            if time - at > 0.14 {
                self.wheeled = None;
                self.goal = self.at.floor() + 0.5;
            } else {
                ui.ctx().request_repaint();
            }
        }
        if ui.is_enabled() && ui.memory(|m| m.focused().is_none()) {
            let pressed = |key| ui.input(|i| i.key_pressed(key));
            let step = i32::from(pressed(egui::Key::ArrowRight))
                - i32::from(pressed(egui::Key::ArrowLeft));
            if step != 0 {
                self.goal = self.goal.floor() + 0.5 + f64::from(step);
                self.follow = true;
            }
        }
        let limit = |year| {
            f64::from(
                NaiveDate::from_ymd_opt(year, 1, 1)
                    .unwrap()
                    .num_days_from_ce(),
            )
        };
        self.at = self.at.clamp(limit(2), limit(9998));
        self.goal = self.goal.clamp(limit(2), limit(9998));
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        let ease = |rate: f32| {
            if v.reduced {
                1.
            } else {
                1. - (-dt * rate).exp()
            }
        };
        if (self.goal - self.at).abs() > 0.003 {
            self.at += (self.goal - self.at) * f64::from(ease(11.));
            ui.ctx().request_repaint();
        } else {
            self.at = self.goal;
        }
        let middle = self.at.floor() as i32;
        if self.follow && (self.goal - self.at).abs() < 0.5 && v.date.num_days_from_ce() != middle {
            let date = date_of(middle);
            self.seen = Some(date);
            action = Some(Action::Go(v.page, date));
        }

        // The day under the pointer opens while nothing is moving.
        let mut axis = Axis::week(field, self.at);
        let over = pointer
            .filter(|p| p.y > days_rect.top() + HEAD || self.lens_open > 0.)
            .filter(|p| self.still != Some(*p))
            .filter(|p| !self.cards.iter().any(|r| r.contains(*p)))
            .filter(|_| {
                self.grab.is_none() && self.wheeled.is_none() && (self.goal - self.at).abs() < 0.5
            })
            .and_then(|p| axis.day(p.x))
            .map(|day| f64::from(day) + 0.5);
        let settled =
            self.grab.is_none() && self.wheeled.is_none() && (self.goal - self.at).abs() < 0.5;
        let over = self
            .pin
            .filter(|_| settled)
            .map(|day| f64::from(day) + 0.5)
            .or(over);
        if let Some(day) = over {
            if self.lens_open < 0.02 {
                self.lens = day;
            }
            self.lens += (day - self.lens) * f64::from(ease(24.));
        }
        let open = if over.is_some() { 1. } else { 0. };
        if (self.lens_open - open).abs() > 0.004
            || over.is_some_and(|d| (d - self.lens).abs() > 0.004)
        {
            self.lens_open += (open - self.lens_open) * ease(16.);
            ui.ctx().request_repaint();
        } else {
            self.lens_open = open;
        }
        axis.widen(self.lens, self.lens_open);
        // A click brings the cell to the middle and enlarges the category it is in; a second
        // one on the same spot lets the category go.
        if hold.clicked()
            && let Some(p) = hold.interact_pointer_pos()
            && let Some(cell) = axis.day(p.x)
        {
            let row = rows.iter().position(|r| r.y.contains(p.y));
            if row.is_some() {
                let again = cell == middle && self.focus == row;
                self.focus = row.filter(|_| !again);
            }
            self.goal = f64::from(cell) + 0.5;
            self.follow = true;
            // The pointer now lies over another cell, which should not open too.
            self.still = Some(p);
            ui.ctx().request_repaint();
        }
        (axis, action)
    }
}

/// Where words start in a day column: in line with the text on its cards, closer to the edge
/// where the column is narrow.
pub(super) fn text_inset(width: f32) -> f32 {
    egui::remap_clamp(width, 60.0..=90.0, 6.0..=15.0).round()
}

/// The band of today and the weekends, and the dates above the rows.
pub(super) fn head(ui: &Ui, v: &View<'_>, axis: &Axis, days_rect: Rect) -> Option<Action> {
    let t = v.theme;

    let field = axis.field;
    let middle = axis.at.floor() as i32;

    let open_hint = "打开这一天";
    let mut action = None;
    // Weekends and today, then the dates.
    let today_n = v.now.date().num_days_from_ce();
    let below = Rangef::new(days_rect.top() + HEAD, days_rect.bottom());
    let back = ui
        .painter()
        .with_clip_rect(days_rect.intersect(ui.clip_rect()));
    for (day, x) in axis.days() {
        let weekend = date_of(day).weekday().num_days_from_monday() > 4;
        let color = match (day == today_n, t.dark) {
            (true, true) => Color32::WHITE.gamma_multiply(0.07),
            (true, false) => t.today.gamma_multiply(0.14),
            _ if weekend => t.ink.gamma_multiply(if t.dark { 0.035 } else { 0.028 }),
            _ => continue,
        };
        back.rect_filled(Rect::from_x_y_ranges(x, below), 0, color);
    }
    let centre = date_of(middle);
    let week_name = |d: NaiveDate| {
        ["一", "二", "三", "四", "五", "六", "日"][d.weekday().num_days_from_monday() as usize]
    };

    let label = if field.span() > 700. {
        format!(
            "{}月{}日 周{}",
            centre.month(),
            centre.day(),
            week_name(centre)
        )
    } else {
        format!(
            "{}.{} 周{}",
            centre.month(),
            centre.day(),
            week_name(centre)
        )
    };
    let size = ui
        .painter()
        .layout_no_wrap(label.clone(), bold(14.), t.ink)
        .size()
        .x
        + 22.;
    let centre_x = field.center();
    let mark = Rect::from_center_size(pos2(centre_x, days_rect.top() + HEAD / 2.), vec2(size, 28.));
    let mut taken = vec![mark.expand2(vec2(5., 0.))];
    let mut order: Vec<(i32, Rangef)> = axis.days().collect();
    let starts = |n: i32| date_of(n).day() == 1;
    let rank = |d: i32| {
        let edge = starts(d);
        u8::from(!edge) + u8::from(d != today_n && !edge)
    };
    order.sort_by(|a, b| {
        rank(a.0)
            .cmp(&rank(b.0))
            .then(b.1.span().total_cmp(&a.1.span()))
    });
    for (day, x) in order {
        // The label in the middle already says it.
        if day == middle {
            continue;
        }
        let date = date_of(day);
        let w = x.span();
        let r = Rect::from_x_y_ranges(x, Rangef::new(days_rect.top(), days_rect.top() + HEAD))
            .intersect(days_rect);
        let start = starts(day);
        if start {
            back.vline(x.min, below, Stroke::new(1_f32, t.hair));
        }
        let tick = start || date.weekday().num_days_from_monday() == 0 || w >= 17.;
        if !tick && day != today_n {
            continue;
        }
        let size = if w > 50. {
            16.
        } else if w > 28. {
            14.
        } else {
            12.
        };
        let (text, font) = if start {
            (format!("{}月", date.month()), bold(13.))
        } else {
            (date.day().to_string(), FontId::proportional(size))
        };
        let is_today = day == today_n;
        let color = if is_today {
            Color32::from_rgb(21, 41, 74)
        } else if w > 40. || start {
            t.ink
        } else {
            t.muted
        };
        let galley = ui.painter().layout_no_wrap(text, font, color);
        let pad = if w > 28. {
            text_inset(w)
        } else {
            ((w - galley.size().x) / 2.).max(0.)
        };
        let left = x.min + pad;
        let at = pos2(
            left,
            mark.center().y - galley.size().y / 2. - if start { 1.5 } else { 0. },
        );
        let word = Rect::from_min_size(at, galley.size());
        if taken.iter().any(|r| r.intersects(word))
            || word.left() < field.min
            || word.right() > field.max
        {
            continue;
        }
        taken.push(word.expand2(vec2(5., 0.)));
        let response = ui
            .interact(r.union(word), ui.id().with(("head", day)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(open_hint);
        if is_today {
            back.rect_filled(word.expand2(vec2(5., 3.)), 6, t.today);
        } else if response.hovered() {
            back.rect_filled(word.expand2(vec2(5., 3.)), 6, t.hair);
        }
        let edge = word.right();
        back.galley(at, galley, color);
        if w > 62. && !start {
            back.text(
                pos2(edge + 7., mark.center().y),
                Align2::LEFT_CENTER,
                format!("周{}", week_name(date)),
                FontId::proportional(12.),
                t.muted,
            );
        }
        if response.clicked() {
            action = Some(Action::Go(Page::Day, date_of(day)));
        }
    }
    let response = ui
        .interact(mark, ui.id().with("head-middle"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(open_hint);
    let is_today = middle == today_n;
    ui.painter().rect(
        mark,
        8,
        if is_today {
            t.today
        } else if response.hovered() {
            t.hair
        } else {
            t.panel
        },
        Stroke::new(
            1_f32,
            if is_today {
                Color32::TRANSPARENT
            } else {
                t.hair
            },
        ),
        StrokeKind::Inside,
    );
    ui.painter().text(
        mark.center(),
        Align2::CENTER_CENTER,
        label,
        bold(14.),
        if is_today {
            Color32::from_rgb(21, 41, 74)
        } else {
            t.ink
        },
    );
    if response.clicked() {
        action = Some(Action::Go(Page::Day, centre));
    }
    ui.painter().hline(
        Rangef::new(field.min - GUTTER, field.max),
        days_rect.top() + HEAD,
        Stroke::new(1_f32, t.hair),
    );

    action
}
