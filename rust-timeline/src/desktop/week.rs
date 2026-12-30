//! Week page: which day to do it, and whether it still fits.
//! One row per category holds its ranges, what recurs every week, and the time each day
//! already takes; below them waits what is pending for this week. Days widen towards the
//! middle and move on into the weeks around it (see `axis`). A pending item is
//! dragged onto a day and has to meet its category's rule there (see `place`).
//! Items land here by planning grain: ranges of 2-14 days and items picked by week. Their
//! day children stack under them and open in place, like the timeline.
use super::axis::{HEAD, Motion, Names, Need, date_of};
use super::*;
use egui::Rangef;

/// The hours opened below the level of days.
#[derive(Clone, PartialEq)]
pub(super) enum Inner {
    /// What a cell holds on its own in one category.
    Day(usize, i32),
    /// The steps of a day inside an opened range.
    Task(String),
}

/// A line of an opened list.
pub(super) struct Step {
    pub event: EventItem,
    pub label: String,
    pub depth: usize,
    pub holds: usize,
    pub open: bool,
}

#[derive(Default)]
pub(super) struct State {
    pub open: Option<String>,
    inner: Option<Inner>,
    /// What is opened inside the hours, outermost first.
    steps: Vec<String>,
    pub motion: Motion,
    pub opening: Option<Opening>,
    /// Lanes each category has in view; they come and go as the days move.
    lanes: Vec<f32>,
}

/// The week on the click frame, without the toolbar or any interactive widgets.
pub(super) struct Opening {
    start: f64,
    date: NaiveDate,
    area: Rect,
    center: f32,
    shapes: Vec<egui::epaint::ClippedShape>,
}

impl Opening {
    /// Uncover the live day on either side of the chosen column. Both pages stay
    /// at their original size, and the soft edge keeps cut glyphs out of sight.
    pub fn paint(&self, ui: &Ui, area: Rect, target: NaiveDate, paper: Color32) -> bool {
        let elapsed = (ui.input(|i| i.time) - self.start) / 0.30;
        if elapsed >= 1. || area != self.area || target != self.date {
            return false;
        }
        // Use the same radius on both sides, even for a column at the far edge.
        let reach = (self.center - area.left()).max(area.right() - self.center);
        let feather = (area.width() * 0.12).min(150.);
        let progress = egui::emath::easing::quadratic_out(elapsed as f32);
        let radius = egui::lerp(-feather..=reach + feather, progress);
        for end in [area.left(), area.right()] {
            let dir = (end - self.center).signum();
            let edge = self.center + dir * radius;
            let half = Rect::from_two_pos(pos2(self.center, area.top()), pos2(end, area.bottom()));
            let painter = ui.painter().with_clip_rect(half);
            if (end - edge) * dir > 0. {
                let old = Rect::from_two_pos(pos2(edge, area.top()), pos2(end, area.bottom()));
                let clip = old.intersect(half);
                // Only the revealed part of the day should receive clicks.
                ui.interact(
                    clip,
                    ui.id().with(("leaving-week", dir > 0.)),
                    Sense::click_and_drag(),
                );
                painter.with_clip_rect(clip).rect_filled(area, 0, paper);
                for s in &self.shapes {
                    let part = s.clip_rect.intersect(clip);
                    if part.is_positive() && s.shape.visual_bounding_rect().intersects(part) {
                        painter.with_clip_rect(part).add(s.shape.clone());
                    }
                }
            }
            let mut fade = egui::Mesh::default();
            for (x, alpha) in [
                (-1., 0.),
                (-0.7, 0.16),
                (-0.3, 0.84),
                (0., 1.),
                (0.3, 0.84),
                (0.7, 0.16),
                (1., 0.),
            ] {
                let x = edge + x * feather;
                let color = paper.gamma_multiply(alpha);
                fade.colored_vertex(pos2(x, area.top()), color);
                fade.colored_vertex(pos2(x, area.bottom()), color);
            }
            for k in (0..fade.vertices.len() as u32 - 2).step_by(2) {
                fade.add_triangle(k, k + 2, k + 3);
                fade.add_triangle(k, k + 3, k + 1);
            }
            painter.add(fade);
        }
        ui.ctx().request_repaint();
        true
    }
}

pub(super) const GUTTER: f32 = 84.;
const LANE: f32 = 64.;
const CARD: f32 = 54.;
/// A card beside an enlarged category: its title alone.
const SMALL: f32 = 26.;
/// The stack of what a day holds, and each thing in it once opened.
/// Room for a cell's stack: its name and a line below, or beside an enlarged category the
/// name alone.
pub(super) fn stack_height(small: f32) -> f32 {
    58. - 22. * small
}
pub(super) const HOUR: f32 = 27.;
/// The least an opened list is wide.
const LIST: f32 = 216.;
pub(super) const CHILD_LANE: f32 = 46.;
pub(super) const CHILD: f32 = 38.;
const LOOP: f32 = 26.;
pub(super) const CHIP: f32 = 30.;
/// Room at the foot of each row for what the days already hold.
const LOAD: f32 = 28.;
/// Hours in one category that fill a day's bar.
const FULL: f32 = 8.;
/// The least a category row gets, however little it holds.
pub(super) const MIN_ROW: f32 = 96.;

/// A pending item in the tray.
pub(super) struct Waiting {
    pub key: Source,
    pub title: String,
    pub cat: usize,
    /// Set when it was left over from an earlier week or month.
    pub late: &'static str,
}

/// Gives each row what its content takes, never less than `least`, and spreads the
/// space left over evenly, so no row is emptier than another.
/// Opening a stack takes its room from the rows below, so the clicked card stays put.
pub(super) fn row_heights(need: &[f32], opened: &[f32], room: f32, least: f32) -> Vec<f32> {
    let least: Vec<f32> = need.iter().map(|h| h.max(least)).collect();
    let mut fixed = vec![false; need.len()];
    let mut heights = least.clone();
    while fixed.contains(&false) {
        let (mut left, mut open) = (room, 0.);
        for i in 0..need.len() {
            if fixed[i] {
                left -= least[i];
            } else {
                left -= need[i];
                open += 1.;
            }
        }
        let mut settled = true;
        for i in 0..need.len() {
            if !fixed[i] {
                heights[i] = need[i] + left / open;
                if heights[i] < least[i] {
                    heights[i] = least[i];
                    fixed[i] = true;
                    settled = false;
                }
            }
        }
        if settled {
            break;
        }
    }
    let extra = |i: usize| opened.get(i).copied().unwrap_or(0.);
    for open in (0..need.len()).filter(|i| extra(*i) > 0.) {
        let mut short = (need[open] + extra(open) - heights[open]).max(0.);
        heights[open] += short;
        for i in (open + 1..need.len()).rev() {
            let give = (heights[i] - least[i].max(need[i] + extra(i))).clamp(0., short);
            heights[i] -= give;
            short -= give;
        }
    }
    heights
}

/// Consecutive days of one weekly schedule: first and last day, and its event.
type Run<'a> = (i32, i32, &'a EventItem);

