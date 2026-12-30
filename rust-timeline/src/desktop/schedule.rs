use super::clock::{Clock, Lens};
use super::halftone::{Edge, Picture};
use super::*;
use std::collections::{HashMap, HashSet};

const GUTTER: f32 = 53.;
/// Between the edge of a card in the columns and what is on it, on both sides.
const INSET: f32 = 14.;
/// Between the columns of the day.
const GAP: f32 = 20.;
/// How far the day moves aside when another takes its place.
const DAY_SLIDE: f32 = 26.;

#[derive(Default)]
pub(super) struct State {
    ring: ring::Ring,
    board: bool,
    day_focus: Option<(NaiveDate, Vec<usize>)>,
    grid_focus: Option<NaiveDate>,
    pub(super) week: super::week::State,
    pictures: HashMap<String, Option<Picture>>,
    /// Items whose steps are shown under them.
    open: HashSet<String>,
    /// The same on the clock, where the list lies over later hours: one at a time.
    over: Option<String>,
    /// Where that list lies.
    over_at: Option<Rect>,
    lens: Lens,
    /// The buttons and boxes on the clock, each with the edge of its card it keeps to.
    grips: Vec<(Rect, f32)>,
    /// What lay behind the cards of the three columns and of the clock, to fade when they turn
    /// into each other.
    scenes: [Vec<egui::epaint::ClippedShape>; 2],
}

#[derive(Clone, Copy)]
struct Card<'a> {
    event: &'a EventItem,
    rect: Rect,
    /// One of the two halves of a single bedtime block.
    joined: bool,
    column: usize,
    timerange: bool,
    past: bool,
    /// How far the list of its steps reaches out below the card.
    tray: f32,
    /// Too short on a plain day for the button of its steps to have the corner to itself.
    low: bool,
    /// How far it is written as in the columns: 0 on the clock, between them on its way.
    listed: f32,
}

impl State {
    fn shows(&self, task: &Task, board: bool) -> bool {
        if board {
            self.over.as_ref() == Some(&task.id)
        } else {
            self.open.contains(&task.id)
        }
    }
}

fn midnight(date: NaiveDate) -> NaiveDateTime {
    date.and_time(chrono::NaiveTime::MIN)
}

fn life_start(v: &View<'_>) -> NaiveDateTime {
    let base = midnight(v.date);
    let hour = v
        .events
        .iter()
        .filter(|event| {
            !event.all_day && !event.sleep && !event.is_prep && event.start.date() == v.date
        })
        .map(|event| event.start.hour())
        .min()
        .unwrap_or(6);
    base + Duration::hours(i64::from(hour))
}

fn hour_min(minutes: i64) -> String {
    format!("{}小时 {:02}分", minutes / 60, minutes % 60)
}

fn is_past(event: &EventItem, now: NaiveDateTime) -> bool {
    event.done
        || if event.point {
            event.start < now
        } else {
            event.end <= now
        }
}

fn is_active(event: &EventItem, now: NaiveDateTime) -> bool {
    !event.done
        && !event.all_day
        && !event.point
        && !event.is_prep
        && event.fuzzy_slot.is_none()
        && event.start <= now
        && now < event.end
}

fn new_on(date: NaiveDate, now: NaiveDateTime, cat: TimeCategory) -> Action {
    let start = if date == now.date() {
        ((now.hour() * 60 + now.minute()).div_ceil(15) * 15).min(1410)
    } else {
        9 * 60
    };
    Action::NewSchedule(date, cat, start, start + 30)
}

fn new_in_cat(date: NaiveDate, now: NaiveDateTime, cat_id: &str) -> Action {
    let start = if date == now.date() {
        ((now.hour() * 60 + now.minute()).div_ceil(15) * 15).min(1410)
    } else {
        9 * 60
    };
    Action::NewScheduleIn(date, cat_id.to_owned(), start, start + 30)
}

fn draw_dashed_line(painter: &egui::Painter, a: Pos2, b: Pos2, stroke: Stroke) {
    let len = (b - a).length();
    if len <= 0.5 {
        return;
    }
    let dash = 6.0_f32;
    let gap = 4.0_f32;
    let dir = (b - a) / len;
    let mut t = 0.0;
    while t < len {
        let e = (t + dash).min(len);
        painter.line_segment([a + dir * t, a + dir * e], stroke);
        t += dash + gap;
    }
}

fn prep_dock_height(minutes: i64) -> f32 {
    let mins = minutes.clamp(10, 120) as f32;
    (30.0 + (mins - 15.0).max(0.0) * 0.65)
        .clamp(30.0, 98.0)
        .round()
}

fn draw_dashed_rect(painter: &egui::Painter, r: Rect, radius: f32, stroke: Stroke) {
    let r = r.shrink(0.5);
    if !r.is_positive() {
        return;
    }
    let dash = 5.0_f32;
    let gap = 3.5_f32;
    let seg = |a: Pos2, b: Pos2| {
        let len = (b - a).length();
        if len <= 0.5 {
            return;
        }
        let dir = (b - a) / len;
        let mut t = 0.0;
        while t < len {
            let e = (t + dash).min(len);
            painter.line_segment([a + dir * t, a + dir * e], stroke);
            t += dash + gap;
        }
    };
    let c = radius.min(r.width() * 0.3).min(r.height() * 0.3);
    seg(pos2(r.left() + c, r.top()), pos2(r.right() - c, r.top()));
    seg(
        pos2(r.right(), r.top() + c),
        pos2(r.right(), r.bottom() - c),
    );
    seg(
        pos2(r.right() - c, r.bottom()),
        pos2(r.left() + c, r.bottom()),
    );
    seg(pos2(r.left(), r.bottom() - c), pos2(r.left(), r.top() + c));
}

fn event_label(
    event: &EventItem,
    reference: NaiveDate,
    now: NaiveDateTime,
    active: bool,
) -> String {
    if let Source::Bill(_, date) = &event.source {
        return match (event.done, date.cmp(&now.date())) {
            (true, _) => "全天 · 已付款",
            (false, std::cmp::Ordering::Less) => "全天 · 已逾期",
            (false, _) => "全天 · 到期",
        }
        .into();
    }
    let sub_prefix = event
        .sub_label
        .as_deref()
        .map(|s| format!("{s} · "))
        .unwrap_or_default();
    if event.all_day {
        return format!("{sub_prefix}全天");
    }
    let clock = |at: NaiveDateTime| {
        let days = (at.date() - reference).num_days();
        let prefix = match days {
            0 => String::new(),
            -1 => "前一天 ".to_owned(),
            1 => "次日 ".to_owned(),
            _ => format!("{}月{}日 ", at.month(), at.day()),
        };
        format!("{prefix}{}", at.format("%H:%M"))
    };
    if event.is_prep {
        let mins = (event.end - event.start).num_minutes();
        return format!(
            "{mins} 分钟 · {} – {}",
            clock(event.start),
            clock(event.end)
        );
    }
    if let Some(slot) = &event.fuzzy_slot {
        let dur = event
            .pomo_minutes
            .map(i64::from)
            .unwrap_or_else(|| (event.end - event.start).num_minutes());
        return format!("{sub_prefix}{slot} · {dur} 分钟");
    }
    if event.point {
        return format!("{sub_prefix}{}", clock(event.start));
    }
    let dur_min = (event.end - event.start).num_minutes();
    let sleep = if event.sleep {
        if dur_min < 180 {
            if event.title.contains("小睡") {
                ""
            } else {
                "小睡 · "
            }
        } else if event.title == "睡眠" {
            ""
        } else {
            "睡眠 · "
        }
    } else {
        ""
    };
    if active {
        let minutes = ((event.end - now).num_milliseconds() + 59_999) / 60_000;
        format!("{sub_prefix}{sleep}进行中 · 还剩 {minutes} 分钟")
    } else {
        format!(
            "{sub_prefix}{sleep}{} – {}",
            clock(event.start),
            clock(event.end)
        )
    }
}

fn galley(
    ui: &Ui,
    value: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(value.to_owned(), font, color, max_width.max(1.));
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

#[derive(Clone, Copy)]
enum Drag<'a> {
    List { width: f32 },
    Timed { clock: &'a Clock },
}

#[derive(Clone, Copy)]
struct Actor {
    board: bool,
    original: Rect,
    visible: Rect,
    /// As on the card, where it set out from and now.
    listed: [f32; 2],
    switched_at: f64,
}

/// How long the three columns take to turn into the clock, and back.
const TURN: f32 = 0.42;

/// How much of the clock is in view: what lies behind the cards fades from one to the other.
fn clock_share(ui: &Ui, board: bool, reduced: bool) -> f32 {
    ui.ctx().animate_bool_with_time(
        egui::Id::new("day-clock"),
        board,
        if reduced { 0. } else { TURN },
    )
}

/// Paints a part of what lies behind the cards, as far as it is `shown`, and keeps it for when
/// it goes.
fn scene<R>(
    ui: &Ui,
    kept: &mut Vec<egui::epaint::ClippedShape>,
    shown: f32,
    paint: impl FnOnce() -> R,
) -> R {
    if shown < 1. {
        return style::faded(ui, shown, paint);
    }
    let next = || {
        ui.ctx()
            .graphics_mut(|g| g.entry(ui.layer_id()).next_idx().0)
    };
    let start = next();
    let out = paint();
    let end = next();
    ui.ctx().graphics_mut(|g| {
        kept.extend(
            g.entry(ui.layer_id())
                .all_entries()
                .skip(start)
                .take(end - start)
                .cloned(),
        )
    });
    out
}

fn leaving_scene(ui: &Ui, kept: &[egui::epaint::ClippedShape], left: f32) {
    if left > 0. {
        style::faded(ui, left, || {
            for shape in kept {
                ui.painter()
                    .with_clip_rect(shape.clip_rect)
                    .add(shape.shape.clone());
            }
        });
    }
}

/// The card where it is on its way between the columns and the clock.
fn present_day_card<'a>(
    ui: &Ui,
    v: &View<'_>,
    card: Card<'a>,
    board: bool,
    order: usize,
) -> Card<'a> {
    let id = egui::Id::new((
        "day-schedule-actor",
        v.date,
        &card.event.source,
        card.event.is_prep,
    ));
    let now = ui.input(|input| input.time);
    let mut actor = ui.data(|data| data.get_temp::<Actor>(id)).unwrap_or(Actor {
        board,
        original: card.rect,
        visible: card.rect,
        listed: [card.listed; 2],
        switched_at: f64::NEG_INFINITY,
    });
    if actor.board != board {
        actor = Actor {
            board,
            original: actor.visible,
            visible: actor.visible,
            listed: [actor.listed[1]; 2],
            switched_at: now,
        };
    }
    // Those later in the day follow a little behind, whatever their category.
    let delay = (order as f64 * 0.008).min(0.12);
    let progress = ((now - actor.switched_at - delay) / f64::from(TURN)).clamp(0., 1.) as f32;
    (actor.visible, actor.listed[1]) = if v.reduced || progress >= 1. {
        actor.switched_at = f64::NEG_INFINITY;
        (card.rect, card.listed)
    } else {
        ui.ctx().request_repaint();
        // Slow at both ends, so that the eye can follow a card from where it was.
        let eased = if progress < 0.5 {
            4. * progress.powi(3)
        } else {
            1. - 4. * (1. - progress).powi(3)
        };
        let rect = Rect::from_min_max(
            actor.original.min.lerp(card.rect.min, eased),
            actor.original.max.lerp(card.rect.max, eased),
        );
        (rect, egui::lerp(actor.listed[0]..=card.listed, eased))
    };
    ui.data_mut(|data| data.insert_temp(id, actor));
    Card {
        rect: actor.visible,
        listed: actor.listed[1],
        ..card
    }
}

fn live(card: Card<'_>, now: NaiveDateTime) -> bool {
    !card.past && is_active(card.event, now)
}
/// The height of a step under its item.
const STEP: f32 = 34.;

/// The item behind an event, if it has a set time and steps of its own.
fn holder<'a>(v: &View<'a>, event: &EventItem) -> Option<&'a Task> {
    let Source::Task(id) = &event.source else {
        return None;
    };
    v.snap
        .task(id)
        .filter(|t| t.range.grain == Grain::Time && !t.children.is_empty())
}

/// The steps of an item with those opened further down, and how deep each lies.
fn steps<'a>(task: &'a Task, open: &HashSet<String>) -> Vec<(&'a Task, usize)> {
    let mut out = vec![];
    for step in &task.children {
        out.push((step, 0));
        if open.contains(&step.id) {
            out.extend(
                steps(step, open)
                    .into_iter()
                    .map(|(t, depth)| (t, depth + 1)),
            );
        }
    }
    out
}

/// The step under way, with the minutes it has left.
fn step_now(task: &Task, now: NaiveDateTime) -> Option<(&Task, u32)> {
    let minute = now.hour() * 60 + now.minute();
    task.children.iter().filter(|t| !t.completed).find_map(|t| {
        let end = t.range.last_minute()?;
        (t.range.first_minute() <= minute && minute < end).then_some((t, end - minute))
    })
}

/// Whether a card has room for its box; `kids` if it needs a button for its steps as well.
fn has_box(card: Rect, kids: bool) -> bool {
    card.width() >= 55.
        && card.height() >= 27.
        && !(kids && card.width() < 106. && card.height() < 42.)
}