/// The weekly schedules of one category, packed into lanes.
fn loops<'a>(v: &View<'a>, cat: usize) -> Vec<Vec<Run<'a>>> {
    let mut series: Vec<(&str, Vec<Run>)> = Vec::new();
    for event in v.events {
        let Source::Schedule(id, date) = &event.source else {
            continue;
        };
        let c = date.num_days_from_ce();
        if event.cat_idx != cat || event.repeat != Some(ScheduleSpan::Week) || event.is_prep {
            continue;
        }
        let i = series.iter().position(|(s, _)| s == id).unwrap_or_else(|| {
            series.push((id, Vec::new()));
            series.len() - 1
        });
        let runs = &mut series[i].1;
        let past = |e: &EventItem| matches!(tone(e, v.now), Tone::Past);
        match runs.last_mut() {
            Some((_, b, e)) if *b + 1 == c && past(e) == past(event) => *b = c,
            _ => runs.push((c, c, event)),
        }
    }
    let mut lanes: Vec<Vec<Run>> = Vec::new();
    for (_, runs) in series {
        let free = lanes.iter_mut().find(|lane| {
            runs.iter()
                .all(|(a, b, _)| lane.iter().all(|(x, y, _)| b < x || a > y))
        });
        match free {
            Some(lane) => lane.extend(runs),
            None => lanes.push(runs),
        }
    }
    lanes
}

/// What a category already holds on one day, and the minutes it takes together
/// (an item and the hours planned inside it overlap, and count once).
fn load<'a>(v: &View<'a>, cat: usize, date: NaiveDate) -> (Vec<&'a EventItem>, i64) {
    let mut names = Vec::new();
    let mut spans = Vec::new();
    for e in v.events {
        if e.cat_idx != cat
            || e.start.date() != date
            || e.is_prep
            || e.sleep
            || e.repeat == Some(ScheduleSpan::Day)
        {
            continue;
        }
        if e.all_day {
            let holds_hours = task_id(e)
                .and_then(|id| v.snap.task(id))
                .is_some_and(|t| !t.children.is_empty());
            if days(e) > 1 || holds_hours {
                continue;
            }
        } else {
            spans.push((e.start, e.end));
        }
        names.push(e);
    }
    spans.sort();
    let mut minutes = 0;
    let mut until = midnight(date);
    for (a, b) in spans {
        minutes += (b - a.max(until)).num_minutes().max(0);
        until = until.max(b);
    }
    (names, minutes)
}

pub(super) fn midnight(date: NaiveDate) -> NaiveDateTime {
    date.and_time(chrono::NaiveTime::MIN)
}

pub(super) fn task_id(event: &EventItem) -> Option<&str> {
    match &event.source {
        Source::Task(id) => Some(id),
        Source::Schedule(..) | Source::Bill(..) => None,
    }
}

/// Whole days an all-day item covers.
pub(super) fn days(event: &EventItem) -> i64 {
    ((event.end - event.start).num_minutes() as f32 / 1440.).round() as i64
}

/// First and last day the item covers.
fn columns(event: &EventItem) -> (i32, i32) {
    let a = event.start.date().num_days_from_ce();
    let b = (event.end - Duration::seconds(1)).date().num_days_from_ce();
    (a, b.max(a))
}

/// Pack items into lanes so none overlap within a lane.
fn pack<'a>(items: &[&'a EventItem]) -> Vec<Vec<&'a EventItem>> {
    let mut lanes: Vec<(i32, Vec<&EventItem>)> = Vec::new();
    for &item in items {
        let (a, b) = columns(item);
        match lanes.iter_mut().find(|(end, _)| *end < a) {
            Some((end, lane)) => {
                *end = b;
                lane.push(item);
            }
            None => lanes.push((b, vec![item])),
        }
    }
    lanes.into_iter().map(|(_, lane)| lane).collect()
}

pub(super) fn line(ui: &Ui, pos: Pos2, width: f32, s: &str, font: FontId, color: Color32) -> Rect {
    line_on(ui, ui.painter(), pos, width, s, font, color)
}
pub(super) fn line_on(
    ui: &Ui,
    painter: &egui::Painter,
    pos: Pos2,
    width: f32,
    s: &str,
    font: FontId,
    color: Color32,
) -> Rect {
    if width <= 4. {
        return Rect::NOTHING;
    }
    let mut job = egui::text::LayoutJob::simple(s.to_owned(), font, color, width);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    let rect = Rect::from_min_size(pos, galley.size());
    painter.galley(pos, galley, color);
    rect
}

pub(super) fn bold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("bold".into()))
}

/// A small "N ↓" style pill; returns whether it was clicked.
pub(super) fn pill(ui: &Ui, r: Rect, id: egui::Id, label: &str, fg: Color32, bg: Color32) -> bool {
    let response = ui
        .interact(r, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect_filled(
        r,
        6,
        bg.gamma_multiply(if response.hovered() { 1.8 } else { 1. }),
    );
    let down = settle(ui, &FontId::proportional(12.0));
    text(
        ui,
        r.center() + vec2(0., down),
        Align2::CENTER_CENTER,
        label,
        12.,
        fg,
    );
    response.clicked()
}

pub(super) enum Tone {
    Past,
    Now,
    Future,
}

pub(super) fn tone(event: &EventItem, now: NaiveDateTime) -> Tone {
    if event.done || event.end <= now {
        Tone::Past
    } else if event.start <= now {
        Tone::Now
    } else {
        Tone::Future
    }
}

/// How far an event has come to its finished look, all the way where its time is over anyway.
pub(super) fn gone(ui: &Ui, v: &View<'_>, event: &EventItem) -> f32 {
    let come = style::completing(ui, &event.source, event.done, v.reduced);
    if event.end <= v.now {
        1.
    } else {
        style::finishing(come).2
    }
}

/// Paints an event with `paint`, turning from one look to the other when it is completed.
pub(super) fn turning<R>(
    ui: &Ui,
    v: &View<'_>,
    event: &EventItem,
    mut paint: impl FnMut(&EventItem) -> R,
) -> R {
    let come = style::completing(ui, &event.source, event.done, v.reduced);
    style::turning(ui, come, event.done, |done| {
        if done == event.done {
            paint(event)
        } else {
            paint(&EventItem {
                done,
                ..event.clone()
            })
        }
    })
}

/// Text that reads on a solid card.
pub(super) fn on_color(color: Color32) -> Color32 {
    let l = 0.2126 * f32::from(color.r())
        + 0.7152 * f32::from(color.g())
        + 0.0722 * f32::from(color.b());
    if l > 112. {
        Color32::from_rgb(16, 33, 61)
    } else {
        Color32::from_rgb(251, 245, 230)
    }
}

/// Paints a card the way the timeline does: in-progress cards are solid with the
/// moving dot band, upcoming ones a light tint with a colour bar, past ones in the shade.
/// Returns the text colour and the rectangles left for text.
fn card(
    ui: &Ui,
    v: &View<'_>,
    r: Rect,
    event: &EventItem,
    title: &str,
    meta: &str,
    size: f32,
) -> (Color32, Rect) {
    paint_beside(ui, v, r, event, title, meta, size, 0.)
}

/// The same with room kept at its right end, for a button. Completing the event turns it from
/// one look to the other.
#[allow(clippy::too_many_arguments)]
pub(super) fn card_beside(
    ui: &Ui,
    v: &View<'_>,
    r: Rect,
    event: &EventItem,
    title: &str,
    meta: &str,
    size: f32,
    spare: f32,
) -> (Color32, Rect) {
    turning(ui, v, event, |event| {
        paint_beside(ui, v, r, event, title, meta, size, spare)
    })
}

#[allow(clippy::too_many_arguments)]
fn paint_beside(
    ui: &Ui,
    v: &View<'_>,
    r: Rect,
    event: &EventItem,
    title: &str,
    meta: &str,
    size: f32,
    spare: f32,
) -> (Color32, Rect) {
    let t = v.theme;
    let color = v.card_color(event);
    let painter = ui.painter();
    let tone = tone(event, v.now);
    let on = on_color(color);
    let (fill, fg) = match tone {
        Tone::Past => (style::shade(t, color), style::shade_ink(t)),
        Tone::Now => (color, on),
        Tone::Future => (
            t.panel
                .lerp_to_gamma(color, if t.dark { 0.20 } else { 0.13 }),
            t.ink,
        ),
    };
    painter.rect_filled(r, 8, fill);
    let left = r.left() + 11.;
    let width = r.right() - left - 8. - spare;
    let title_font = bold(size);
    let measure = |s: &str, font: FontId| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), font, Color32::WHITE)
            .size()
            .x
            .min(width)
    };
    let title_rect = Rect::from_min_size(
        pos2(
            left,
            r.top()
                + if r.height() < 34. {
                    (r.height() - size - 5.) / 2.
                } else {
                    7.
                },
        ),
        vec2(measure(title, title_font.clone()), size + 5.),
    );
    let meta_rect = Rect::from_min_size(
        pos2(left, title_rect.bottom() + 1.),
        vec2(measure(meta, FontId::proportional(12.0)), 16.),
    );
    match tone {
        Tone::Now => {
            let labels = [
                title_rect,
                if r.height() >= 44. {
                    meta_rect
                } else {
                    title_rect
                },
            ];
            super::waves::paint_field(
                ui,
                r.shrink(3.),
                r,
                on,
                super::waves::FieldPattern {
                    pattern: 0,
                    active: true,
                    reduced: v.reduced,
                    seed: super::waves::seed_of(task_id(event).unwrap_or(&event.title)),
                    center: Vec2::splat(0.5),
                    labels: &labels,
                },
            );
            painter.rect_filled(r, 8, fill.gamma_multiply(0.63));
            let clipped = painter.with_clip_rect(r.shrink(2.5).intersect(ui.clip_rect()));
            for l in labels {
                style::veil(&clipped, l, fill);
            }
        }
        Tone::Future => {
            painter.rect_filled(
                Rect::from_min_size(r.left_top() + vec2(1., 5.), vec2(3., r.height() - 10.)),
                2,
                color,
            );
        }
        Tone::Past => {}
    }
    line(ui, title_rect.min, width, title, title_font, fg);
    if r.height() >= 44. {
        let small = if matches!(tone, Tone::Past) {
            fg
        } else {
            fg.gamma_multiply(0.76)
        };
        line(
            ui,
            meta_rect.min,
            width,
            meta,
            FontId::proportional(12.0),
            small,
        );
    }
    (fg, r)
}

/// Keeps the pattern of a card in progress off whatever is drawn at `spot`.
pub(super) fn clear(ui: &Ui, v: &View<'_>, event: &EventItem, card: Rect, spot: Rect) {
    if matches!(tone(event, v.now), Tone::Now) {
        let inner = ui
            .painter()
            .with_clip_rect(card.shrink(2.5).intersect(ui.clip_rect()));
        style::veil(&inner, spot, v.card_color(event));
    }
}

fn span_label(event: &EventItem) -> String {
    let last = (event.end - Duration::seconds(1)).date();
    let n = days(event);
    if n <= 1 {
        event.start.format("%m.%d").to_string()
    } else {
        format!(
            "{}–{} · {n} 天",
            event.start.format("%m.%d"),
            last.format("%m.%d")
        )
    }
}

pub(super) fn show(ui: &mut Ui, v: &View<'_>, state: &mut State) -> Option<Action> {
    let first_shape = ui
        .ctx()
        .graphics_mut(|g| g.entry(ui.layer_id()).next_idx().0);
    let t = v.theme;
    let first = planner::start_of_week(v.date);
    let start = midnight(first);
    let end = start + Duration::days(7);
    let mut action = None;
    if ui.is_enabled()
        && ui.input(|i| i.key_pressed(egui::Key::Escape))
        && ui.memory(|m| m.focused().is_none())
    {
        // One thing at a time: the hours, the opened stack, then the enlarged category.
        if state.steps.pop().is_none()
            && state.inner.take().is_none()
            && state.open.take().is_none()
        {
            state.motion.focus = None;
        }
    }
    state.motion.arrive(ui, v);

    let placed = super::place::all(v.snap, v.cats);
    let mut here = std::collections::HashSet::new();
    let mut waiting = Vec::new();
    for item in placed.iter().filter(|p| p.home.page == Page::Week) {
        if !item.home.pending || item.task.completed {
            here.insert(item.task.id.as_str());
        } else if item.home.overlaps(first, end.date()) {
            waiting.push(Waiting {
                key: Source::Task(item.task.id.clone()),
                title: item.task.title.clone(),
                cat: item.cat,
                late: "",
            });
        }
    }
    waiting.extend(
        super::place::pending_schedules(v.snap, v.cats).filter_map(|(s, cat)| {
            let date = s.start.date();
            // What was left over from earlier weeks waits in the current one.
            let late = date < first && planner::start_of_week(v.now.date()) == first;
            let here = late || planner::start_of_week(date) == first;
            (here && super::place::pending_page(s) == Page::Week).then(|| Waiting {
                key: Source::Schedule(s.id.clone(), date),
                title: s.title.clone(),
                cat,
                late: if late { "上周留下" } else { "" },
            })
        }),
    );
    waiting.sort_by_key(|w| w.cat);

    let items: Vec<&EventItem> = v
        .events
        .iter()
        .filter(|e| e.all_day)
        .filter(|e| task_id(e).is_some_and(|id| here.contains(id)))
        .collect();
    // A range nested inside another range on this page stacks under it instead.
    let nested: std::collections::HashSet<&str> = items
        .iter()
        .filter_map(|e| task_id(e).and_then(|id| v.snap.task(id)))
        .flat_map(|task| task.children.iter().map(|c| c.id.as_str()))
        .collect();
    let items: Vec<&EventItem> = items
        .into_iter()
        .filter(|e| task_id(e).is_none_or(|id| !nested.contains(id)))
        .collect();
    let children_of = |event: &EventItem| -> Vec<&EventItem> {
        let Some(task) = task_id(event).and_then(|id| v.snap.task(id)) else {
            return Vec::new();
        };
        task.children
            .iter()
            .filter_map(|child| {
                v.events
                    .iter()
                    .find(|e| task_id(e) == Some(child.id.as_str()))
            })
            .collect()
    };
    // The steps of a day in the order they come.
    let steps_of = |event: &EventItem| {
        let mut list = children_of(event);
        list.sort_by_key(|e| (!e.all_day, e.start));
        list
    };
    // Everything inside a range is reached through it, level by level. The day stacks hold
    // the rest, apart from what recurs every week and has its own cards.
    let mut inside = std::collections::HashSet::new();
    for task in here.iter().filter_map(|id| v.snap.task(id)) {
        under(task, &mut inside);
    }
    let stack_of = |cat: usize, day: i32| -> Vec<&EventItem> {
        let date = date_of(day);
        let mut list: Vec<&EventItem> = v
            .events
            .iter()
            .filter(|e| e.cat_idx == cat && e.start.date() == date)
            .filter(|e| !e.is_prep && !e.sleep && (!e.all_day || days(e) <= 1))
            .filter(|e| !matches!(e.repeat, Some(ScheduleSpan::Day | ScheduleSpan::Week)))
            .filter(|e| task_id(e).is_none_or(|id| !inside.contains(id)))
            .collect();
        // What lies inside another one here opens from that one.
        let mut lower = std::collections::HashSet::new();
        for task in list
            .iter()
            .filter_map(|e| task_id(e).and_then(|id| v.snap.task(id)))
        {
            under(task, &mut lower);
        }
        list.retain(|e| task_id(e).is_none_or(|id| !lower.contains(id)));
        list.sort_by_key(|e| (!e.all_day, e.start));
        list
    };
    // An opened list, with whatever is opened inside it.
    fn unfold<'a>(
        list: Vec<&'a EventItem>,
        depth: usize,
        steps_of: &dyn Fn(&EventItem) -> Vec<&'a EventItem>,
        opened: &[String],
        out: &mut Vec<Step>,
    ) {
        for event in list {
            let steps = steps_of(event);
            let open = task_id(event).is_some_and(|id| opened.iter().any(|o| o == id));
            let day = event.start.date();
            let label = step_label(event, (day, day));
            out.push(Step {
                event: event.clone(),
                label,
                depth,
                holds: steps.len(),
                open,
            });
            if open {
                unfold(steps, depth + 1, steps_of, opened, out);
            }
        }
    }
    let unfold = |list| {
        let mut out = Vec::new();
        unfold(list, 0, &steps_of, &state.steps, &mut out);
        out
    };
    let count_here = |event: &EventItem| children_of(event).len();

    let area = ui.available_rect_before_wrap();
    let field = Rangef::new(area.left() + GUTTER, area.right());

    // Rows: one per category, lanes of week items, plus the opened item's children.
    struct Row<'a> {
        lanes: Vec<Vec<&'a EventItem>>,
        children: Vec<Vec<&'a EventItem>>,
        open_lane: Option<usize>,
        weekly: Vec<Vec<Run<'a>>>,
        /// Whether any day around here has a stack, and the hours opened under one.
        stacks: bool,
        held: Vec<Step>,
        /// The day opened inside the range: its lane among the children, and its steps.
        steps: Option<(usize, Vec<Step>)>,
    }
    let day_n = first.num_days_from_ce();
    let mut rows = Vec::with_capacity(v.cats.len());
    for cat in 0..v.cats.len() {
        let mut mine: Vec<&EventItem> =
            items.iter().copied().filter(|e| e.cat_idx == cat).collect();
        mine.sort_by_key(|e| (e.start, std::cmp::Reverse(e.end)));
        let lanes = pack(&mine);
        let open_lane = lanes.iter().position(|lane| {
            lane.iter()
                .any(|e| task_id(e).is_some() && task_id(e) == state.open.as_deref())
        });
        let children = open_lane
            .and_then(|i| {
                lanes[i]
                    .iter()
                    .find(|e| task_id(e) == state.open.as_deref())
            })
            .map(|e| {
                let mut kids = children_of(e);
                kids.sort_by_key(|k| k.start);
                pack(&kids)
            })
            .unwrap_or_default();
        let steps = children.iter().enumerate().find_map(|(i, lane)| {
            let is_open = |e: &&&EventItem| {
                task_id(e).is_some_and(|id| state.inner == Some(Inner::Task(id.to_owned())))
            };
            lane.iter().find(is_open).map(|e| (i, unfold(steps_of(e))))
        });
        let held = match state.inner {
            Some(Inner::Day(c, day)) if c == cat => unfold(stack_of(cat, day)),
            _ => Vec::new(),
        };
        let stacks = (day_n - 7..day_n + 14).any(|day| !stack_of(cat, day).is_empty());
        rows.push(Row {
            lanes,
            children,
            open_lane,
            weekly: loops(v, cat),
            stacks,
            held,
            steps,
        });
    }
    // The tray stays put at the foot of the page; the rows above it scroll.
    let chips = tray_layout(ui, &waiting, area.width() - GUTTER - 4.);
    let tray_rows = chips.iter().map(|(_, r)| r.bottom()).fold(CHIP, f32::max);
    let tray = Rect::from_min_max(
        pos2(
            area.left(),
            area.bottom() - tray_rows.min(3. * (CHIP + 8.)) - 20.,
        ),
        area.max,
    );
    let body = Rect::from_min_max(
        pos2(area.left(), area.top() + HEAD + 1.),
        pos2(area.right(), tray.top()),
    );
    let seen = state.motion.middle();
    let dt = ui.input(|i| i.stable_dt).min(0.05);
    let ease = if v.reduced {
        1.
    } else {
        1. - (-dt * 14.).exp()
    };
    state.lanes.resize(rows.len(), -1.);
    for (row, n) in rows.iter().zip(&mut state.lanes) {
        let in_view = |e: &&EventItem| {
            let (a, b) = columns(e);
            f64::from(b + 1) > seen - 3.4 && f64::from(a) < seen + 3.4
        };
        let want = row
            .lanes
            .iter()
            .rposition(|l| l.iter().any(&in_view))
            .map_or(0., |i| i as f32 + 1.);
        if *n < 0. || (want - *n).abs() < 0.01 {
            *n = want;
        } else {
            *n += (want - *n) * ease;
            ui.ctx().request_repaint();
        }
    }
    let need: Vec<Need> = rows
        .iter()
        .enumerate()
        .map(|(cat, row)| {
            let n = state.lanes[cat];
            let tall = |lane: f32, small: f32| {
                let stack = if row.stacks { stack_height(small) } else { 0. };
                n * lane + row.weekly.len() as f32 * LOOP + stack + 12. + LOAD
            };
            Need {
                plain: tall(LANE, 0.),
                small: tall(SMALL + LANE - CARD, 1.),
                large: tall(LANE, 0.),
            }
        })
        .collect();
    let opened: Vec<f32> = rows
        .iter()
        .map(|row| {
            let steps = row.steps.as_ref().map_or(0, |(_, list)| list.len());
            row.children.len() as f32 * CHILD_LANE + (steps + row.held.len()) as f32 * HOUR
        })
        .collect();
    // The day whose hours are open stays wide, so their names can be read.
    state.motion.pin = match &state.inner {
        Some(Inner::Day(_, day)) => Some(*day),
        Some(Inner::Task(id)) => v
            .events
            .iter()
            .find(|e| task_id(e) == Some(id))
            .map(|e| columns(e).0),
        None => None,
    };
    let days_rect = Rect::from_x_y_ranges(field, Rangef::new(area.top(), tray.top()));
    let levels = state
        .motion
        .rows(ui, v, &Names::categories(v), &need, &opened, body);
    let (axis, moved) = state.motion.cells(ui, v, days_rect, &levels);
    action = moved.or(action);
    action = super::axis::head(ui, v, &axis, days_rect).or(action);
    let mut cards = Vec::new();

    let mut child_ui = ui.new_child(egui::UiBuilder::new().id_salt("week-rows").max_rect(body));
    // Everything on the days is cut off at the category names.
    child_ui.set_clip_rect(ui.clip_rect().intersect(body).intersect(days_rect));
    {
        let ui = &mut child_ui;
        let view = ui.clip_rect();
        for (cat, row) in rows.iter().enumerate() {
            let level = levels[cat];
            let bottom = level.y.max;
            let card_h = CARD + (SMALL - CARD) * level.small;
            let cat_color = v.theme.mono.unwrap_or_else(|| v.cat_color(cat));
            let mut lane_y = level.y.min + 6.;
            for (li, lane) in row.lanes.iter().enumerate() {
                for &event in lane {
                    let (a, b) = columns(event);
                    let full = Rect::from_min_max(
                        pos2(axis.x(a) + 4., lane_y),
                        pos2(axis.x(b + 1) - 4., lane_y + card_h),
                    );
                    // Cut off at the page, so its words stay in view.
                    let r = full.intersect(view.expand2(vec2(0., 400.)));
                    if r.width() < 6. {
                        continue;
                    }
                    cards.push(r.intersect(view));
                    let n = count_here(event);
                    let open = task_id(event).is_some() && task_id(event) == state.open.as_deref();
                    if n > 0 && !open {
                        // The stacked edge of the children lying underneath.
                        for k in [2., 1.] {
                            ui.painter().rect_stroke(
                                r.translate(vec2(0., 3. * k)).shrink2(vec2(5. * k, 0.)),
                                8,
                                Stroke::new(1_f32, t.hair),
                                StrokeKind::Inside,
                            );
                        }
                        // Keeps the stack edges outside the card.
                        ui.painter().rect_filled(r, 8, t.paper);
                    }
                    let id = ui.id().with(("week-item", &event.source));
                    let response = ui
                        .interact(r, id, Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let tall = r.height() >= 44.;
                    let button = n > 0 && r.width() >= if tall { 90. } else { 116. };
                    // The button shares a line with the dates, or with the name in a low card.
                    let label = span_label(event);
                    let long = ui
                        .painter()
                        .layout_no_wrap(label.clone(), FontId::proportional(12.0), t.ink)
                        .size()
                        .x;
                    let label = if button && 11. + long + 54. > r.width() {
                        String::new()
                    } else {
                        label
                    };
                    let spare = if button && !tall { 46. } else { 0. };
                    let (fg, _) = card_beside(ui, v, r, event, &event.title, &label, 14., spare);
                    if response.hovered() || open {
                        ui.painter().rect_stroke(
                            r.expand(2.),
                            10,
                            Stroke::new(
                                if open { 1.5_f32 } else { 1_f32 },
                                if open { t.ink } else { t.muted },
                            ),
                            StrokeKind::Outside,
                        );
                    }
                    let mut pill_clicked = false;
                    if button {
                        let p = Rect::from_min_size(
                            pos2(
                                r.right() - 48.,
                                r.bottom() - (r.height() / 2. + 10.).min(26.),
                            ),
                            vec2(42., 20.),
                        );
                        let label = format!("{n} {}", if open { "↑" } else { "↓" });
                        clear(ui, v, event, r, p);
                        if pill(ui, p, id.with("kids"), &label, fg, fg.gamma_multiply(0.12)) {
                            pill_clicked = true;
                            state.open = if open {
                                None
                            } else {
                                task_id(event).map(str::to_owned)
                            };
                            if matches!(state.inner, Some(Inner::Task(_))) {
                                state.inner = None;
                                state.steps.clear();
                            }
                            if state.motion.focus.is_some() {
                                state.motion.focus = Some(cat);
                            }
                        }
                    }
                    if response.clicked() && !pill_clicked {
                        action = Some(Action::Edit(event.source.clone()));
                    }
                }
                lane_y += card_h + LANE - CARD;
                if row.open_lane == Some(li) {
                    for (ki, kids) in row.children.iter().enumerate() {
                        for &kid in kids {
                            let (a, b) = columns(kid);
                            let r = Rect::from_min_max(
                                pos2(axis.x(a) + 3., lane_y),
                                pos2(axis.x(b + 1) - 3., lane_y + CHILD),
                            )
                            .intersect(view.expand2(vec2(0., 400.)));
                            if r.width() < 6. {
                                continue;
                            }
                            let id = ui.id().with(("week-child", &kid.source));
                            let response = ui
                                .interact(r, id, Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            let button = r.width() >= 78. && !steps_of(kid).is_empty();
                            let spare = if button { 44. } else { 0. };
                            let (fg, _) = card_beside(ui, v, r, kid, &kid.title, "", 12.5, spare);
                            if response.hovered() {
                                ui.painter().rect_stroke(
                                    r.expand(1.5),
                                    9,
                                    Stroke::new(1_f32, t.muted),
                                    StrokeKind::Outside,
                                );
                            }
                            // Its hours open below it, in its own column.
                            let steps = steps_of(kid);
                            let n = steps.len();
                            let key = task_id(kid).map(|id| Inner::Task(id.to_owned()));
                            let open = key.is_some() && state.inner == key;
                            let mut went = false;
                            if button {
                                let p = Rect::from_min_size(
                                    r.right_top() + vec2(-48., 9.),
                                    vec2(42., 20.),
                                );
                                let label = format!("{n} {}", if open { "↑" } else { "↓" });
                                clear(ui, v, kid, r, p);
                                if pill(ui, p, id.with("day"), &label, fg, fg.gamma_multiply(0.12))
                                {
                                    state.inner = if open { None } else { key };
                                    state.steps.clear();
                                    went = true;
                                }
                            }
                            if open {
                                let x = Rangef::new(r.left(), r.right());
                                let list = row.steps.as_ref().map_or(&[][..], |(_, list)| list);
                                let top = lane_y + CHILD_LANE - 3.;
                                action =
                                    show_hours(ui, v, list, &mut state.steps, x, top).or(action);
                            }
                            if response.clicked() && !went {
                                action = Some(Action::Edit(kid.source.clone()));
                            }
                        }
                        lane_y += CHILD_LANE;
                        if let Some((_, steps)) = row.steps.as_ref().filter(|(lane, _)| *lane == ki)
                        {
                            lane_y += steps.len() as f32 * HOUR;
                        }
                    }
                }
            }
            let steps = row.steps.as_ref().map_or(0, |(_, list)| list.len());
            let kids = row.children.len() as f32 * CHILD_LANE + steps as f32 * HOUR;
            lane_y = level.y.min + 6. + state.lanes[cat] * (card_h + LANE - CARD) + kids;
            for lane in &row.weekly {
                for &(a, b, event) in lane {
                    let r = Rect::from_min_max(
                        pos2(axis.x(a) + 4., lane_y),
                        pos2(axis.x(b + 1) - 4., lane_y + LOOP - 4.),
                    )
                    .intersect(view.expand2(vec2(0., 400.)));
                    if r.width() < 6. {
                        continue;
                    }
                    let response = ui
                        .interact(
                            r,
                            ui.id().with(("week-loop", &event.source)),
                            Sense::click(),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("每周循环");
                    let color = v.card_color(event);
                    let gone = gone(ui, v, event);
                    let edge = if response.hovered() {
                        t.muted
                    } else {
                        Color32::TRANSPARENT
                    };
                    ui.painter().rect(
                        r,
                        6,
                        color
                            .gamma_multiply(0.16)
                            .lerp_to_gamma(style::shade(t, color), gone),
                        Stroke::new(1_f32, edge),
                        StrokeKind::Inside,
                    );
                    line(
                        ui,
                        r.left_top() + vec2(11., 3.),
                        if r.width() < 40. { 0. } else { r.width() - 16. },
                        &format!("{}  {}", event.title, event.start.format("%H:%M")),
                        FontId::proportional(12.),
                        t.ink.lerp_to_gamma(style::shade_ink(t), gone),
                    );
                    if response.clicked() {
                        // The day under the pointer, not the first of the run.
                        let c = response
                            .interact_pointer_pos()
                            .and_then(|p| axis.day(p.x))
                            .map_or(a, |c| c.clamp(a, b));
                        if let Source::Schedule(id, _) = &event.source {
                            let day = date_of(c);
                            action = Some(Action::Edit(Source::Schedule(id.clone(), day)));
                        }
                    }
                }
                lane_y += LOOP;
            }
            for (c, x) in axis.days() {
                let date = date_of(c);
                let (held, minutes) = load(v, cat, date);
                if held.is_empty() {
                    continue;
                }
                // What the day holds on its own lies stacked in one card, and opens in place.
                let list = stack_of(cat, c);
                if !list.is_empty() {
                    let stack = stack_height(level.small);
                    let r = Rect::from_min_size(
                        pos2(x.min + 4., lane_y + 2.),
                        vec2(x.span() - 8., stack - 10.),
                    )
                    .intersect(view.expand2(vec2(0., 400.)));
                    let key = Some(Inner::Day(cat, c));
                    let open = state.inner == key;
                    if r.width() >= 6. {
                        let id = ui.id().with(("stack", cat, c));
                        let lone = list.len() == 1 && steps_of(list[0]).is_empty();
                        let clicked = stack_card(ui, v, id, r, &list, open, lone);
                        if open {
                            let top = lane_y + stack - 2.;
                            action =
                                show_hours(ui, v, &row.held, &mut state.steps, r.x_range(), top)
                                    .or(action);
                        }
                        if clicked && lone {
                            action = Some(Action::Edit(list[0].source.clone()));
                        } else if clicked {
                            state.inner = if open { None } else { key };
                            state.steps.clear();
                            if state.motion.focus.is_some() {
                                state.motion.focus = Some(cat);
                            }
                        }
                    }
                }
                if minutes == 0 {
                    continue;
                }
                let r = Rect::from_min_max(
                    pos2(x.min + 4., bottom - LOAD),
                    pos2(x.max - 4., bottom - 3.),
                );
                let label = if x.span() >= 40. {
                    hours(minutes)
                } else {
                    String::new()
                };
                let names: Vec<&str> = held.iter().map(|e| e.title.as_str()).collect();
                let response = ui
                    .interact(r, ui.id().with(("week-load", cat, c)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(format!(
                        "{} 件，打开这一天\n{}",
                        names.len(),
                        names.join("\n")
                    ));
                let inset = super::axis::text_inset(x.span()).max(10.) - 4.;
                text(
                    ui,
                    pos2(r.left() + inset, r.top() + 8.),
                    Align2::LEFT_CENTER,
                    label,
                    12.,
                    if response.hovered() { t.ink } else { t.muted },
                );
                let bar = Rect::from_min_size(
                    pos2(r.left() + inset, r.bottom() - 6.),
                    vec2(r.width() - 2. * inset, 3.),
                );
                ui.painter().rect_filled(bar, 2, t.hair);
                let part = (minutes as f32 / 60. / FULL).min(1.);
                ui.painter().rect_filled(
                    Rect::from_min_size(bar.min, vec2(bar.width() * part, 3.)),
                    2,
                    cat_color,
                );
                if response.clicked() {
                    action = Some(Action::Go(Page::Day, date));
                }
            }
        }
    }
    state.motion.cards = cards;
    if let Some(done) = show_tray(ui, v, tray, &waiting, &chips, (Page::Week, first), |p| {
        let c = axis
            .day(p.x)
            .filter(|_| p.y > area.top() && p.y < tray.top())?;
        Some((date_of(c), Rangef::new(axis.x(c), axis.x(c + 1))))
    }) {
        action = Some(done);
    }
    if let Some(Action::Go(Page::Day, date)) = action
        && !v.reduced
    {
        // Read the actual axis, including any widening under the pointer.
        let day = date.num_days_from_ce();
        let column = Rangef::new(axis.x(day), axis.x(day + 1)).intersection(field);
        state.opening = Some(Opening {
            start: ui.input(|i| i.time),
            date,
            area,
            center: column.center(),
            shapes: ui.ctx().graphics_mut(|g| {
                g.entry(ui.layer_id())
                    .all_entries()
                    .skip(first_shape)
                    .cloned()
                    .collect()
            }),
        });
    }
    action
}

/// Everything below an item, however deep.
pub(super) fn under<'a>(task: &'a Task, out: &mut std::collections::HashSet<&'a str>) {
    for child in &task.children {
        out.insert(child.id.as_str());
        under(child, out);
    }
}

/// An item's name with when it is, as far as what it lies in does not say so already.
pub(super) fn step_label(e: &EventItem, within: (NaiveDate, NaiveDate)) -> String {
    let (a, b) = (
        e.start.date(),
        (e.end - Duration::seconds(1)).date().max(e.start.date()),
    );
    let one_day = within.0 == within.1;
    let at = if !e.all_day {
        let time = e
            .fuzzy_slot
            .clone()
            .unwrap_or_else(|| e.start.format("%H:%M").to_string());
        if one_day {
            time
        } else {
            format!("{} {time}", when(a, a))
        }
    } else if (a, b) == within {
        String::new()
    } else {
        when(a, b)
    };
    if at.is_empty() {
        e.title.clone()
    } else {
        format!("{at}  {}", e.title)
    }
}

/// A stretch of days in few characters.
pub(super) fn when(a: NaiveDate, b: NaiveDate) -> String {
    let day = |d: NaiveDate| d.format("%-m.%-d").to_string();
    if a.day() == 1 && b == model::month_end(b) {
        if a.month() == b.month() {
            format!("{}月", a.month())
        } else {
            format!("{}–{}月", a.month(), b.month())
        }
    } else if a == b {
        day(a)
    } else if a.month() == b.month() {
        format!("{}–{}", day(a), b.day())
    } else {
        format!("{}–{}", day(a), day(b))
    }
}

/// How far down a line of text has to go for its characters, not the font's line, to be
/// in the middle.
pub(super) fn settle(ui: &Ui, font: &FontId) -> f32 {
    let g = ui
        .painter()
        .layout_no_wrap("国".into(), font.clone(), Color32::WHITE);
    g.size().y / 2. - g.mesh_bounds.center().y
}

/// What a cell holds, stacked in one card named after the most pressing thing in it.
/// `lone` is a single thing with nothing below it: there is nothing to open, so the card is
/// that thing itself. Returns whether it was clicked.
pub(super) fn stack_card(
    ui: &Ui,
    v: &View<'_>,
    id: egui::Id,
    r: Rect,
    list: &[&EventItem],
    open: bool,
    lone: bool,
) -> bool {
    if !open {
        for k in (1..list.len().min(3)).rev() {
            let k = k as f32;
            ui.painter().rect_stroke(
                r.translate(vec2(0., 3. * k)).shrink2(vec2(4. * k, 0.)),
                8,
                Stroke::new(1_f32, v.theme.hair),
                StrokeKind::Inside,
            );
        }
        ui.painter().rect_filled(r, 8, v.theme.paper);
    }
    // Completing one of them may bring another to the front.
    let come: Vec<f32> = list
        .iter()
        .map(|e| style::completing(ui, &e.source, e.done, v.reduced))
        .collect();
    let Some(i) = (0..list.len()).find(|&i| come[i] != f32::from(u8::from(list[i].done))) else {
        return paint_stack(ui, v, id, r, list, open, lone);
    };
    let before: Vec<EventItem> = list
        .iter()
        .zip(&come)
        .map(|(e, come)| EventItem {
            done: if *come == 0. || *come == 1. {
                e.done
            } else {
                !e.done
            },
            ..(*e).clone()
        })
        .collect();
    let before: Vec<&EventItem> = before.iter().collect();
    let look = |list: &[&EventItem]| {
        front(list, v.now).map(|e| (e.source.clone(), matches!(tone(e, v.now), Tone::Past)))
    };
    if look(list) == look(&before) {
        return paint_stack(ui, v, id, r, list, open, lone);
    }
    style::turning(ui, come[i], list[i].done, |done| {
        paint_stack(
            ui,
            v,
            id,
            r,
            if done == list[i].done { list } else { &before },
            open,
            lone,
        )
    })
}

/// The one that stands for a stack: what has a time presses more than what may be done at
/// any time of the day.
fn front<'a>(list: &[&'a EventItem], now: NaiveDateTime) -> Option<&'a EventItem> {
    let rank = |e: &&EventItem| match tone(e, now) {
        Tone::Now if !e.all_day => 0,
        Tone::Future if !e.all_day => 1,
        Tone::Now | Tone::Future => 2,
        Tone::Past => 3,
    };
    list.iter().copied().min_by_key(rank)
}