/// In the lower right corner, or beside the box where that is too low.
fn steps_button(card: Card<'_>) -> Rect {
    let r = card.rect;
    if !card.low {
        let inset = vec2(
            egui::lerp(6.0..=INSET, card.listed),
            egui::lerp(6.0..=9.0, card.listed),
        );
        return Rect::from_min_size(r.max - inset - vec2(46., 23.), vec2(46., 23.));
    }
    let right = r.right() - if has_box(r, true) { 26. } else { 4. };
    let size = vec2(36., (r.height() - 4.).clamp(5., 20.));
    Rect::from_min_size(
        pos2(
            right - size.x,
            r.top() + 14_f32.min(r.height() / 2.) - size.y / 2.,
        ),
        size,
    )
}

/// Whether the button that shows or hides the steps of an item was pressed.
fn press_steps(ui: &Ui, at: Rect, id: egui::Id, open: bool) -> bool {
    ui.interact(at, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if open { "收起子项" } else { "展开子项" })
        .clicked()
}

fn flip(open: &mut HashSet<String>, task: &Task) {
    if !open.remove(&task.id) {
        open.insert(task.id.clone());
    }
}

/// How far the steps of an item reach out, on the way to `open`.
fn tray(
    ui: &Ui,
    v: &View<'_>,
    event: &EventItem,
    task: &Task,
    open: bool,
    inner: &HashSet<String>,
) -> f32 {
    let full = if open {
        steps(task, inner).len() as f32 * STEP
    } else {
        0.
    };
    let id = card_id(v, event).with("tray");
    ui.ctx()
        .animate_value_with_time(id, full, if v.reduced { 0. } else { 0.24 })
}

/// Drops the items that lie inside another one listed the same day. The hours of an all-day
/// item stay: they are the day.
fn fold<'a, T>(v: &View<'a>, columns: &mut [Vec<T>], event: impl Fn(&T) -> &'a EventItem) {
    let holders: HashSet<&str> = columns
        .iter()
        .flatten()
        .filter_map(|e| holder(v, event(e)))
        .map(|t| t.id.as_str())
        .collect();
    for column in columns {
        column.retain(|item| {
            let Source::Task(id) = &event(item).source else {
                return true;
            };
            let mut path = vec![];
            if let Some(plan) = v.snap.plan_of(id) {
                model::ancestry(&v.snap.timelines[plan].tasks, id, &mut path);
            }
            !path
                .iter()
                .any(|t| t.id != *id && holders.contains(t.id.as_str()))
        });
    }
}

fn paint_steps_button(
    ui: &Ui,
    at: Rect,
    id: egui::Id,
    task: &Task,
    open: bool,
    ink: Color32,
    ground: Color32,
) {
    let hovered = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
    ui.painter().rect_filled(at, 7, ground.gamma_multiply(0.88));
    ui.painter()
        .rect_filled(at, 7, ink.gamma_multiply(if hovered { 0.24 } else { 0.12 }));
    let label = format!("{} {}", task.children.len(), if open { "↑" } else { "↓" });
    text(
        ui,
        at.center(),
        Align2::CENTER_CENTER,
        label,
        if at.height() < 16. { 11. } else { 12. },
        ink,
    );
}

/// Where the steps of a card lie: under it, or on the clock above it when the page ends.
fn tray_rect(ui: &Ui, card: Card<'_>, over: bool, rows: usize) -> Rect {
    let head = card.rect;
    let under = head.with_max_y(head.bottom() + card.tray);
    if !over {
        return under;
    }
    let page = ui.clip_rect();
    let above = head.bottom() + rows as f32 * STEP > page.bottom() - 4.
        && head.top() - page.top() > page.bottom() - head.bottom();
    if !above && head.width() >= 150. {
        return under;
    }
    let width = head.width().max(176.);
    let x = head.left().min(page.right() - 4. - width).max(page.left());
    let y = if above {
        head.top() - 3. - card.tray
    } else {
        head.bottom() + 3.
    };
    Rect::from_min_size(pos2(x, y), vec2(width, card.tray))
}