fn paint_stack(
    ui: &Ui,
    v: &View<'_>,
    id: egui::Id,
    r: Rect,
    list: &[&EventItem],
    open: bool,
    lone: bool,
) -> bool {
    let t = v.theme;
    let mut response = ui
        .interact(r, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.width() < 116. && !open {
        // Too narrow for the names; they can still be read here.
        response = response.on_hover_ui(|ui| {
            for e in list {
                ui.label(&e.title);
            }
        });
    }
    let Some(first) = front(list, v.now) else {
        return false;
    };
    let mut face = first.clone();
    face.color = None;
    let n = list.len();
    let arrow = if open { "↑" } else { "↓" };
    let tall = r.height() >= 44.;
    // A name cut down to its dots says less than the count alone.
    let named = |spare: f32| {
        let room = r.width() - 19. - spare;
        room >= 38.
            || ui
                .painter()
                .layout_no_wrap(face.title.clone(), bold(13.0), t.ink)
                .size()
                .x
                <= room
    };
    if lone && named(0.) {
        let time = face
            .fuzzy_slot
            .clone()
            .or((!face.all_day).then(|| face.start.format("%H:%M").to_string()))
            .unwrap_or_default();
        card(
            ui,
            v,
            r,
            &face,
            &face.title,
            &time,
            if r.width() >= 76. { 13. } else { 12. },
        );
    } else if r.width() >= 76. && named(if tall { 16. } else { 28. }) {
        let time = face
            .fuzzy_slot
            .clone()
            .or((!face.all_day).then(|| face.start.format("%H:%M").to_string()))
            .filter(|_| r.width() >= 116.);
        let meta = time.map_or(format!("{n} 件"), |time| format!("{time} · {n} 件"));
        let end = if tall {
            arrow.to_owned()
        } else {
            format!("{n} {arrow}")
        };
        let spare = if tall { 16. } else { 28. };
        let (fg, _) = paint_beside(ui, v, r, &face, &face.title, &meta, 13., spare);
        let spot = Rect::from_min_max(
            pos2(r.right() - spare - 4., r.center().y - 7.),
            pos2(r.right() - 7., r.center().y + 7.),
        );
        clear(ui, v, &face, r, spot);
        text(
            ui,
            pos2(r.right() - 9., r.center().y),
            Align2::RIGHT_CENTER,
            end,
            12.,
            fg,
        );
    } else if tall && r.width() >= 50. && named(0.) {
        card(ui, v, r, &face, &face.title, &format!("{n} 件"), 12.);
    } else {
        let label = match r.width() {
            w if w >= 50. => format!("{n} 件"),
            w if w >= 26. => n.to_string(),
            _ => String::new(),
        };
        card(ui, v, r, &face, &label, "", 12.);
    }
    if response.hovered() || open {
        ui.painter().rect_stroke(
            r.expand(1.),
            9,
            Stroke::new(1_f32, if open { t.ink } else { t.muted }),
            StrokeKind::Outside,
        );
    }
    response.clicked()
}

/// The things in an opened stack, one below the other in the column of their cell.
pub(super) fn show_hours(
    ui: &Ui,
    v: &View<'_>,
    list: &[Step],
    opened: &mut Vec<String>,
    x: Rangef,
    top: f32,
) -> Option<Action> {
    // Nothing else lies beside an opened list, so a narrow cell's reaches out over the next
    // ones, and further the deeper it goes.
    let view = ui.clip_rect();
    let deepest = list.iter().map(|s| s.depth).max().unwrap_or(0) as f32;
    let want = (LIST + 10. * deepest).min(view.width() - 8.);
    let x = if x.span() < want {
        let left = x.min.min(view.right() - 4. - want).max(view.left());
        Rangef::new(left, left + want)
    } else {
        x
    };
    let mut action = None;
    for (i, step) in list.iter().enumerate() {
        let e = &step.event;
        let top = top + i as f32 * HOUR;
        let r = Rect::from_min_max(
            pos2(x.min + 4. + 10. * step.depth as f32, top),
            pos2(x.max, top + HOUR - 4.),
        );
        let response = ui
            .interact(r, ui.id().with(("hour", &e.source)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(&e.title);
        let button = step.holds > 0 && r.width() >= 78.;
        let (fg, _) = card_beside(
            ui,
            v,
            r,
            e,
            &step.label,
            "",
            12.,
            if button { 38. } else { 0. },
        );
        let mut toggled = false;
        if button {
            let p = Rect::from_min_size(pos2(r.right() - 41., r.top() + 3.), vec2(38., HOUR - 10.));
            clear(ui, v, e, r, p);
            let label = format!("{} {}", step.holds, if step.open { "↑" } else { "↓" });
            if pill(
                ui,
                p,
                response.id.with("steps"),
                &label,
                fg,
                fg.gamma_multiply(0.12),
            ) {
                toggled = true;
                if let Some(id) = task_id(e) {
                    if step.open {
                        opened.retain(|o| o != id);
                    } else {
                        opened.push(id.to_owned());
                    }
                }
            }
        }
        if response.hovered() {
            let edge = Stroke::new(1_f32, v.theme.muted);
            ui.painter()
                .rect_stroke(r.expand(1.), 9, edge, StrokeKind::Outside);
        }
        if response.clicked() && !toggled {
            action = Some(Action::Edit(e.source.clone()));
        }
    }
    action
}

fn hours(minutes: i64) -> String {
    if minutes < 60 {
        format!("{minutes} 分")
    } else if minutes % 60 == 0 {
        format!("{} 时", minutes / 60)
    } else {
        format!("{:.1} 时", minutes as f32 / 60.)
    }
}

/// Wraps the chips; rectangles are relative to the tray's first chip.
pub(super) fn tray_layout(ui: &Ui, waiting: &[Waiting], width: f32) -> Vec<(String, Rect)> {
    let mut at = pos2(0., 0.);
    waiting
        .iter()
        .map(|w| {
            let label = if w.late.is_empty() {
                w.title.clone()
            } else {
                format!("{} · {}", w.title, w.late)
            };
            let need = ui
                .painter()
                .layout_no_wrap(label.clone(), FontId::proportional(13.), Color32::WHITE)
                .size()
                .x;
            let w = (need + 28.).min(240.).min(width);
            // Leaves room for the add button on the first row.
            if at.x > 0. && at.x + w > width - if at.y == 0. { 96. } else { 0. } {
                at = pos2(0., at.y + CHIP + 8.);
            }
            let r = Rect::from_min_size(at, vec2(w, CHIP));
            at.x += w + 8.;
            (label, r)
        })
        .collect()
}

fn chip(
    ui: &Ui,
    painter: &egui::Painter,
    t: Theme,
    r: Rect,
    label: &str,
    color: Color32,
    lit: bool,
) {
    painter.rect_filled(r, 7, if lit { t.panel } else { t.paper });
    let edge = r.shrink(0.5);
    painter.extend(egui::Shape::dashed_line(
        &[
            edge.left_top(),
            edge.right_top(),
            edge.right_bottom(),
            edge.left_bottom(),
            edge.left_top(),
        ],
        Stroke::new(
            1_f32,
            if lit {
                t.ink
            } else {
                t.muted.gamma_multiply(0.7)
            },
        ),
        4.,
        3.,
    ));
    painter.rect_filled(
        Rect::from_min_size(r.left_top() + vec2(7., 8.), vec2(3., r.height() - 16.)),
        2,
        color,
    );
    let mut job = egui::text::LayoutJob::simple(
        label.to_owned(),
        FontId::proportional(13.),
        t.ink,
        r.width() - 24.,
    );
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    painter.galley(
        pos2(r.left() + 16., r.center().y - galley.size().y / 2.),
        galley,
        t.ink,
    );
}

pub(super) fn show_tray(
    ui: &mut Ui,
    v: &View<'_>,
    tray: Rect,
    waiting: &[Waiting],
    chips: &[(String, Rect)],
    // The page the items wait on, and the first day of its week or month.
    (page, first): (Page, NaiveDate),
    // The day at a position, and how far it reaches across the page.
    day_at: impl Fn(Pos2) -> Option<(NaiveDate, Rangef)>,
) -> Option<Action> {
    let t = v.theme;
    let mut action = None;
    ui.painter()
        .hline(tray.x_range(), tray.top(), Stroke::new(1_f32, t.hair));
    text(
        ui,
        pos2(tray.left() + 11., tray.top() + 10. + CHIP / 2.),
        Align2::LEFT_CENTER,
        "待定",
        13.,
        t.ink,
    );
    let field = Rect::from_min_max(tray.min + vec2(GUTTER + 4., 10.), tray.max);
    // Fixed at the right, so the button stays put as items come and go.
    let add = Rect::from_min_size(pos2(field.right() - 88., field.top()), vec2(88., CHIP));
    let response = ui
        .interact(add, ui.id().with("week-pending-new"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(match page {
            Page::Year => "还没定哪个月的事先记在这里",
            Page::Day => "还没定几点的事先记在这里",
            _ => "还没定哪天的事先记在这里",
        });
    ui.painter()
        .rect_filled(add, 7, if response.hovered() { t.hair } else { t.panel });
    text(
        ui,
        add.center(),
        Align2::CENTER_CENTER,
        "＋ 记一件",
        13.,
        t.ink,
    );
    if response.clicked() {
        action = Some(Action::Place(page, None, first, None));
    }
    if waiting.is_empty() {
        line(
            ui,
            field.min + vec2(0., 7.),
            add.left() - field.left() - 12.,
            match page {
                Page::Year => "今年要做、还没定哪个月的事放这里，拖到上面某个月就排进去",
                Page::Day => "这天要做、还没定时间的事放这里，拖到上面定好时间就排进去",
                Page::Month => "这个月要做、还没定哪天的事放这里，拖到上面某一天就排进去",
                _ => "这周要做、还没定哪天的事放这里，拖到上面某一天就排进去",
            },
            FontId::proportional(13.0),
            t.muted,
        );
    }
    let mut inner = ui.new_child(egui::UiBuilder::new().id_salt("week-tray").max_rect(field));
    inner.set_clip_rect(ui.clip_rect().intersect(field));
    let content = chips.iter().map(|(_, r)| r.bottom()).fold(0., f32::max);
    if content > field.height() {
        inner.set_clip_rect(ui.clip_rect().intersect(Rect::from_min_max(
            field.min,
            pos2(field.right(), field.bottom() - 4.),
        )));
    }
    egui::ScrollArea::vertical()
        .id_salt("week-tray")
        .auto_shrink([false, false])
        .scroll_source(egui::scroll_area::ScrollSource {
            drag: false,
            ..Default::default()
        })
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(&mut inner, |ui| {
            // Chips only claim their own rectangles, which leaves the add button free.
            let origin = ui.cursor().min;
            ui.set_min_height(content);
            for (w, (label, r)) in waiting.iter().zip(chips) {
                let r = r.translate(origin.to_vec2());
                let color = v.source_color(&w.key, w.cat);
                let response = ui
                    .interact(
                        r,
                        ui.id().with(("week-pending", &w.key)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(egui::CursorIcon::Grab)
                    .on_hover_text(match page {
                        Page::Year => "拖到某个月，或点开选择",
                        Page::Day => "拖到上面，或点开定时间",
                        _ => "拖到某一天，或点开选择",
                    });
                chip(ui, ui.painter(), t, r, label, color, response.hovered());
                if let Some(done) = place_item(
                    ui,
                    t,
                    &response,
                    (&w.key, label, color),
                    (page, first),
                    tray,
                    &day_at,
                ) {
                    action = Some(done);
                }
            }
        });
    action
}

/// The tray and undated month rows use the same click, drag preview and drop.
pub(super) fn place_item(
    ui: &Ui,
    t: Theme,
    response: &egui::Response,
    (key, label, color): (&Source, &str, Color32),
    (page, first): (Page, NaiveDate),
    tray: Rect,
    day_at: impl Fn(Pos2) -> Option<(NaiveDate, Rangef)>,
) -> Option<Action> {
    let mut action = None;
    let pointer = response.interact_pointer_pos();
    if response.clicked() {
        action = Some(Action::Place(page, Some(key.clone()), first, None));
    }
    let target = pointer.and_then(&day_at);
    if response.drag_stopped() {
        // Esc also ends a drag, but puts the item back.
        if let Some((day, _)) = target.filter(|_| !ui.input(|i| i.key_pressed(egui::Key::Escape))) {
            action = Some(Action::Place(page, Some(key.clone()), first, Some(day)));
        }
    } else if response.dragged()
        && let Some(pos) = pointer
    {
        let layer = egui::LayerId::new(egui::Order::Tooltip, response.id);
        let painter = ui.ctx().layer_painter(layer);
        if let Some((day, x)) = target {
            let board = Rect::from_x_y_ranges(x, Rangef::new(tray.top() - 4000., tray.top()));
            let top = ui.ctx().content_rect().top();
            painter
                .with_clip_rect(Rect::from_min_max(
                    pos2(tray.left(), top + super::chrome::height(tray.width())),
                    tray.right_top(),
                ))
                .rect_filled(board, 0, color.gamma_multiply(0.12));
            painter.text(
                pos + vec2(14., 30.),
                Align2::LEFT_CENTER,
                if page == Page::Year {
                    format!("{}年{}月", day.year(), day.month())
                } else {
                    let name = ["一", "二", "三", "四", "五", "六", "日"];
                    let name = name[day.weekday().num_days_from_monday() as usize];
                    format!("{}月{}日 周{name}", day.month(), day.day())
                },
                FontId::proportional(12.),
                t.muted,
            );
        }
        chip(
            ui,
            &painter,
            t,
            Rect::from_center_size(pos, vec2(response.rect.width().min(216.), CHIP)),
            label,
            color,
            true,
        );
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    action
}