/// The steps of an item, a line each, on a tray that reaches out from under its card. Where
/// it lies `over` later cards, it stands off from them and is never too narrow to read.
fn paint_steps(
    ui: &Ui,
    v: &View<'_>,
    card: Card<'_>,
    task: &Task,
    over: bool,
    open: &mut HashSet<String>,
) -> Option<Action> {
    let t = v.theme;
    let color = v.card_color(card.event);
    let rows = steps(task, open);
    let tray = tray_rect(ui, card, over, rows.len());
    let apart = tray.width() != card.rect.width() || tray.top() < card.rect.top();
    let head = Rect::from_x_y_ranges(
        tray.x_range(),
        if apart {
            tray.top()..=tray.top()
        } else {
            card.rect.top()..=card.rect.bottom()
        },
    );
    if over {
        let shadow = egui::epaint::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(if t.dark { 130 } else { 60 }),
        };
        ui.painter().add(shadow.as_shape(tray, 6));
        // Nothing under it answers.
        ui.interact(
            tray.intersect(ui.clip_rect()),
            card_id(v, card.event).with("ground"),
            Sense::click(),
        );
    }
    let (ground, line) = if card.past {
        (
            style::shade(t, color),
            if over { t.hair } else { Color32::TRANSPARENT },
        )
    } else {
        (
            t.panel.lerp_to_gamma(color, 0.05),
            color.gamma_multiply(0.62),
        )
    };
    ui.painter().rect(
        tray,
        6,
        ground,
        Stroke::new(1_f32, line),
        StrokeKind::Inside,
    );
    let clip = ui
        .clip_rect()
        .intersect(tray.with_min_y(head.bottom()).shrink2(vec2(1., 0.)));
    let painter = ui.painter().with_clip_rect(clip);
    let minute = v.now.hour() * 60 + v.now.minute();
    let wide = head.width() >= 230.;
    let mut action = None;
    for (n, (step, depth)) in rows.into_iter().enumerate() {
        let row = Rect::from_min_size(
            pos2(head.left(), head.bottom() + n as f32 * STEP),
            vec2(head.width(), STEP),
        );
        let seen = row.intersect(clip);
        if !seen.is_positive() {
            continue;
        }
        let id = card_id(v, card.event).with(("step", &step.id));
        let done = step.completed;
        let come = ui.ctx().animate_bool_with_time(
            id.with("completed"),
            done,
            if v.reduced { 0. } else { style::DONE },
        );
        let (ticked, _, over) = style::finishing(come);
        let timed = step.range.grain == Grain::Time;
        let gone = |end: u32| v.date < v.now.date() || (v.date == v.now.date() && end <= minute);
        let first = step.range.first_minute();
        let under_way = timed
            && !done
            && v.date == v.now.date()
            && step
                .range
                .last_minute()
                .is_some_and(|end| first <= minute && minute < end);
        let faint = if timed && gone(step.range.last_minute().unwrap_or(first)) {
            1.
        } else {
            over
        };
        let ink = t.ink.lerp_to_gamma(style::shade_ink(t), faint);
        let (check, more) = (row.with_min_x(row.right() - 24.), !step.children.is_empty());
        let button =
            Rect::from_center_size(pos2(check.left() - 24., row.center().y), vec2(42., 22.));
        let words = row.with_max_x(if more { button.left() } else { check.left() });
        let body = ui
            .interact(words.intersect(seen), id, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if under_way {
            painter.rect_filled(row, 0, color.gamma_multiply(0.20));
        }
        if body.hovered() || body.has_focus() {
            painter.rect_filled(row, 0, t.ink.gamma_multiply(0.06));
        }
        if n > 0 {
            painter.hline(
                row.left() + 14.0..=row.right(),
                row.top(),
                Stroke::new(1_f32, t.hair),
            );
        }
        let when = match (&step.range.start_time, &step.range.end_time) {
            (Some(from), Some(to)) if timed && wide => format!("{from} – {to}"),
            (Some(from), _) if timed => from.clone(),
            _ => "未定".to_owned(),
        };
        let x = row.left() + 14. + depth as f32 * 14.;
        let mid = |g: &egui::Galley| row.center().y - g.size().y / 2.;
        let when = galley(
            ui,
            &when,
            FontId::proportional(13.),
            t.muted.lerp_to_gamma(style::shade_ink(t), faint),
            90.,
        );
        painter.galley(pos2(x, mid(&when)), when, ink);
        let x = x + if wide { 96. } else { 44. };
        let name = galley(
            ui,
            &step.title,
            FontId::proportional(14.),
            ink,
            words.right() - x - 4.,
        );
        painter.galley(pos2(x, mid(&name)), name, ink);
        if body.clicked() {
            action = Some(Action::Edit(Source::Task(step.id.clone())));
        }
        if more {
            let id = id.with("children");
            if press_steps(ui, button.intersect(seen), id, open.contains(&step.id)) {
                flip(open, step);
            }
            let label = format!(
                "{} {}",
                step.children.len(),
                if open.contains(&step.id) {
                    "↑"
                } else {
                    "↓"
                }
            );
            painter.rect_filled(button, 7, ink.gamma_multiply(0.12));
            painter.text(
                button.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(12.),
                ink,
            );
        }
        let tick = ui
            .interact(check.intersect(seen), id.with("done"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let outline =
            Rect::from_center_size(pos2(row.right() - 13., row.center().y), Vec2::splat(12.));
        let edge = if tick.hovered() { t.ink } else { t.muted };
        painter.rect(
            outline,
            3,
            t.muted.gamma_multiply(ticked),
            Stroke::new(1_f32, edge),
            StrokeKind::Inside,
        );
        style::tick(&painter, outline, ticked, t.paper);
        if tick.clicked() {
            action = Some(Action::Toggle(Source::Task(step.id.clone())));
        }
    }
    action
}

fn cards(
    ui: &mut Ui,
    v: &View<'_>,
    cards: &[Card<'_>],
    drag: Drag<'_>,
    state: &mut State,
) -> Option<Action> {
    let mut fields = [[(Rect::NOTHING, Vec2::ZERO, 0_f32); super::waves::PATTERN_COUNT]; 2];
    for card in cards
        .iter()
        .filter(|c| !c.past && !c.event.is_prep && !live(**c, v.now))
    {
        let pat = v.card_pattern(card.event);
        let (field, weighted, area) = &mut fields[usize::from(card.timerange)][pat];
        *field = field.union(card.rect);
        *weighted += card.rect.center().to_vec2() * card.rect.area();
        *area += card.rect.area();
    }
    let mut action = None;
    let board = matches!(drag, Drag::Timed { .. });
    let mut turns = cards.to_vec();
    // A list that lies over other cards comes after them, also while it closes on the way back
    // to the columns, the one being opened later still,
    // and what is being dragged lies on top of all.
    turns.sort_by_key(|card| {
        let opening =
            matches!(&card.event.source, Source::Task(id) if state.over.as_ref() == Some(id));
        (
            ui.ctx().is_being_dragged(card_id(v, card.event)),
            card.tray > 0.,
            board && opening,
        )
    });
    for target in turns {
        // Keep the common edge together throughout the flight from the columns.
        let at = if target.joined && target.event.is_prep {
            target.event.end
        } else {
            target.event.start
        };
        let order = cards.iter().filter(|c| c.event.start < at).count();
        let card = present_day_card(ui, v, target, board, order);
        // A card being dragged stays alive when the page scrolls it out of view.
        let reach = card.rect.expand2(vec2(0., card.tray));
        if !ui.clip_rect().intersects(reach) && !ui.ctx().is_being_dragged(card_id(v, card.event)) {
            continue;
        }
        let pat = v.card_pattern(card.event);
        let (bounds, weighted, area) = fields[usize::from(card.timerange)][pat];
        let center = if area > 0. {
            (weighted / area - bounds.min.to_vec2()) / bounds.size()
        } else {
            Vec2::splat(0.5)
        };
        let field = bounds.translate(card.rect.min - target.rect.min);
        let task = holder(v, card.event);
        if let Some(task) = task.filter(|t| board && state.shows(t, true)) {
            state.over_at = Some(tray_rect(ui, card, true, steps(task, &state.open).len()));
        }
        if let Some(task) = task
            && card.tray > 0.
            && let Some(next) = paint_steps(ui, v, card, task, board, &mut state.open)
        {
            action = Some(next);
        }
        if let Some(next) = paint_card(ui, v, card, field, center, drag, state) {
            action = Some(next);
        }
        if let Some(task) = task {
            let id = card_id(v, card.event).with("children");
            let open = state.shows(task, board);
            let button = steps_button(card);
            state.grips.push((
                button,
                if card.low {
                    card.rect.top()
                } else {
                    card.rect.bottom()
                },
            ));
            if press_steps(ui, button, id, open) {
                if board {
                    state.over = (!open).then(|| task.id.clone());
                } else {
                    flip(&mut state.open, task);
                }
            }
        }
    }
    action
}

fn card_id(v: &View<'_>, event: &EventItem) -> egui::Id {
    egui::Id::new(("day-schedule", v.date, &event.source, event.is_prep))
}

/// A drag held near the top or bottom scrolls on, to reach the hours out of view.
fn scroll_at_edge(ui: &Ui, pointer: Pos2) {
    const EDGE: f32 = 44.;
    let view = ui.clip_rect();
    let up = (view.top() + EDGE - pointer.y).clamp(0., EDGE);
    let down = (pointer.y - view.bottom() + EDGE).clamp(0., EDGE);
    if up != down {
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        ui.scroll_with_delta_animation(
            vec2(0., (up - down) * 14. * dt),
            egui::style::ScrollAnimation::none(),
        );
        ui.ctx().request_repaint();
    }
}

fn paint_card(
    ui: &Ui,
    v: &View<'_>,
    card: Card<'_>,
    field: Rect,
    center: Vec2,
    drag: Drag<'_>,
    state: &mut State,
) -> Option<Action> {
    let done = card.event.done;
    let come = ui.ctx().animate_bool_with_time(
        card_id(v, card.event).with("completed"),
        done,
        if v.reduced { 0.0 } else { style::DONE },
    );
    let (ticked, ending, over) = style::finishing(come);
    if come == f32::from(u8::from(done)) {
        return paint_look(ui, v, card, field, center, drag, state, ticked, 0.0, 1.0);
    }
    // The finished look comes over the open one, which goes once it is well covered.
    // Lines that differ take turns.
    let mut other = card.event.clone();
    other.done = !done;
    let other = Card {
        event: &other,
        past: is_past(&other, v.now),
        ..card
    };
    let (open, shut) = if done { (other, card) } else { (card, other) };
    let turns = |x: f32| {
        if live(open, v.now) {
            (2.0 * x - 1.0).max(0.0)
        } else {
            1.0
        }
    };
    let rest = (3.0 * (1.0 - over)).min(1.0);
    let under = style::faded(ui, rest, || {
        paint_look(
            ui,
            v,
            open,
            field,
            center,
            drag,
            state,
            ticked,
            ending,
            turns(1.0 - over),
        )
    });
    let top = style::faded(ui, over, || {
        paint_look(
            ui,
            v,
            shut,
            field,
            center,
            drag,
            state,
            ticked,
            0.0,
            turns(over),
        )
    });
    if done { top } else { under }
}

/// A card as it is, with its box ticked as far as `ticked`, what is left of its picture run
/// out as far as `ending` and its last line as clear as `noted`.
#[allow(clippy::too_many_arguments)]
fn paint_look(
    ui: &Ui,
    v: &View<'_>,
    card: Card<'_>,
    field: Rect,
    center: Vec2,
    drag: Drag<'_>,
    state: &mut State,
    ticked: f32,
    ending: f32,
    noted: f32,
) -> Option<Action> {
    let event = card.event;
    let rect = card.rect;
    let id = card_id(v, event);
    let color = v.card_color(event);
    let active = live(card, v.now);
    let guard_cat = v
        .cats
        .get(event.cat_idx)
        .is_some_and(|c| c.rules.overnight_guard);
    let main_sleep = guard_cat && event.sleep && (event.end - event.start).num_minutes() >= 180;
    let is_wake_card = main_sleep && event.end.date() == v.date && event.end.hour() <= 13;
    let is_bed_card = main_sleep && !is_wake_card;
    let logical_prep_day = if event.end.hour() < 6 {
        event.end.date() - Duration::days(1)
    } else {
        event.end.date()
    };

    let movable = !event.point && (event.is_prep || matches!(event.source, Source::Schedule(..)));
    let narrow = rect.width() < 84.;
    let pill_w = if (is_wake_card || is_bed_card) && rect.width() >= 158. && rect.height() >= 36. {
        66.0
    } else if event.is_prep && rect.width() >= 154. && rect.height() >= 22. {
        56.0
    } else {
        0.0
    };
    let list = matches!(drag, Drag::List { .. });
    let check = Rect::from_center_size(
        pos2(
            rect.right()
                - if narrow {
                    10.
                } else {
                    egui::lerp(7.0..=INSET, card.listed) + 6.
                },
            rect.top() + 14.,
        ),
        vec2(if narrow { 18. } else { 20. }, 24.),
    );
    let docked_wake = list && is_wake_card;
    let docked_bed = list && is_bed_card;
    let docked_prep = card.joined && event.is_prep;
    let mut body = rect;
    if list && docked_prep {
        // Extend the top hit strip slightly upward so grabbing the dashed line feels forgiving.
        body.min.y -= 5.0;
    }
    let holder = holder(v, event);
    let show_check = !event.is_prep && pill_w == 0.0 && has_box(rect, holder.is_some());
    if pill_w > 0.0 {
        body.max.x = rect.right() - pill_w - egui::lerp(8.0..=INSET, card.listed);
    } else if holder.is_some() && card.low {
        body.max.x = steps_button(card).left();
    } else if show_check {
        body.max.x = check.left();
    }
    let sense = if movable {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let task = match &event.source {
        Source::Task(id) => v.snap.task(id),
        _ => None,
    };
    let mut picture = task
        .filter(|t| timeline::has_image(t))
        .and_then(|t| timeline::picture(ui, t, &mut state.pictures));
    let pictured = picture.is_some();
    let step = holder.filter(|_| active).and_then(|t| step_now(t, v.now));
    let meta_text = match step {
        Some((step, left)) => format!("{} · 还剩 {left} 分钟", step.title),
        None => event_label(event, v.date, v.now, active),
    };
    let mut response = ui.interact(body, id, sense);
    let cover_title = match &event.source {
        Source::Task(task_id) => v
            .snap
            .task(task_id)
            .and_then(|task| task.extra.get("cover"))
            .and_then(|cover| cover["title"].as_str()),
        Source::Schedule(..) | Source::Bill(..) => None,
    };
    if let Some(title) = cover_title {
        response = response.on_hover_text(format!("封面：{title}"));
    }
    if event.is_prep || docked_wake || docked_bed {
        response = response.on_hover_cursor(egui::CursorIcon::ResizeVertical);
    }
    let pressed = response.is_pointer_button_down_on();
    let hover = response.hovered();
    let painter = ui.painter();
    let dashed = event.is_prep || (card.timerange && event.fuzzy_slot.is_some());
    let past_fill = style::shade(v.theme, color)
        .lerp_to_gamma(v.theme.paper.lerp_to_gamma(v.theme.ink, 0.05), card.listed);
    let card_fill = if pictured {
        timeline::picture_ground(color)
    } else if card.past {
        past_fill
    } else if event.is_prep {
        v.theme
            .panel
            .lerp_to_gamma(color, if v.theme.dark { 0.10 } else { 0.07 })
    } else if active {
        color
    } else {
        v.theme
            .panel
            .lerp_to_gamma(color, if v.theme.dark { 0.18 } else { 0.12 })
    };
    let brightness =
        u32::from(color.r()) * 299 + u32::from(color.g()) * 587 + u32::from(color.b()) * 114;
    let active_ink = if brightness >= 123_000 {
        Color32::from_rgb(19, 33, 51)
    } else {
        Color32::from_rgb(255, 248, 231)
    };
    let frame = (if pictured || (card.past && !(event.is_prep || docked_wake || docked_bed)) {
        Color32::TRANSPARENT
    } else if card.past {
        v.theme.hair
    } else if active {
        active_ink
    } else {
        color
    })
    .gamma_multiply(if card.past {
        0.48
    } else if active {
        0.36
    } else if hover || pressed {
        0.92
    } else {
        0.62
    });
    // In the columns the ground is enough: an outline would cut the pattern that runs across cards.
    let edge = if hover || pressed {
        frame
    } else {
        frame.gamma_multiply(1.0 - card.listed)
    };
    let card_corners = if docked_wake {
        egui::CornerRadius {
            nw: 0,
            ne: 0,
            sw: 6,
            se: 6,
        }
    } else if docked_bed || (card.joined && event.sleep) {
        egui::CornerRadius {
            nw: 0,
            ne: 0,
            sw: 6,
            se: 6,
        }
    } else if docked_prep {
        egui::CornerRadius {
            nw: 6,
            ne: 6,
            sw: 0,
            se: 0,
        }
    } else {
        egui::CornerRadius::same(6)
    };
    if docked_prep {
        painter.rect_filled(rect, card_corners, card_fill);
        let dash_stroke = if hover || pressed {
            Stroke::new(2.0_f32, color)
        } else {
            Stroke::new(1.35_f32, edge)
        };
        draw_dashed_line(
            painter,
            pos2(rect.left() + 6.0, rect.top() + 0.75),
            pos2(rect.right() - 6.0, rect.top() + 0.75),
            dash_stroke,
        );
        // Subtle centered drag handle pill under the top boundary
        let handle = Rect::from_center_size(
            pos2(
                rect.center().x,
                rect.top() + egui::lerp(1.5..=5.0, card.listed),
            ),
            vec2(28.0, 2.5),
        );
        painter.rect_filled(
            handle,
            2,
            if hover || pressed {
                color
            } else {
                color.gamma_multiply(0.55)
            },
        );
    } else if dashed {
        painter.rect_filled(rect, card_corners, card_fill);
        draw_dashed_rect(painter, rect, 6.0, Stroke::new(1.15_f32, frame));
    } else if docked_wake || docked_bed {
        painter.rect_filled(rect, card_corners, card_fill);
        let edge_stroke = Stroke::new(
            if active || hover || pressed {
                1.5_f32
            } else {
                1.0_f32
            },
            frame,
        );
        if docked_wake {
            painter.line_segment(
                [
                    pos2(rect.left() + 4.0, rect.bottom() - 0.5),
                    pos2(rect.right() - 4.0, rect.bottom() - 0.5),
                ],
                edge_stroke,
            );
        } else {
            painter.line_segment(
                [
                    pos2(rect.left(), rect.top() + 0.5),
                    pos2(rect.right(), rect.top() + 0.5),
                ],
                if hover || pressed {
                    edge_stroke
                } else {
                    Stroke::new(1.0_f32, v.theme.hair)
                },
            );
        }
    } else {
        painter.rect(
            rect,
            card_corners,
            card_fill,
            Stroke::new(if active { 1.5_f32 } else { 1_f32 }, edge),
            StrokeKind::Inside,
        );
    }
    let mut avoid = Vec::with_capacity(3);
    let listed = card.listed;
    let compact = listed == 0. && rect.width() < 106.;
    let title_x = rect.left() + egui::lerp(if narrow { 5. } else { 8. }..=INSET, listed);
    // Between the columns and the clock the lines change their size in half points.
    let between = |clock: f32, list: f32| (egui::lerp(clock..=list, listed) * 2.).round() / 2.;
    let title_color = if pictured {
        timeline::ON_PICTURE.gamma_multiply(if card.past { 0.80 } else { 1.0 })
    } else if card.past {
        style::shade_ink(v.theme)
    } else if active {
        active_ink
    } else {
        v.theme.ink
    };
    if let Some(title) = cover_title.filter(|_| !pictured && !card.past && !event.is_prep) {
        let badge = Rect::from_min_size(
            pos2(rect.right() - 34.0, rect.top() + 4.0),
            vec2(28.0, 16.0),
        );
        painter.rect_filled(
            badge,
            4,
            color.gamma_multiply(if active { 0.72 } else { 0.32 }),
        );
        text(
            ui,
            badge.center(),
            Align2::CENTER_CENTER,
            "封面",
            11.0,
            title_color,
        );
        let _ = title;
    }
    let title_width = (body.right() - title_x - 3.).max(1.);
    let compact_prep_single_line = docked_prep && rect.height() < 46.0;
    let title_str = if compact_prep_single_line {
        let mins = (event.end - event.start).num_minutes();
        format!(
            "睡前准备 {mins}分 · {}–{}",
            event.start.format("%H:%M"),
            event.end.format("%H:%M")
        )
    } else {
        event.title.clone()
    };
    let title = if compact && rect.height() >= 42. {
        let layout = |text: String, width: f32, rows: usize| {
            let mut job =
                egui::text::LayoutJob::simple(text, FontId::proportional(13.), title_color, width);
            job.wrap.max_rows = rows;
            job.wrap.break_anywhere = true;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let rows = (((rect.height() - 8.) / 17.).floor() as usize).clamp(1, 4);
        // Only the first row shares its line with the check box; the rows below
        // it may use the card's full width instead of the narrow column beside it.
        let full = (rect.right() - title_x - 4.).max(1.);
        let fits = layout(title_str.clone(), title_width, 1).rows[0].char_count_excluding_newline();
        let split = rows > 1 && full > title_width + 1.;
        let text = if split && fits < 3 && title_str.chars().count() > fits {
            // Too narrow beside the check box to hold a word: leave that row to
            // the box and start the title below it, instead of one stray glyph.
            format!("\n{title_str}")
        } else if split && fits > 0 && fits < title_str.chars().count() {
            let mut text: String = title_str.chars().take(fits).collect();
            text.push('\n');
            text.extend(title_str.chars().skip(fits));
            text
        } else {
            title_str
        };
        layout(text, full.max(title_width), rows)
    } else {
        galley(
            ui,
            &title_str,
            // The name of a card pressed together by the hours opened elsewhere stays whole.
            FontId::new(
                between(
                    (13. * (rect.height() + 1.) / 18.).clamp(8., 13.),
                    (13. * (rect.height() + 1.) / 18.)
                        .clamp(8., if event.is_prep { 13. } else { 16. }),
                ),
                if active && listed == 1. {
                    egui::FontFamily::Name("bold".into())
                } else {
                    egui::FontFamily::Proportional
                },
            ),
            title_color,
            title_width,
        )
    };

    let meta_color = if pictured {
        title_color.gamma_multiply(if card.past { 1.0 } else { 0.87 })
    } else if active {
        active_ink.gamma_multiply(0.87)
    } else if card.past {
        style::shade_ink(v.theme)
    } else {
        v.theme.muted
    }
    .gamma_multiply(noted);
    // The solid card already says it is under way: what is left matters more.
    let meta_size = between(11., 13.);
    let button = holder.map(|_| steps_button(card));
    let meta_right = button
        .filter(|b| b.top() < rect.top() + 40.)
        .map_or(body.right(), |b| b.left());
    let meta_width = (meta_right - title_x - 3.).max(1.);
    let wide = |line: &str| {
        painter
            .layout_no_wrap(line.to_owned(), FontId::proportional(meta_size), meta_color)
            .size()
            .x
    };
    let meta_text = if active
        && let Some((_, left)) = meta_text.rsplit_once(" · ")
        && wide(&meta_text) > meta_width
    {
        match step {
            // A tall card has a line for each.
            Some((step, _)) if rect.height() >= 84. && wide(&step.title) <= meta_width => {
                format!("{}\n{left}", step.title)
            }
            _ => left.replace("分钟", "分"),
        }
    } else {
        meta_text
    };
    let meta = (!compact && !compact_prep_single_line && rect.height() >= 36.)
        .then(|| {
            if meta_text.contains('\n') {
                return painter.layout_no_wrap(
                    meta_text,
                    FontId::proportional(meta_size),
                    meta_color,
                );
            }
            galley(
                ui,
                &meta_text,
                FontId::proportional(meta_size),
                meta_color,
                meta_width,
            )
        })
        .filter(|line| line.size().y + title.size().y + 4. <= rect.height());
    let spare =
        (rect.height() - title.size().y - meta.as_ref().map_or(0., |line| line.size().y)).max(0.);
    // On the clock a card grows as it opens: its lines come in and settle without a jump.
    let by_height = |from: f32, to: f32| egui::remap_clamp(rect.height(), from..=to, 0.0..=1.0);
    let grown = by_height(34., 41.);
    let (named, noted) = (by_height(7., 10.), by_height(39., 45.));
    let alone = ((rect.height() - title.size().y) / 2.).clamp(0., egui::lerp(13.0..=6.0, grown));
    let on_clock = if meta.is_some() {
        egui::lerp(alone..=(spare / 2.).min(6.), grown)
    } else {
        alone
    };
    let in_list = if docked_prep && rect.height() < 46.0 {
        (spare / 2.).max(5.)
    } else {
        (spare / 2.).min(9.)
    };
    let inset = egui::lerp(on_clock..=in_list, listed);
    // A card scrolled partly above the viewport keeps its text at the visible top
    // edge (until the card's own bottom pushes it out), so no block is left nameless.
    let text_h = title.size().y + meta.as_ref().map_or(0., |line| line.size().y);
    let top = (ui.clip_rect().top() + inset)
        .min(
            button
                .filter(|_| !list && !card.low)
                .map_or(rect.bottom(), |b| b.top())
                - text_h
                - inset.max(2.),
        )
        .max(rect.top() + inset);
    let title_pos = pos2(title_x, top);
    let meta_pos = pos2(title_x, title_pos.y + title.size().y);
    avoid.push(Rect::from_min_size(title_pos, title.size()));
    if let Some(meta) = &meta {
        avoid.push(Rect::from_min_size(meta_pos, meta.size()));
    }
    if show_check {
        avoid.push(Rect::from_center_size(check.center(), Vec2::splat(12.)));
    }
    if let Some(picture) = &mut picture {
        // As on the timeline: what has gone by is the picture, the rest its dots.
        let under_way =
            !card.past && (active || event.all_day) && event.start <= v.now && v.now < event.end;
        let part = (v.now - event.start).num_seconds() as f32
            / (event.end - event.start).num_seconds().max(1) as f32;
        let track = timeline::progress_bar(rect, holder.is_some());
        // On the clock the card itself runs down the hours: the line lies at this minute.
        let down = card.timerange;
        let from = under_way.then(|| {
            if let Drag::Timed { clock, .. } = drag
                && down
            {
                let from = life_start(v);
                let at = |t: NaiveDateTime| clock.y((t - from).num_seconds() as f32 / 60.);
                let (start, end) = (
                    at(event.start.max(from)),
                    at(event.end.min(from + Duration::days(1))),
                );
                let part = (at(v.now) - start) / (end - start).max(1.);
                return Edge::Down(egui::lerp(
                    rect.top() + rect.height() * part..=rect.bottom() + 12.0,
                    ending,
                ));
            }
            let x = track.left() + track.width() * part;
            Edge::Across(egui::lerp(
                x.min(rect.right() - 0.16 * rect.width())..=rect.right() + 24.0,
                ending,
            ))
        });
        picture.paint(ui, rect, 6.0, from, true, v.reduced);
        if card.past {
            painter.rect_filled(rect, 6, card_fill.gamma_multiply(0.58));
        }
        let end = avoid
            .iter()
            .take(if meta.is_some() { 2 } else { 1 })
            .map(Rect::right)
            .fold(rect.left(), f32::max);
        timeline::paint_ground(painter, rect, 6.0, end + 24., card_fill);
        let bar = Rect::from_min_size(
            rect.left_top() + vec2(1., 5.),
            vec2(3., rect.height() - 10.),
        );
        painter.rect_filled(
            bar,
            1,
            color.gamma_multiply(if card.past { 0.55 } else { 1.0 }),
        );
        if active && !down {
            let come = track.left() + track.width() * egui::lerp(part..=1.0, ending);
            // A card that comes from the clock is too low for it at first.
            let line = title_color.gamma_multiply(egui::remap_clamp(
                rect.height(),
                44.0..=60.0,
                0.0..=1.0,
            ));
            painter.rect_filled(track, 2, line.gamma_multiply(0.22));
            painter.rect_filled(track.with_max_x(come), 2, line);
        }
    } else if !card.past && !event.is_prep {
        let pat = v.card_pattern(event);
        let seed = if active {
            let (Source::Task(id) | Source::Schedule(id, _) | Source::Bill(id, _)) = &event.source;
            super::waves::seed_of(id)
        } else {
            super::waves::seed_of(&format!("cat-{}-{pat}", event.cat_idx))
        };
        super::waves::paint_field(
            ui,
            rect,
            if active { rect } else { field },
            if active { active_ink } else { color },
            super::waves::FieldPattern {
                pattern: pat,
                active,
                reduced: v.reduced,
                seed,
                center,
                labels: &avoid,
            },
        );
        let plate = painter.with_clip_rect(ui.clip_rect().intersect(rect.shrink(2.)));
        for line in avoid.iter().take(if meta.is_some() { 2 } else { 1 }) {
            style::veil(&plate, *line, card_fill);
        }
        if !active && !docked_wake && !docked_bed {
            let inset = egui::lerp(5.0..=0.0, listed);
            let bar = Rect::from_min_max(
                pos2(rect.left() + 1. - listed, rect.top() + inset),
                pos2(
                    rect.left() + if list { 4. } else { 3. },
                    rect.bottom() - inset,
                ),
            );
            if bar.is_positive() {
                let left = if list { 4 } else { 1 };
                let round = egui::CornerRadius {
                    nw: left,
                    sw: left,
                    ne: 1 - u8::from(list),
                    se: 1 - u8::from(list),
                };
                painter.rect_filled(
                    bar,
                    round,
                    color.gamma_multiply(if list { 1. } else { 0.82 }),
                );
            }
        }
        if dashed {
            draw_dashed_rect(painter, rect, 6.0, Stroke::new(1.15_f32, frame));
        } else if docked_wake {
            painter.line_segment(
                [
                    pos2(rect.left() + 4.0, rect.bottom() - 0.5),
                    pos2(rect.right() - 4.0, rect.bottom() - 0.5),
                ],
                Stroke::new(
                    if active || hover || pressed {
                        1.5_f32
                    } else {
                        1.0_f32
                    },
                    frame,
                ),
            );
        } else if docked_bed {
            painter.line_segment(
                [
                    pos2(rect.left(), rect.top() + 0.5),
                    pos2(rect.right(), rect.top() + 0.5),
                ],
                Stroke::new(
                    if active || hover || pressed {
                        1.5_f32
                    } else {
                        1.0_f32
                    },
                    if hover || pressed {
                        frame
                    } else {
                        v.theme.hair
                    },
                ),
            );
        } else {
            painter.rect_stroke(
                rect,
                card_corners,
                Stroke::new(if active { 1.5_f32 } else { 1_f32 }, edge),
                StrokeKind::Inside,
            );
        }
    }
    let clipped =
        painter.with_clip_rect(
            ui.clip_rect()
                .intersect(rect.shrink(if list { 2. } else { 0. })),
        );
    let line = |shown: f32| {
        let mut line = clipped.clone();
        line.multiply_opacity(shown);
        line
    };
    line(named).galley(title_pos, title, title_color);
    if let Some(meta) = meta {
        line(noted).galley(meta_pos, meta, meta_color);
    }

    if let Some(task) = holder {
        let open = state.shows(task, !list);
        paint_steps_button(
            ui,
            steps_button(card),
            id.with("children"),
            task,
            open,
            title_color,
            card_fill,
        );
    }

    if docked_bed && v.date == v.now.date() && rect.height() >= 82.0 {
        let rem = (event.start - v.now).num_minutes();
        let status = if rem > 0 {
            format!("距入睡 {}小时 {:02}分", rem / 60, rem % 60)
        } else if v.now < event.end {
            "夜间睡眠时段".to_owned()
        } else {
            String::new()
        };
        if !status.is_empty() {
            text(
                ui,
                pos2(rect.left() + INSET, rect.bottom() - 10.0),
                Align2::LEFT_BOTTOM,
                status,
                12.0,
                if active {
                    active_ink.gamma_multiply(0.87)
                } else {
                    v.theme.muted
                },
            );
        }
    }

    // Inline wake / bedtime confirmation pill on overnight sleep cards
    if pill_w > 0.0 && (is_wake_card || is_bed_card) {
        let confirmed = style::sleep_confirmed(v.snap, v.date, is_wake_card);
        let pill_rect = Rect::from_center_size(
            pos2(
                rect.right() - pill_w * 0.5 - egui::lerp(6.0..=INSET, listed),
                rect.top() + 20.0,
            ),
            vec2(pill_w, 24.0),
        );
        let pill_resp = ui
            .interact(pill_rect, id.with("sleep-confirm"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let pill_bg = if confirmed {
            color.gamma_multiply(if v.theme.dark { 0.35 } else { 0.25 })
        } else if pill_resp.hovered() {
            v.theme.hair
        } else {
            v.theme.paper.gamma_multiply(0.55)
        };
        painter.rect(
            pill_rect,
            5,
            pill_bg,
            Stroke::new(1.0_f32, if confirmed { color } else { v.theme.hair }),
            StrokeKind::Inside,
        );
        let label = match (is_wake_card, confirmed) {
            (true, true) => "✓ 按时起床",
            (true, false) => "按时起床",
            (false, true) => "✓ 按时入睡",
            (false, false) => "按时入睡",
        };
        text(
            ui,
            pill_rect.center(),
            Align2::CENTER_CENTER,
            label,
            11.0,
            if confirmed {
                v.theme.ink
            } else {
                v.theme.muted
            },
        );
        if pill_resp.clicked() {
            return Some(Action::ToggleSleepConfirm(v.date, is_wake_card));
        }
    } else if pill_w > 0.0 && event.is_prep {
        // Inline - / + duration stepper on floating bedtime preparation bar
        let cur_prep = (event.end - event.start).num_minutes();
        for (idx, sign, label) in [(0usize, -15i64, "−"), (1usize, 15i64, "＋")] {
            let btn_r = Rect::from_center_size(
                pos2(
                    rect.right() - egui::lerp(42.0..=INSET + 37.0, listed) + idx as f32 * 26.0,
                    rect.center().y.min(rect.top() + 20.0),
                ),
                vec2(22.0, 20.0),
            );
            let r = ui
                .interact(btn_r, id.with(("prep-step", idx)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            painter.rect(
                btn_r,
                4,
                if r.hovered() {
                    v.theme.hair
                } else {
                    Color32::TRANSPARENT
                },
                Stroke::new(1.0_f32, frame),
                StrokeKind::Inside,
            );
            text(
                ui,
                btn_r.center(),
                Align2::CENTER_CENTER,
                label,
                12.0,
                v.theme.ink,
            );
            if r.clicked() {
                return Some(Action::SetPrepMinutes(
                    logical_prep_day,
                    (cur_prep + sign).clamp(15, 120),
                ));
            }
        }
    } else if show_check {
        let check_r = ui.interact(check, id.with("done"), Sense::click());
        if !list {
            state.grips.push((check, rect.top()));
        }
        let outline = Rect::from_center_size(check.center(), Vec2::splat(12.));
        if list && active && !pictured {
            painter.rect_filled(outline.expand(4.), 5, card_fill);
        }
        if pictured {
            painter.rect_filled(outline.expand(4.), 5, card_fill.gamma_multiply(0.77));
        }
        painter.rect(
            outline,
            3,
            if pictured { title_color } else { v.theme.muted }.gamma_multiply(ticked),
            Stroke::new(
                1_f32,
                if pictured {
                    title_color
                } else if check_r.hovered() {
                    v.theme.ink
                } else if card.past {
                    v.theme.muted
                } else if list && active {
                    active_ink
                } else if list {
                    color
                } else {
                    frame
                },
            ),
            StrokeKind::Inside,
        );
        style::tick(
            painter,
            outline,
            ticked,
            if pictured { card_fill } else { v.theme.paper },
        );
        if check_r.clicked() {
            return Some(Action::Toggle(event.source.clone()));
        }
    }
    if response.clicked() && !event.is_prep {
        return Some(Action::Edit(event.source.clone()));
    }
    let grab_id = id.with("grab");
    if response.drag_started()
        && let Some(at) = ui.input(|i| i.pointer.press_origin())
    {
        // Kept from the card's corner, so scrolling on the way counts as movement.
        ui.data_mut(|data| data.insert_temp(grab_id, at - rect.min));
    }
    if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        ui.data_mut(|data| data.remove::<Vec2>(grab_id));
    }
    let max_col = v.cats.len().saturating_sub(1);
    if movable
        && !event.is_prep
        && !main_sleep
        && response.has_focus()
        && matches!(drag, Drag::List { .. })
    {
        let step = ui.input(|input| {
            if !input.modifiers.alt {
                0
            } else if input.key_pressed(egui::Key::ArrowLeft) {
                -1
            } else if input.key_pressed(egui::Key::ArrowRight) {
                1
            } else {
                0
            }
        });
        if step != 0 {
            let col = (card.column as i32 + step).clamp(0, max_col as i32) as usize;
            if col != card.column
                && let Some(target_cat) = v.cats.get(col)
            {
                return Some(Action::MoveTo(
                    event.source.clone(),
                    event.start,
                    event.end,
                    target_cat.id.clone(),
                    false,
                ));
            }
        }
    }
    let origin = ui
        .data(|data| data.get_temp::<Vec2>(grab_id))
        .map(|v| rect.min + v);
    let mouse = response
        .interact_pointer_pos()
        .or_else(|| ui.input(|i| i.pointer.latest_pos()));
    if movable
        && (response.dragged() || response.drag_stopped())
        && let (Some(origin), Some(mouse)) = (origin, mouse)
    {
        if response.drag_stopped() {
            ui.data_mut(|data| data.remove::<Vec2>(grab_id));
        }
        if response.dragged() && matches!(drag, Drag::Timed { .. }) && !event.all_day {
            scroll_at_edge(ui, mouse);
        }
        let delta = mouse - origin;
        if event.is_prep {
            let quarters = if let Drag::Timed { clock, .. } = drag {
                (clock.minute(origin.y) - clock.minute(mouse.y)) / 15.
            } else {
                -delta.y / 10.
            };
            let snap_min = quarters.round() as i64 * 15;
            let cur_prep = (event.end - event.start).num_minutes();
            let next_prep = (cur_prep + snap_min).clamp(15, 120);
            if response.dragged() {
                let mut preview = rect;
                if let Drag::Timed { clock, .. } = drag {
                    preview.min.y = clock
                        .later(preview.max.y, -next_prep)
                        .min(preview.max.y - 16.0);
                } else {
                    preview.min.y = preview.max.y - prep_dock_height(next_prep);
                }
                let preview_fill = v
                    .theme
                    .panel
                    .lerp_to_gamma(color, if v.theme.dark { 0.14 } else { 0.10 });
                let new_start = event.end - Duration::minutes(next_prep);
                if docked_prep {
                    let clear_rect = Rect::from_min_max(
                        pos2(rect.left(), rect.top().min(preview.top()) - 2.0),
                        pos2(rect.right(), rect.bottom()),
                    );
                    painter.rect_filled(clear_rect, 0, v.theme.paper);
                    painter.rect_filled(preview, card_corners, preview_fill);
                    draw_dashed_line(
                        painter,
                        pos2(preview.left() + 6.0, preview.top() + 1.0),
                        pos2(preview.right() - 6.0, preview.top() + 1.0),
                        Stroke::new(2.0_f32, color),
                    );
                    let handle = Rect::from_center_size(
                        pos2(preview.center().x, preview.top() + 5.0),
                        vec2(32.0, 3.0),
                    );
                    painter.rect_filled(handle, 2, color);
                    if preview.height() < 46.0 {
                        text(
                            ui,
                            pos2(preview.left() + INSET, preview.center().y),
                            Align2::LEFT_CENTER,
                            format!(
                                "睡前准备 {next_prep}分 · {}–{}",
                                new_start.format("%H:%M"),
                                event.end.format("%H:%M")
                            ),
                            13.0,
                            v.theme.ink,
                        );
                    } else {
                        text(
                            ui,
                            pos2(preview.left() + INSET, preview.top() + 10.0),
                            Align2::LEFT_TOP,
                            "睡前准备",
                            13.0,
                            v.theme.ink,
                        );
                        text(
                            ui,
                            pos2(preview.left() + INSET, preview.top() + 28.0),
                            Align2::LEFT_TOP,
                            format!(
                                "{next_prep} 分钟 · {} – {}",
                                new_start.format("%H:%M"),
                                event.end.format("%H:%M")
                            ),
                            12.0,
                            v.theme.muted,
                        );
                    }
                } else {
                    painter.rect_filled(preview, 6, preview_fill);
                    draw_dashed_rect(painter, preview, 6.0, Stroke::new(2.0_f32, color));
                    let label = format!(
                        "睡前准备 {next_prep}分 · {}–{}",
                        new_start.format("%H:%M"),
                        event.end.format("%H:%M")
                    );
                    let tag_rect = Rect::from_min_size(
                        pos2(preview.left() + 8.0, preview.top() + 6.0),
                        vec2((preview.width() - 16.0).max(60.0), 20.0),
                    );
                    painter.rect_filled(tag_rect, 4, preview_fill);
                    text(
                        ui,
                        pos2(tag_rect.left() + 4.0, tag_rect.center().y),
                        Align2::LEFT_CENTER,
                        label,
                        12.,
                        v.theme.ink,
                    );
                }
                return None;
            }
            if next_prep != cur_prep {
                return Some(Action::SetPrepMinutes(logical_prep_day, next_prep));
            }
            return None;
        }

        let mut start = event.start;
        let mut end = event.end;
        let mut target_cat_idx = event.cat_idx;
        let mut clear_fuzzy = false;
        let mut preview = rect;
        let mut prep_preview: Option<(Rect, NaiveDateTime, NaiveDateTime)> = None;
        match drag {
            Drag::List { width } => {
                if docked_wake || docked_bed {
                    let snap_min = (delta.y / 16.0).round() as i64 * 15;
                    let py = delta.y.clamp(-64.0, 64.0);
                    if docked_wake {
                        end = (event.end + Duration::minutes(snap_min))
                            .max(event.start + Duration::minutes(180));
                        preview.max.y = (rect.bottom() + py).max(rect.top() + 48.0);
                    } else {
                        start = (event.start + Duration::minutes(snap_min))
                            .min(event.end - Duration::minutes(180));
                        preview.min.y = (rect.top() + py).min(rect.bottom() - 56.0);
                        let pm = style::prep_minutes_on(v.snap, v.date, v.prep_minutes);
                        let ph = prep_dock_height(pm);
                        let p_rect = Rect::from_min_max(
                            pos2(rect.left(), preview.top() - ph),
                            pos2(rect.right(), preview.top()),
                        );
                        prep_preview = Some((p_rect, start - Duration::minutes(pm), start));
                    }
                } else {
                    let target = (card.column as i32 + (delta.x / width).round() as i32)
                        .clamp(0, max_col as i32) as usize;
                    target_cat_idx = target;
                    preview =
                        rect.translate(vec2((target as f32 - card.column as f32) * width, 0.));
                }
            }
            // An all-day card has no hour to be moved to.
            Drag::Timed { .. } if event.all_day => {}
            Drag::Timed { clock } => {
                let snap =
                    ((clock.minute(mouse.y) - clock.minute(origin.y)) / 15.).round() as i64 * 15;
                let offset = Duration::minutes(snap);
                let resize_bottom = rect.height() >= 34. && (origin.y - rect.bottom()).abs() < 6.;
                let resize_top =
                    main_sleep && rect.height() >= 34. && (origin.y - rect.top()).abs() < 6.;
                clear_fuzzy = true;
                if resize_bottom {
                    end = (end + offset).max(start + Duration::minutes(15));
                    preview.max.y = clock.later(preview.max.y, snap).max(preview.min.y + 9.);
                } else if resize_top {
                    start = (start + offset).min(end - Duration::minutes(15));
                    preview.min.y = clock.later(preview.min.y, snap).min(preview.max.y - 9.);
                } else {
                    start += offset;
                    end += offset;
                    preview.min.y = clock.later(rect.top(), snap);
                    preview.max.y = clock.later(rect.bottom(), snap).max(preview.min.y + 17.);
                }
                if main_sleep && (event.start.hour() >= 18 || event.start.hour() < 5) {
                    let ld = if start.hour() < 6 {
                        start.date() - Duration::days(1)
                    } else {
                        start.date()
                    };
                    let pm = style::prep_minutes_on(v.snap, ld, v.prep_minutes);
                    let ph = (preview.top() - clock.later(preview.top(), -pm)).max(16.0);
                    let p_rect = Rect::from_min_max(
                        pos2(preview.left(), preview.top() - ph),
                        pos2(preview.right(), preview.top()),
                    );
                    prep_preview = Some((p_rect, start - Duration::minutes(pm), start));
                }
            }
        }
        if response.dragged() {
            let preview_color = v.cat_color(target_cat_idx);
            if docked_wake || docked_bed {
                let live_sleep_fill = v
                    .theme
                    .panel
                    .lerp_to_gamma(preview_color, if v.theme.dark { 0.22 } else { 0.14 });
                let live_prep_fill = v
                    .theme
                    .panel
                    .lerp_to_gamma(preview_color, if v.theme.dark { 0.12 } else { 0.08 });
                if docked_bed {
                    let pm = style::prep_minutes_on(v.snap, v.date, v.prep_minutes);
                    let old_prep_top = rect.top() - prep_dock_height(pm);
                    let new_top = prep_preview
                        .map(|(pr, _, _)| pr.top())
                        .unwrap_or(preview.top());
                    let clear_rect = Rect::from_min_max(
                        pos2(rect.left(), old_prep_top.min(new_top) - 2.0),
                        pos2(rect.right(), rect.bottom()),
                    );
                    painter.rect_filled(clear_rect, 0, v.theme.paper);
                    if let Some((p_rect, p_st, p_en)) = prep_preview {
                        painter.rect_filled(
                            p_rect,
                            egui::CornerRadius {
                                nw: 6,
                                ne: 6,
                                sw: 0,
                                se: 0,
                            },
                            live_prep_fill,
                        );
                        draw_dashed_line(
                            painter,
                            pos2(p_rect.left() + 6.0, p_rect.top() + 0.75),
                            pos2(p_rect.right() - 6.0, p_rect.top() + 0.75),
                            Stroke::new(1.5_f32, preview_color),
                        );
                        let handle = Rect::from_center_size(
                            pos2(p_rect.center().x, p_rect.top() + 5.0),
                            vec2(28.0, 2.5),
                        );
                        painter.rect_filled(handle, 2, preview_color.gamma_multiply(0.7));
                        if p_rect.height() < 46.0 {
                            text(
                                ui,
                                pos2(p_rect.left() + INSET, p_rect.center().y),
                                Align2::LEFT_CENTER,
                                format!(
                                    "睡前准备 {pm}分 · {}–{}",
                                    p_st.format("%H:%M"),
                                    p_en.format("%H:%M")
                                ),
                                13.0,
                                v.theme.ink,
                            );
                        } else {
                            text(
                                ui,
                                pos2(p_rect.left() + INSET, p_rect.top() + 10.0),
                                Align2::LEFT_TOP,
                                "睡前准备",
                                13.0,
                                v.theme.ink,
                            );
                            text(
                                ui,
                                pos2(p_rect.left() + INSET, p_rect.top() + 28.0),
                                Align2::LEFT_TOP,
                                format!(
                                    "{pm} 分钟 · {} – {}",
                                    p_st.format("%H:%M"),
                                    p_en.format("%H:%M")
                                ),
                                12.0,
                                v.theme.muted,
                            );
                        }
                    }
                    painter.rect_filled(preview, card_corners, live_sleep_fill);
                    painter.line_segment(
                        [
                            pos2(preview.left(), preview.top() + 1.0),
                            pos2(preview.right(), preview.top() + 1.0),
                        ],
                        Stroke::new(2.0_f32, preview_color),
                    );
                    let end_prefix = if end.date() > v.date { "次日 " } else { "" };
                    let start_prefix = if start.date() > v.date { "次日 " } else { "" };
                    text(
                        ui,
                        pos2(preview.left() + INSET, preview.top() + 9.0),
                        Align2::LEFT_TOP,
                        &event.title,
                        16.0,
                        v.theme.ink,
                    );
                    text(
                        ui,
                        pos2(preview.left() + INSET, preview.top() + 30.0),
                        Align2::LEFT_TOP,
                        format!(
                            "{start_prefix}{} – {end_prefix}{}",
                            start.format("%H:%M"),
                            end.format("%H:%M")
                        ),
                        13.0,
                        v.theme.muted,
                    );
                    if v.date == v.now.date() && preview.height() >= 82.0 {
                        let rem = (start - v.now).num_minutes();
                        let status = if rem > 0 {
                            format!("距入睡 {}小时 {:02}分", rem / 60, rem % 60)
                        } else if v.now < end {
                            "夜间睡眠时段".to_owned()
                        } else {
                            String::new()
                        };
                        if !status.is_empty() {
                            text(
                                ui,
                                pos2(preview.left() + INSET, preview.bottom() - 10.0),
                                Align2::LEFT_BOTTOM,
                                status,
                                12.0,
                                v.theme.muted,
                            );
                        }
                    }
                } else {
                    let clear_rect = Rect::from_min_max(
                        pos2(rect.left(), rect.top()),
                        pos2(rect.right(), rect.bottom().max(preview.bottom()) + 2.0),
                    );
                    painter.rect_filled(clear_rect, 0, v.theme.paper);
                    painter.rect_filled(
                        preview,
                        card_corners,
                        if card.past {
                            past_fill
                        } else {
                            live_sleep_fill
                        },
                    );
                    painter.line_segment(
                        [
                            pos2(preview.left() + 4.0, preview.bottom() - 1.0),
                            pos2(preview.right() - 4.0, preview.bottom() - 1.0),
                        ],
                        Stroke::new(2.0_f32, preview_color),
                    );
                    let start_prefix = if start.date() < v.date {
                        "前一天 "
                    } else {
                        ""
                    };
                    text(
                        ui,
                        pos2(preview.left() + INSET, preview.top() + 9.0),
                        Align2::LEFT_TOP,
                        &event.title,
                        16.0,
                        if card.past {
                            style::shade_ink(v.theme)
                        } else {
                            v.theme.ink
                        },
                    );
                    text(
                        ui,
                        pos2(preview.left() + INSET, preview.top() + 30.0),
                        Align2::LEFT_TOP,
                        format!(
                            "{start_prefix}{} – {}",
                            start.format("%H:%M"),
                            end.format("%H:%M")
                        ),
                        13.0,
                        v.theme.muted,
                    );
                    if preview.height() >= 76.0 {
                        text(
                            ui,
                            pos2(preview.left() + INSET, preview.bottom() - 8.0),
                            Align2::LEFT_BOTTOM,
                            format!("{} 起床", end.format("%H:%M")),
                            12.0,
                            preview_color.gamma_multiply(0.9),
                        );
                    }
                }
                return None;
            }
            if let Some((p_rect, p_st, p_en)) = prep_preview {
                painter.rect_filled(p_rect, 6, v.theme.panel.gamma_multiply(0.65));
                draw_dashed_rect(painter, p_rect, 6.0, Stroke::new(1.5_f32, preview_color));
                text(
                    ui,
                    p_rect.left_top() + vec2(8., 4.),
                    Align2::LEFT_TOP,
                    format!("睡前准备 {}–{}", p_st.format("%H:%M"), p_en.format("%H:%M")),
                    11.,
                    v.theme.ink,
                );
            }
            painter.rect(
                preview,
                6,
                // In the columns it can lie on the words that add an item.
                v.theme.panel.gamma_multiply(if list { 0.96 } else { 0.75 }),
                Stroke::new(2_f32, preview_color),
                StrokeKind::Inside,
            );
            text(
                ui,
                preview.left_top() + vec2(8., 5.),
                Align2::LEFT_TOP,
                format!(
                    "{}  {}–{}",
                    event.title,
                    start.format("%H:%M"),
                    end.format("%H:%M")
                ),
                12.,
                v.theme.ink,
            );
            return None;
        }
        if start != event.start || end != event.end || target_cat_idx != event.cat_idx {
            let target_id = v
                .cats
                .get(target_cat_idx)
                .map(|c| c.id.clone())
                .unwrap_or_else(|| event.cat.name().to_owned());
            return Some(Action::MoveTo(
                event.source.clone(),
                start,
                end,
                target_id,
                clear_fuzzy,
            ));
        }
    }
    None
}

fn day_list(ui: &mut Ui, v: &View<'_>, size: Vec2, state: &mut State) -> Option<Action> {
    let n = v.cats.len().clamp(1, 6);
    let min_w = if n > 4 { 220. } else { 181. };
    let width = ((size.x + GAP) / n as f32).max(min_w);
    let guard_col = v.cats.iter().take(n).position(|c| c.rules.overnight_guard);
    let mut top_wake_sleep: Option<&EventItem> = None;
    let mut bottom_sleep: Option<&EventItem> = None;
    let mut bottom_prep: Option<&EventItem> = None;
    let mut columns: Vec<Vec<&EventItem>> = vec![Vec::new(); n];
    let start = life_start(v);
    let end = start + Duration::days(1);
    let date_start = midnight(v.date);
    let date_end = date_start + Duration::days(1);
    for event in v.events {
        let col = event.cat_idx.min(n - 1);
        if Some(col) == guard_col {
            if event.is_prep {
                if bottom_prep.is_none() {
                    bottom_prep = Some(event);
                }
                continue;
            }
            let main_sleep = event.sleep && (event.end - event.start).num_minutes() >= 180;
            if main_sleep {
                if event.end.date() == v.date && event.end.hour() <= 13 {
                    if top_wake_sleep.is_none() {
                        top_wake_sleep = Some(event);
                        continue;
                    }
                } else if bottom_sleep.is_none() {
                    bottom_sleep = Some(event);
                    continue;
                }
            }
        }
        let include = if event.all_day {
            event.start < date_end && event.end > date_start
        } else if event.point {
            event.start >= start && event.start < end
        } else {
            event.start < end && event.end > start
        };
        if include {
            columns[col].push(event);
        }
    }
    fold(v, &mut columns, |event| *event);
    for column in &mut columns {
        column.sort_by_key(|e| (!e.all_day, e.start));
    }
    let trays: Vec<Vec<f32>> = columns
        .iter()
        .map(|events| {
            events
                .iter()
                .map(|event| {
                    holder(v, event).map_or(0., |task| {
                        tray(ui, v, event, task, state.shows(task, false), &state.open)
                    })
                })
                .collect()
        })
        .collect();

    let wake_block_h = if let Some(wake) = top_wake_sleep {
        let wake_min = (wake.end.hour() * 60 + wake.end.minute()) as f32;
        let ratio = ((wake_min - 270.0) / 360.0).clamp(0.0, 1.0);
        (56.0 + ratio * 84.0).round()
    } else {
        0.0
    };
    let top_band_h = if wake_block_h > 0.0 {
        wake_block_h + 12.0
    } else {
        0.0
    };

    let today = v.date == v.now.date();
    let avail_col_h = (size.y - 40.0).max(180.0);
    let bottom_sleep_h = if let Some(sleep) = bottom_sleep {
        let min_h = 58.0_f32;
        let max_h = (avail_col_h * 0.36).clamp(108.0, 228.0);
        let occ_ratio = if today {
            let wake_anchor = top_wake_sleep
                .map(|w| w.end)
                .unwrap_or_else(|| midnight(v.date) + Duration::hours(7));
            let span = (sleep.start - wake_anchor).num_minutes().max(60) as f32;
            let elapsed = (v.now - wake_anchor).num_minutes() as f32;
            (elapsed / span).clamp(0.0, 1.0).powf(0.85)
        } else {
            0.0
        };
        (min_h + (max_h - min_h) * occ_ratio).round()
    } else {
        0.0
    };
    let bottom_prep_h = if let (Some(prep), Some(_)) = (bottom_prep, bottom_sleep) {
        prep_dock_height((prep.end - prep.start).num_minutes())
    } else {
        0.0
    };
    let pinned_dock_h = if bottom_sleep_h > 0.0 {
        bottom_sleep_h + bottom_prep_h
    } else {
        0.0
    };

    let refreshed = state
        .day_focus
        .as_ref()
        .is_none_or(|(date, vec)| *date != v.date || vec.len() != n);
    if refreshed {
        let focus = (0..n)
            .map(|column| {
                let events = &columns[column];
                events
                    .iter()
                    .position(|event| is_active(event, v.now))
                    .or_else(|| {
                        events
                            .iter()
                            .position(|event| !event.all_day && !event.done && event.start >= v.now)
                    })
                    .or_else(|| events.iter().rposition(|event| !event.all_day))
                    .unwrap_or(0)
            })
            .collect();
        state.day_focus = Some((v.date, focus));
    }
    let focus: Vec<usize> = if today {
        state
            .day_focus
            .as_ref()
            .map(|(_, focus)| {
                (0..n)
                    .map(|i| focus.get(i).copied().unwrap_or(0).min(columns[i].len()))
                    .collect()
            })
            .unwrap_or_else(|| vec![0; n])
    } else {
        vec![0; n]
    };
    let has_day_items = columns.iter().any(|c| !c.is_empty());
    let anchor = focus.iter().copied().max().unwrap_or(0);
    let pad = if today && has_day_items {
        // The sleep dock takes the bottom of its column. Leave the current
        // card and up to three following activities above it on first open.
        let middle = size.y / 2. - 72.;
        let lift = guard_col.map_or(0., |i| {
            let following = columns[i].len().saturating_sub(focus[i] + 1).min(3);
            (following as f32 * 36.).min(pinned_dock_h)
        });
        (middle - lift).max(middle * 0.5).max(0.).round()
    } else {
        0.
    };
    let offsets: Vec<f32> = focus
        .iter()
        .map(|&index| top_band_h + (anchor - index) as f32 * 72. + pad)
        .collect();
    let initial = if today && has_day_items {
        top_band_h + anchor as f32 * 72.
    } else {
        0.
    };
    let rows_height = columns
        .iter()
        .enumerate()
        .map(|(col, events)| {
            let extra = if Some(col) == guard_col {
                pinned_dock_h + 24.0
            } else {
                0.0
            };
            offsets[col] + events.len() as f32 * 72. + trays[col].iter().sum::<f32>() + extra
        })
        .fold(0_f32, f32::max);
    let content = vec2(n as f32 * width - GAP, size.y.max(88. + rows_height + pad));
    scroll(
        ui,
        "day-list",
        size,
        content,
        vec2(0., initial),
        refreshed,
        |ui| {
            let shown = 1. - clock_share(ui, false, v.reduced);
            leaving_scene(ui, &state.scenes[1], 1. - shown);
            let mut kept = Vec::new();
            let (area, _) = ui.allocate_exact_size(content, Sense::hover());
            let mut items = Vec::new();
            let mut action = None;
            let viewport = ui.clip_rect();
            let header_y = area.top().max(viewport.top());
            let painter = ui.painter().clone();

            let col_bottom = viewport.bottom() - 1.;
            let guard_dock_screen = guard_col.and_then(|gc| {
                (pinned_dock_h > 0.0).then(|| {
                    let gx = area.left() + width * gc as f32;
                    Rect::from_min_max(
                        pos2(gx, (col_bottom - pinned_dock_h).max(header_y + 34.)),
                        pos2(gx + width - GAP, col_bottom),
                    )
                })
            });

            let body_clip = viewport.intersect(Rect::from_min_max(
                pos2(
                    viewport.left(),
                    egui::lerp(viewport.top()..=header_y + 34., shown),
                ),
                viewport.max,
            ));
            ui.set_clip_rect(body_clip);

            let wake_bottom_y = area.top() + 34. + pad + wake_block_h;
            let wake_top_y = (wake_bottom_y - wake_block_h).min(header_y + 34.);

            // Top cross-night wake block flush with the top edge of Rest column + universal wake-up alignment line
            if let (Some(gc), Some(wake_event)) = (guard_col, top_wake_sleep) {
                let gx = area.left() + width * gc as f32;
                let wake_rect =
                    Rect::from_min_max(pos2(gx, wake_top_y), pos2(gx + width - GAP, wake_bottom_y));
                items.push(Card {
                    event: wake_event,
                    rect: wake_rect,
                    joined: false,
                    column: gc,
                    timerange: false,
                    past: is_past(wake_event, v.now),
                    tray: 0.,
                    low: false,
                    listed: 1.,
                });
                scene(ui, &mut kept, shown, || {
                    let line_y = wake_rect.bottom();
                    let rest_c = v.cat_color(gc);
                    ui.painter().line_segment(
                        [
                            pos2(area.left(), line_y),
                            pos2(area.left() + n as f32 * width - GAP, line_y),
                        ],
                        Stroke::new(1.0_f32, rest_c.gamma_multiply(0.32)),
                    );
                    if wake_rect.height() >= 76.0 {
                        text(
                            ui,
                            pos2(wake_rect.left() + INSET, wake_rect.bottom() - 8.0),
                            Align2::LEFT_BOTTOM,
                            format!("{} 起床", wake_event.end.format("%H:%M")),
                            12.0,
                            rest_c.gamma_multiply(0.9),
                        );
                    }
                });
            }

            // All columns start their daytime schedules aligned right below the wake-up line (`day_start_y`)
            for (column, cat_def) in v.cats.iter().take(n).enumerate() {
                let x = area.left() + width * column as f32;
                let c = v.cat_color(column);
                let p = ui.painter();
                let col_clip = if Some(column) == guard_col
                    && let Some(dock) = guard_dock_screen
                {
                    body_clip.intersect(Rect::from_min_max(
                        body_clip.min,
                        pos2(body_clip.right(), dock.top()),
                    ))
                } else {
                    body_clip
                };
                for (index, event) in columns[column].iter().enumerate() {
                    let above: f32 = trays[column][..index].iter().sum();
                    let r = Rect::from_min_size(
                        pos2(
                            x,
                            area.top() + 40. + offsets[column] + index as f32 * 72. + above,
                        ),
                        vec2(width - GAP, 65.),
                    );
                    if Some(column) == guard_col
                        && guard_dock_screen.is_some_and(|dock| r.top() >= dock.top())
                    {
                        continue;
                    }
                    items.push(Card {
                        event,
                        rect: r,
                        joined: false,
                        column,
                        timerange: false,
                        past: is_past(event, v.now),
                        tray: trays[column][index],
                        low: false,
                        listed: 1.,
                    });
                }
                let y = area.top()
                    + 40.
                    + offsets[column]
                    + columns[column].len() as f32 * 72.
                    + trays[column].iter().sum::<f32>();
                let add = Rect::from_min_size(pos2(x, y), vec2(width - GAP, 32.));
                scene(ui, &mut kept, shown, || {
                    if col_clip.intersects(add) {
                        let clipped_p = p.with_clip_rect(col_clip);
                        let button = ui
                            .interact(
                                add.intersect(col_clip),
                                ui.id().with(("cat-add", column)),
                                Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        clipped_p.text(
                            pos2(add.left() + INSET, add.center().y),
                            Align2::LEFT_CENTER,
                            "＋ 新建",
                            FontId::proportional(13.),
                            if button.hovered() { c } else { v.theme.muted },
                        );
                        if button.clicked() {
                            action = Some(new_in_cat(v.date, v.now, &cat_def.id));
                        }
                    }
                });
            }
            let clicked = cards(ui, v, &items, Drag::List { width }, state);

            // Pinned bottom rising-tide tonight sleep zone + floating bedtime prep on top of its crest
            let mut dock_action = None;
            if let (Some(gc), Some(sleep_ev), Some(dock)) =
                (guard_col, bottom_sleep, guard_dock_screen)
            {
                ui.set_clip_rect(body_clip);
                scene(ui, &mut kept, shown, || {
                    painter.rect_filled(dock.with_min_y(dock.top() - 8.), 0, v.theme.paper);
                });
                let gx = area.left() + width * gc as f32;
                let sleep_rect = Rect::from_min_max(
                    pos2(gx, dock.bottom() - bottom_sleep_h),
                    pos2(gx + width - GAP, dock.bottom()),
                );
                let mut dock_cards = Vec::with_capacity(2);
                if let Some(prep_ev) = bottom_prep {
                    let prep_rect = Rect::from_min_max(
                        pos2(gx, sleep_rect.top() - bottom_prep_h),
                        pos2(gx + width - GAP, sleep_rect.top()),
                    );
                    dock_cards.push(Card {
                        event: prep_ev,
                        rect: prep_rect,
                        joined: true,
                        column: gc,
                        timerange: false,
                        past: is_past(prep_ev, v.now),
                        tray: 0.,
                        low: false,
                        listed: 1.,
                    });
                }
                dock_cards.push(Card {
                    event: sleep_ev,
                    rect: sleep_rect,
                    joined: bottom_prep.is_some(),
                    column: gc,
                    timerange: false,
                    past: is_past(sleep_ev, v.now),
                    tray: 0.,
                    low: false,
                    listed: 1.,
                });
                dock_action = paint_bottom_sleep_dock(ui, v, &dock_cards, width, state);
            }

            ui.set_clip_rect(viewport);
            let vals: &[i64] = if v.cat_totals.is_empty() {
                &v.totals
            } else {
                v.cat_totals
            };
            scene(ui, &mut kept, shown, || {
                for (column, cat_def) in v.cats.iter().take(n).enumerate() {
                    let x = area.left() + width * column as f32;
                    let color = v.cat_color(column);
                    let header = Rect::from_min_size(pos2(x, header_y), vec2(width - GAP, 34.));
                    painter.rect_filled(header, 0, v.theme.paper);
                    painter.text(
                        pos2(x, header_y + 16.),
                        Align2::LEFT_CENTER,
                        &cat_def.name,
                        FontId::new(16., egui::FontFamily::Name("bold".into())),
                        v.theme.ink,
                    );
                    text(
                        ui,
                        pos2(x + width - GAP, header_y + 16.),
                        Align2::RIGHT_CENTER,
                        hour_min(vals.get(column).copied().unwrap_or(0)),
                        13.,
                        v.theme.muted,
                    );
                    painter.rect_filled(
                        Rect::from_min_size(pos2(x, header_y + 31.), vec2(width - GAP, 2.)),
                        1,
                        color,
                    );
                }
            });
            if shown >= 1. {
                state.scenes[0] = kept;
            }
            dock_action.or(clicked).or(action)
        },
    )
}

fn paint_bottom_sleep_dock(
    ui: &mut Ui,
    v: &View<'_>,
    dock_cards: &[Card<'_>],
    width: f32,
    state: &mut State,
) -> Option<Action> {
    let mut action = None;
    for card in dock_cards {
        let card = present_day_card(ui, v, *card, false, usize::MAX);
        let field = card.rect;
        if let Some(next) = paint_card(
            ui,
            v,
            card,
            field,
            Vec2::splat(0.5),
            Drag::List { width },
            state,
        ) {
            action = Some(next);
        }
    }
    action
}

fn scroll(
    ui: &mut Ui,
    id: &str,
    size: Vec2,
    content: Vec2,
    initial: Vec2,
    force_initial: bool,
    contents: impl FnOnce(&mut Ui) -> Option<Action>,
) -> Option<Action> {
    let mut scroll = egui::ScrollArea::both()
        .id_salt(id)
        .max_width(size.x)
        .max_height(size.y)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    let scroll_id = ui.make_persistent_id(egui::Id::new(id));
    // Bound the previous offset before painting. ScrollArea otherwise clamps it after
    // layout, briefly displaying empty space on resize or when the data shrinks.
    let saved = egui::scroll_area::State::load(ui.ctx(), scroll_id);
    let max = (content - size).max(Vec2::ZERO);
    // At startup egui can lay out a provisional window before Windows supplies
    // the actual size. Follow the initial target on each axis until it is scrolled.
    let target = initial.clamp(Vec2::ZERO, max);
    let target_id = scroll_id.with("anchor");
    let previous = ui.data(|d| d.get_temp::<Vec2>(target_id));
    let mut offset = saved.as_ref().map_or(target, |s| s.offset);
    for axis in 0..2 {
        if force_initial || previous.is_none_or(|prior| (prior[axis] - offset[axis]).abs() < 0.5) {
            offset[axis] = target[axis];
        }
    }
    ui.data_mut(|d| d.insert_temp(target_id, target));
    scroll = scroll.scroll_offset(offset.clamp(Vec2::ZERO, max));
    if ui.rect_contains_pointer(ui.available_rect_before_wrap())
        && ui.memory(|m| m.focused().is_none())
    {
        let amount = ui.input(|i| {
            (i.key_pressed(egui::Key::ArrowDown) as u8 as f32) * -40.
                + (i.key_pressed(egui::Key::ArrowUp) as u8 as f32) * 40.
                + (i.key_pressed(egui::Key::PageDown) as u8 as f32) * -size.y * 0.85
                + (i.key_pressed(egui::Key::PageUp) as u8 as f32) * size.y * 0.85
        });
        if amount != 0. {
            ui.input_mut(|i| i.smooth_scroll_delta.y += amount);
        }
    }
    scroll.show(ui, contents).inner
}
#[derive(Clone, Copy)]
struct Slice<'a> {
    event: &'a EventItem,
    prep: Option<&'a EventItem>,
    start: i64,
    end: i64,
    lane: usize,
    lanes: usize,
    /// How many lanes it is wide: it takes the ones to its right that are free all along.
    span: usize,
}

// Pack overlapping visible spans once. Height-limited short events then use
// exactly the same lanes in column sizing, painting and drag hit testing.
fn pack_slices(items: &mut [Slice<'_>]) -> usize {
    items.sort_by_key(|item| (item.start, item.end));
    let mut peak = 1;
    let mut begin = 0;
    let mut lane_ends = Vec::new();
    while begin < items.len() {
        let mut end = begin;
        let mut until = items[begin].end;
        lane_ends.clear();
        while end < items.len() && items[end].start < until {
            let item = &mut items[end];
            until = until.max(item.end);
            item.lane = lane_ends
                .iter()
                .position(|at| *at <= item.start)
                .unwrap_or(lane_ends.len());
            if item.lane == lane_ends.len() {
                lane_ends.push(item.end);
            } else {
                lane_ends[item.lane] = item.end;
            }
            end += 1;
        }
        let lanes = lane_ends.len();
        for i in begin..end {
            let (lane, start, until) = (items[i].lane, items[i].start, items[i].end);
            let next = items[begin..end]
                .iter()
                .filter(|other| other.lane > lane && other.start < until && other.end > start)
                .map(|other| other.lane)
                .min()
                .unwrap_or(lanes);
            items[i].lanes = lanes;
            items[i].span = next - lane;
        }
        peak = peak.max(lane_ends.len());
        begin = end;
    }
    peak
}

/// Room under the last hour, for half of its label.
const FOOT: f32 = 12.;
/// How wide the one column of the whole day is.
const DAY_WIDTH: f32 = 420.;

/// The categories share one clock, centred in the day page.
fn grid(ui: &mut Ui, v: &View<'_>, size: Vec2, state: &mut State) -> Option<Action> {
    let window = life_start(v);
    let mut slices: Vec<Slice<'_>> = Vec::new();
    let (from, to) = (midnight(v.date), midnight(v.date + Duration::days(1)));
    let mut banners: Vec<_> = v
        .events
        .iter()
        .filter(|event| event.all_day && event.start < to && event.end > from)
        .collect();
    banners.sort_by_key(|event| (event.start, event.cat_idx));
    let heading = 30.;
    let banners_height = banners.len() as f32 * 36. + if banners.is_empty() { 8. } else { 7. };
    // The whole day fits the page.
    let tall = (size.y - heading - banners_height - FOOT).max(24. * 15.);
    // A name needs 17pt and the two margins. Lanes go by the plain day, so that no card
    // changes its lane while the hours open.
    let min_minutes = (19. * 1440. / tall).ceil() as i64;
    let end = window + Duration::days(1);
    for event in v.events.iter().filter(|event| !event.all_day) {
        let a = (event.start.max(window) - window).num_minutes();
        let e = if event.point {
            event.start + Duration::minutes(20)
        } else {
            event.end
        };
        let b = (e.min(end) - window).num_minutes();
        if a < b && (!event.point || event.start >= window) {
            // Events arrive in time order. Pack the whole night once, before the
            // minimum label height can make the prep overlap its own sleep.
            let prep = if event.sleep
                && let Some(i) = slices.iter().rposition(|s| {
                    s.event.is_prep && s.event.source == event.source && s.event.end == event.start
                }) {
                Some(slices.remove(i).event)
            } else {
                None
            };
            let start = prep
                .map_or(a, |p| (p.start.max(window) - window).num_minutes())
                .min(1440 - min_minutes);
            slices.push(Slice {
                event,
                prep,
                start,
                end: b.max(start + min_minutes),
                lane: 0,
                lanes: 1,
                span: 1,
            });
        }
    }
    let mut day = [slices];
    fold(v, &mut day, |slice| slice.event);
    let [mut slices] = day;
    let peak = pack_slices(&mut slices) as f32;
    // As wide as the names need when many things run at once.
    let wide = DAY_WIDTH
        .max(peak * 100.)
        .min(size.x - GUTTER)
        .max(peak * 72. + 5.);
    // The hours and the column together stand in the middle.
    let aside = ((size.x - GUTTER - wide) / 2.).max(0.).round();
    let base_width = aside + GUTTER + wide;
    let size_inner = vec2(base_width, heading + banners_height + tall + FOOT);
    let initial = if v.date == v.now.date() {
        let minutes = (v.now - window).num_minutes().clamp(0, 1440) as f32;
        (tall * minutes / 1440. - size.y / 3.).max(0.)
    } else {
        0.
    };
    let reset = state.grid_focus != Some(v.date);
    state.grid_focus = Some(v.date);
    let extra = banners_height;
    // A long all-day stack scrolls with the grid. A one-pixel change of
    // window height must not suddenly pin all of those rows above the clock.
    let compact_header = banners.len() > 2;
    scroll(
        ui,
        "day-grid",
        size,
        size_inner,
        vec2(
            0.,
            initial
                + if compact_header && initial > 0. {
                    extra
                } else {
                    0.
                },
        ),
        reset,
        |ui| {
            let (area, _) = ui.allocate_exact_size(size_inner, Sense::hover());
            let shown = clock_share(ui, true, v.reduced);
            leaving_scene(ui, &state.scenes[0], 1. - shown);
            let mut kept = Vec::new();
            let left = area.left() + aside + GUTTER;
            let fixed_gutter = (area.left() + aside).max(ui.clip_rect().left());
            let viewport = ui.clip_rect();
            let header_y = area.top().max(viewport.top());
            let header_height = heading + banners_height;
            let extra_top = if compact_header {
                area.top() + heading
            } else {
                header_y + heading
            };
            let header_bottom = (extra_top + extra).max(header_y + heading);
            let grid_top = area.top() + header_height;
            // Cards slide under the hours only where the page scrolls sideways. Elsewhere they
            // fly in from the three columns past them, whole.
            let sideways = base_width > size.x + 1.;
            let from = if sideways {
                fixed_gutter + GUTTER
            } else {
                viewport.left()
            };
            let grid_clip = viewport.intersect(Rect::from_min_max(
                pos2(
                    from,
                    egui::lerp(
                        (viewport.top() + 34.).min(header_bottom)..=header_bottom,
                        shown,
                    ),
                ),
                viewport.max,
            ));
            let bottom = grid_top + tall;
            let page = Rect::from_min_max(
                pos2(fixed_gutter, header_bottom),
                pos2(left + wide + 8., viewport.bottom()),
            );
            let at = ui.input(|i| i.pointer.hover_pos());
            let pointer = at.filter(|_| ui.rect_contains_pointer(page));
            // A list of steps lies over later hours: they stay put while the pointer is in it.
            let listed = state.over.is_some()
                && at.is_some_and(|p| state.over_at.is_some_and(|r| r.expand(4.).contains(p)));
            let held = listed || ui.input(|i| i.pointer.any_down());
            // What is about to be pressed stays under the pointer while its card grows.
            let over = pointer.map(|p| {
                state
                    .grips
                    .iter()
                    .find(|(r, _)| r.expand(2.).contains(p))
                    .map_or(p.y, |(_, edge)| *edge)
            });
            state.grips.clear();
            let clock = state.lens.follow(ui, grid_top, tall, over, held, v.reduced);
            let painter = ui.painter().clone();
            let line = Stroke::new(1_f32, v.theme.hair.gamma_multiply(0.70));
            let mut action = None;
            scene(ui, &mut kept, shown, || {
                for x in [left, left + wide] {
                    painter.line_segment([pos2(x, grid_top), pos2(x, bottom)], line);
                }
                for half in 0..=48 {
                    let y = clock.y(half as f32 * 30.);
                    if y < header_bottom || y > viewport.bottom() + 10. {
                        continue;
                    }
                    painter.line_segment(
                        [pos2(left, y), pos2(left + wide, y)],
                        if half % 2 == 0 {
                            line
                        } else {
                            Stroke::new(1_f32, v.theme.hair.gamma_multiply(0.25))
                        },
                    );
                }
            });
            let mut items = Vec::new();
            for slice in &slices {
                let past =
                    is_past(slice.event, v.now) || window + Duration::minutes(slice.end) <= v.now;
                let y = clock.y(slice.start as f32) + 1.;
                let h = (clock.y(slice.end as f32) - y - 1.).max(9.);
                let lane = (wide - 5.) / slice.lanes as f32;
                let x = left + slice.lane as f32 * lane + 3.;
                let width = slice.span as f32 * lane - 2.;
                let mut rect =
                    Rect::from_min_size(pos2(x, y), vec2(width.max(9.), h.min(bottom - y)));
                if let Some(prep) = slice.prep {
                    // Short preparations borrow room inside the sleep block. They
                    // never move into a second lane or cover the preceding event.
                    let bedtime = (prep.end - window).num_minutes();
                    let seam = clock
                        .y(bedtime as f32)
                        .max(y + 22.)
                        .min(rect.bottom() - 9_f32.min(rect.height() / 2.));
                    items.push(Card {
                        event: prep,
                        rect: Rect::from_min_max(rect.min, pos2(rect.right(), seam)),
                        joined: true,
                        column: 0,
                        timerange: true,
                        past: is_past(prep, v.now),
                        tray: 0.,
                        low: true,
                        listed: 0.,
                    });
                    rect.min.y = seam;
                }
                items.push(Card {
                    event: slice.event,
                    rect,
                    joined: slice.prep.is_some(),
                    column: 0,
                    timerange: true,
                    past,
                    tray: holder(v, slice.event).map_or(0., |task| {
                        tray(
                            ui,
                            v,
                            slice.event,
                            task,
                            state.shows(task, true),
                            &state.open,
                        )
                    }),
                    low: (slice.end - slice.start) as f32 * tall / 1440.
                        < if width < 106. { 80. } else { 56. },
                    listed: 0.,
                });
            }
            ui.set_clip_rect(grid_clip);
            let blank = Rect::from_min_max(pos2(left, grid_top), pos2(left + wide, bottom));
            let blank_response = ui.interact(blank, ui.id().with("time-blank"), Sense::click());
            if blank_response.clicked()
                && let Some(pointer) = blank_response.interact_pointer_pos()
                && !items.iter().any(|card| card.rect.contains(pointer))
            {
                let at = window
                    + Duration::minutes(
                        ((clock.minute(pointer.y) / 15.).floor() as i64).clamp(0, 95) * 15,
                    );
                let minute = at.hour() * 60 + at.minute();
                action = Some(Action::NewSchedule(
                    at.date(),
                    TimeCategory::SelfTime,
                    minute,
                    minute + 30,
                ));
            }
            let clicked = cards(ui, v, &items, Drag::Timed { clock: &clock }, state);
            ui.set_clip_rect(viewport);
            let gutter = Rect::from_min_max(
                pos2(fixed_gutter, area.top()),
                pos2(fixed_gutter + GUTTER, bottom),
            );
            // The hours are written once the cards have passed them.
            scene(ui, &mut kept, shown.powi(3), || {
                if sideways {
                    painter.rect_filled(gutter, 0, v.theme.paper);
                }
                let header = Rect::from_min_size(
                    pos2(area.left(), header_y),
                    vec2(base_width, header_bottom - header_y),
                );
                painter.rect_filled(header, 0, v.theme.paper);
                for half in 0..=48 {
                    let minute = half as f32 * 30.;
                    let y = clock.y(minute);
                    if y < header_bottom - 0.5 || y > viewport.bottom() + 8. {
                        continue;
                    }
                    // The hours the pointer opens are written larger, and halves come in between.
                    let room = clock.y(minute + 30.) - y;
                    let open = egui::remap_clamp(room - tall / 48., 2.0..=14.0, 0.0..=1.0);
                    let shown = if half % 4 == 2 {
                        egui::remap_clamp(y - clock.y(minute - 60.), 9.0..=12.0, 0.0..=1.0)
                    } else if half % 2 == 0 {
                        1.
                    } else {
                        egui::remap_clamp(room, 22.0..=30.0, 0.0..=0.8)
                    };
                    if shown <= 0. {
                        continue;
                    }
                    let at = window + Duration::minutes(i64::from(half) * 30);
                    let prefix = if at.date() != v.date && open < 0.3 {
                        "次日 "
                    } else {
                        ""
                    };
                    let size = if half % 2 == 0 {
                        11. + (open * 4.).round() / 2.
                    } else {
                        11.
                    };
                    text(
                        ui,
                        pos2(gutter.right() - 6., y.max(header_y + heading + 7.)),
                        Align2::RIGHT_CENTER,
                        format!("{prefix}{}", at.format("%H:%M")),
                        size,
                        v.theme
                            .muted
                            .lerp_to_gamma(v.theme.ink, 0.6 * open)
                            .gamma_multiply(shown),
                    );
                }
            });
            let header_clip =
                viewport.intersect(Rect::from_min_max(pos2(from, header_y), viewport.max));
            let mut extra_clip = header_clip;
            extra_clip.min.y = header_y + heading;
            scene(ui, &mut kept, shown, || {
                if !banners.is_empty() {
                    text(
                        ui,
                        pos2(fixed_gutter + GUTTER - 6., extra_top + 15.),
                        Align2::RIGHT_CENTER,
                        "全天",
                        12.,
                        v.theme.muted,
                    );
                }
            });
            let mut all_day_items = Vec::new();
            for (row, event) in banners.iter().copied().enumerate() {
                all_day_items.push(Card {
                    event,
                    joined: false,
                    rect: Rect::from_min_size(
                        pos2(left + 3., extra_top + row as f32 * 36.),
                        vec2(wide - 7., 32.),
                    ),
                    column: 0,
                    timerange: false,
                    past: is_past(event, v.now),
                    tray: 0.,
                    low: false,
                    listed: 0.,
                });
            }
            ui.set_clip_rect(extra_clip);
            let band_action = cards(ui, v, &all_day_items, Drag::Timed { clock: &clock }, state);
            ui.set_clip_rect(header_clip);
            scene(ui, &mut kept, shown, || {
                painter.rect_filled(
                    Rect::from_min_size(
                        pos2(fixed_gutter, header_y),
                        vec2(viewport.width(), heading),
                    ),
                    0,
                    v.theme.paper,
                );
                let mut x = fixed_gutter + GUTTER + 8.;
                for (column, cat) in v.cats.iter().enumerate() {
                    let y = header_y + 14.;
                    ui.painter()
                        .circle_filled(pos2(x, y), 3.5, v.cat_color(column));
                    let name = galley(ui, &cat.name, FontId::proportional(13.), v.theme.ink, 90.);
                    let end = x + 10. + name.size().x;
                    ui.painter()
                        .galley(pos2(x + 10., y - name.size().y / 2.), name, v.theme.ink);
                    x = end + 18.;
                }
            });
            if shown >= 1. {
                state.scenes[1] = kept;
            }
            ui.set_clip_rect(viewport);
            band_action.or(action).or(clicked)
        },
    )
}

pub(super) fn show(
    ui: &mut Ui,
    v: &View<'_>,
    state: &mut State,
    turn: turn::Frame,
) -> Option<Action> {
    let margin = style::gutter(ui.available_width()) as i8;
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: margin,
            right: margin,
            top: 0,
            bottom: 12,
        })
        .show(ui, |ui| show_inset(ui, v, state, turn))
        .inner
}

/// Reserve the tray for items that still need a time. Fixed expenses are all-day cards.
fn foot(ui: &mut Ui, v: &View<'_>, body: &mut Rect) -> (Vec<Source>, Option<Action>) {
    use super::{month, week};
    const ROW: f32 = week::CHIP + 8.;
    let day = v.date;
    let placed = super::place::all(v.snap, v.cats);
    let waiting = month::waiting(v, &placed, (day, day + Duration::days(1)), "之前留下");
    let wide = body.width() - week::GUTTER - 4.;
    let chips = week::tray_layout(ui, &waiting, wide);
    let rows = chips
        .iter()
        .map(|(_, r)| r.bottom())
        .fold(week::CHIP, f32::max);
    let tray = Rect::from_min_max(
        pos2(body.left(), body.bottom() - rows.min(2. * ROW) - 12.),
        body.max,
    );
    body.max.y = tray.top() - 8.;
    let board = *body;
    let target = |p: Pos2| board.contains(p).then_some((day, board.x_range()));
    let action = week::show_tray(ui, v, tray, &waiting, &chips, (Page::Day, day), target);
    let elsewhere = placed
        .iter()
        .filter(|p| p.home.page != Page::Day)
        .map(|p| Source::Task(p.task.id.clone()));
    (
        waiting
            .into_iter()
            .map(|w| w.key)
            .chain(elsewhere)
            .collect(),
        action,
    )
}

fn show_inset(ui: &mut Ui, v: &View<'_>, state: &mut State, turn: turn::Frame) -> Option<Action> {
    let v = &View {
        date: turn.date,
        ..*v
    };
    let week = v.page == Page::Week;
    let mut action = None;
    let (bar, create) = style::Toolbar::show(ui, v);
    if create {
        action = Some(new_on(v.date, v.now, TimeCategory::SelfTime));
    }
    let stop = bar.new.left() - 8.;
    if week {
        let (start, end) = data::interval(v.page, v.date);
        let long_plans = v
            .events
            .iter()
            .filter(|event| event.all_day && event.start < start && event.end > end)
            .collect::<Vec<_>>();
        let rect = bar.before(stop, 82.);
        if !long_plans.is_empty() {
            let response = bar.button(ui, rect, v.theme, "其他计划");
            egui::Popup::menu(&response).show(|ui| {
                ui.set_max_width(250.);
                egui::ScrollArea::vertical()
                    .max_height(240.)
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        for event in long_plans {
                            if ui.button(&event.title).clicked() {
                                action = Some(Action::Edit(event.source.clone()));
                                ui.close();
                            }
                        }
                    });
            });
        }
        bar.date.on_hover_text(format!(
            "{} – {}",
            start.format("%Y.%m.%d"),
            (end - Duration::days(1)).format("%Y.%m.%d")
        ));
    } else {
        let room = stop - (bar.ring_center.x + ring::DIAMETER / 2.) - 8.;
        let button_width = ((room - 6.) / 2.).min(76.);
        let tiny = button_width < 62.;
        let all = bar.before(stop, button_width);
        let cat_btn = bar.before(all.left() - 6., button_width);
        if style::nav(
            ui,
            v.theme,
            cat_btn,
            if tiny { "类别" } else { "新建类别" },
            false,
        ) {
            action = Some(Action::Categories);
        }
        if style::nav(
            ui,
            v.theme,
            all,
            if tiny { "拼接" } else { "全天拼接" },
            state.board,
        ) {
            state.board = !state.board;
        }
        bar.date.on_hover_ui(|ui| {
            let start = life_start(v);
            ui.label(format!(
                "{}　{} – 次日 {}",
                v.date.format("%Y.%m.%d"),
                start.format("%H:%M"),
                start.format("%H:%M")
            ));
        });
    }
    state.ring.show(ui, v, bar.ring_center, None);

    let area = ui.available_rect_before_wrap();
    let mut body = area;
    // What waits for a time is at the foot, and longer plans are on their own page.
    let mut kept = Vec::new();
    let v = if week {
        v
    } else {
        let (left_out, done) = foot(ui, v, &mut body);
        action = done.or(action);
        kept.extend(
            v.events
                .iter()
                .filter(|e| !left_out.contains(&e.source))
                .cloned(),
        );
        &View {
            events: &kept,
            ..*v
        }
    };
    let mut planner = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("schedule-body")
            .max_rect(body),
    );
    planner.set_clip_rect(ui.clip_rect().intersect(body));
    if week {
        return super::week::show(&mut planner, v, &mut state.week).or(action);
    }
    planner.multiply_opacity(turn.opacity);
    let shift = egui::emath::TSTransform::from_translation(vec2(turn.offset * DAY_SLIDE, 0.));
    let clicked = planner
        .with_visual_transform(shift, |ui| {
            if state.board {
                grid(ui, v, body.size(), state)
            } else {
                day_list(ui, v, body.size(), state)
            }
        })
        .inner;
    if let Some(opening) = &state.week.opening
        && !opening.paint(ui, area, turn.target, v.theme.paper)
    {
        state.week.opening = None;
    }
    clicked.or(action)
}
