//! A Monday-first month grid, with a waiting area for plans without a day.
use super::place::Placed;
use super::week::{self, CHIP, GUTTER, Step, Tone, Waiting, bold, line, midnight, task_id};
use super::*;
use egui::{Rangef, RichText};
use std::collections::HashMap;

const WEEKDAYS: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
const WEEK_HEADER: f32 = 24.;
const DAY_HEADER: f32 = 26.;
const ITEM: f32 = 21.;
/// Where the words in a day cell start, and in an item, which lies 3 further in.
const TEXT: f32 = 10.;
const ITEM_TEXT: f32 = TEXT - 3.;

/// Something in a cell or inside another item, cut to the time that one takes.
pub(super) struct Held {
    event: EventItem,
    label: String,
}

#[derive(Clone)]
enum Recurring<'a> {
    Event(&'a EventItem),
    Bill(&'a FixedItem),
}

#[derive(Clone)]
pub(super) struct Due<'a> {
    name: String,
    detail: String,
    faded: bool,
    alert: bool,
    of: Recurring<'a>,
}

type ByDay<T> = HashMap<NaiveDate, Vec<T>>;

/// An item cut to `clip`, or nothing when it is not in there or has no dates of its own.
fn held(v: &View<'_>, p: &Placed<'_>, clip: (NaiveDateTime, NaiveDateTime)) -> Option<Held> {
    let range = &p.task.range;
    let (a, b) = (p.home.start, p.home.end);
    let mut event = plain_event(v, p);
    if range.start_time.is_some() {
        let at = |day: NaiveDate, minute: u32| midnight(day) + Duration::minutes(minute.into());
        event.start = at(a, range.first_minute());
        let until = if range.overnight() {
            b + Duration::days(1)
        } else {
            b
        };
        event.end = range
            .last_minute()
            .map_or(event.start, |m| at(until, m))
            .max(event.start);
        event.all_day = false;
        event.fuzzy_slot = super::place::fuzzy(&p.task.extra);
    }
    let inside = if event.all_day {
        event.start < clip.1 && event.end > clip.0
    } else {
        (clip.0..clip.1).contains(&event.start)
    };
    if !inside {
        return None;
    }
    // A week can straddle the boundary. Its label also belongs to the displayed month.
    if event.all_day && v.page == Page::Month {
        let (start, end) = data::interval(Page::Month, v.date);
        event.start = event.start.max(start);
        event.end = event.end.min(end);
    }
    let label = week::step_label(
        &event,
        (clip.0.date(), (clip.1 - Duration::seconds(1)).date()),
    );
    if event.all_day {
        event.start = event.start.max(clip.0);
        event.end = event.end.min(clip.1);
    }
    Some(Held { event, label })
}

fn in_order(list: &mut [Held]) {
    list.sort_by_key(|h| {
        (
            !h.event.all_day,
            h.event.start,
            std::cmp::Reverse(h.event.end),
        )
    });
}

/// The first and last dates stored for a calendar unit bound it; they do not
/// schedule a daily activity. Its dated children can still appear here.
fn entries(v: &View<'_>, placed: &[Placed<'_>], first: NaiveDate, end: NaiveDate) -> ByDay<Held> {
    let mut out: ByDay<Held> = HashMap::new();
    for p in placed {
        if !p.home.overlaps(first, end)
            || p.task.range.grain == Grain::Month
            || (p.home.page == Page::Month && !p.task.children.is_empty())
            || p.home.page == Page::Year
            || p.task.range.via_week
        {
            continue;
        }
        let start = p.home.start.max(first);
        let stop = (p.home.end + Duration::days(1)).min(end);
        for date in start.iter_days().take_while(|date| *date < stop) {
            let day = midnight(date);
            if let Some(item) = held(v, p, (day, day + Duration::days(1))) {
                out.entry(date).or_default().push(item);
            }
        }
    }
    for e in v.events {
        let date = e.start.date();
        if matches!(e.source, Source::Schedule(..))
            && e.repeat != Some(ScheduleSpan::Month)
            && !e.is_prep
            && (!e.sleep || e.repeat.is_none())
            && (first..end).contains(&date)
        {
            out.entry(date).or_default().push(Held {
                event: e.clone(),
                label: week::step_label(e, (date, date)),
            });
        }
    }
    for (date, list) in &mut out {
        list.sort_by_key(|h| {
            let range = task_id(&h.event)
                .and_then(|id| v.snap.task(id))
                .map(|t| &t.range);
            (
                h.event.repeat.is_some(),
                range.is_some_and(|r| r.start != r.end),
                range.is_some_and(|r| r.start != Some(*date)),
                h.event.start,
            )
        });
    }
    out
}

/// The level right below an item, in the stretch of time it is shown for.
pub(super) fn below(v: &View<'_>, placed: &[Placed<'_>], event: &EventItem) -> Vec<Held> {
    let Some(task) = task_id(event)
        .and_then(|id| v.snap.task(id))
        .filter(|t| !t.children.is_empty())
    else {
        return Vec::new();
    };
    let clip = if event.all_day {
        (event.start, event.end)
    } else {
        // Steps of something with set times are told by the clock alone.
        let day = midnight(event.start.date());
        (day, day + Duration::days(1))
    };
    // An item crossing New Year may have children on either side of the boundary.
    let clip = if v.page == Page::Year {
        let (first, end) = data::interval(Page::Year, v.date);
        (clip.0.max(first), clip.1.min(end))
    } else {
        clip
    };
    let mut list: Vec<Held> = placed
        .iter()
        .filter(|p| task.children.iter().any(|c| c.id == p.task.id))
        .filter_map(|p| held(v, p, clip))
        .collect();
    in_order(&mut list);
    list
}

/// An opened list, with whatever is opened inside it.
pub(super) fn unfold(
    v: &View<'_>,
    placed: &[Placed<'_>],
    list: &[Held],
    depth: usize,
    opened: &[String],
    out: &mut Vec<Step>,
) {
    for h in list {
        let steps = below(v, placed, &h.event);
        let open = task_id(&h.event).is_some_and(|id| opened.iter().any(|o| o == id));
        out.push(Step {
            event: h.event.clone(),
            label: h.label.clone(),
            depth,
            holds: steps.len(),
            open,
        });
        if open {
            unfold(v, placed, &steps, depth + 1, opened, out);
        }
    }
}

fn bill_due<'a>(v: &View<'_>, bill: &'a FixedItem, due: NaiveDate) -> Due<'a> {
    let paid = bill.is_paid(due);
    Due {
        name: bill.name.clone(),
        detail: yuan(bill.amount_fen),
        faded: paid,
        alert: !paid && due < v.now.date(),
        of: Recurring::Bill(bill),
    }
}

/// What recurs monthly: schedules and fixed expenses.
fn dues<'a>(v: &View<'a>, month: NaiveDate) -> ByDay<(usize, Due<'a>)> {
    let mut out = HashMap::<_, Vec<_>>::new();
    for bill in v.snap.fixed_items.iter().filter_map(Stored::parsed) {
        let cat = super::place::bill_category(v.cats, bill);
        let due = bill.due_date(month);
        out.entry(due)
            .or_default()
            .push((cat, bill_due(v, bill, due)));
    }
    for e in v.events {
        if e.repeat == Some(ScheduleSpan::Month)
            && !e.is_prep
            && e.start.date().with_day(1) == Some(month)
        {
            out.entry(e.start.date()).or_default().push((
                e.cat_idx,
                Due {
                    name: e.title.clone(),
                    detail: String::new(),
                    faded: matches!(week::tone(e, v.now), Tone::Past),
                    alert: false,
                    of: Recurring::Event(e),
                },
            ));
        }
    }
    out
}

pub(super) fn yuan(fen: i64) -> String {
    if fen % 100 == 0 {
        format!("¥{}", fen / 100)
    } else {
        format!("¥{}.{:02}", fen / 100, fen % 100)
    }
}

pub(super) fn plain_event(v: &View<'_>, p: &Placed<'_>) -> EventItem {
    let (a, b) = (p.home.start, p.home.end);
    EventItem {
        source: Source::Task(p.task.id.clone()),
        title: p.task.title.clone(),
        cat: v.cats[p.cat].legacy(),
        cat_idx: p.cat,
        sub_label: None,
        color: None,
        pattern: None,
        fuzzy_slot: None,
        pomo_minutes: None,
        is_prep: false,
        start: midnight(a),
        end: midnight(b) + Duration::days(1),
        all_day: true,
        point: false,
        done: p.task.completed,
        sleep: false,
        repeat: None,
    }
}

/// Finished and all of the smallest steps under an item.
fn steps(task: &Task) -> (usize, usize) {
    if task.children.is_empty() {
        return (usize::from(task.completed), 1);
    }
    task.children
        .iter()
        .map(steps)
        .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
}

pub(super) fn meta(v: &View<'_>, event: &EventItem) -> String {
    let task = task_id(event).and_then(|id| v.snap.task(id));
    let last = (event.end - Duration::seconds(1)).date();
    let n = week::days(event);
    let mut label = match task {
        Some(t) if t.range.grain == Grain::Month => t.range.label(),
        _ => format!(
            "{}–{} · {n} 天",
            event.start.format("%m.%d"),
            last.format("%m.%d")
        ),
    };
    if let Some(t) = task.filter(|t| !t.children.is_empty()) {
        let (done, all) = steps(t);
        label += &format!(" · 完成 {done}/{all}");
    } else if event.start <= v.now && event.end > v.now && n > 1 {
        label = format!(
            "{}–{} · 第 {} / {n} 天",
            event.start.format("%m.%d"),
            last.format("%m.%d"),
            (v.now.date() - event.start.date()).num_days() + 1
        );
    }
    label
}

/// How the words on a range are drawn: in one colour up to today, in another beyond.
pub(super) struct Ground {
    pub ink: Color32,
    /// The part from today on, and the colour that reads on it.
    pub ahead: Option<(Rect, Color32)>,
}
impl Ground {
    /// Runs `words` for each part, clipped to it.
    pub fn words(&self, ui: &Ui, r: Rect, words: impl Fn(&egui::Painter, Color32)) {
        let Some((ahead, on)) = self.ahead else {
            return words(ui.painter(), self.ink);
        };
        let view = ui.clip_rect();
        let back = Rect::from_min_max(r.min, pos2(ahead.left(), r.bottom()));
        words(&ui.painter().with_clip_rect(back.intersect(view)), self.ink);
        words(&ui.painter().with_clip_rect(ahead.intersect(view)), on);
    }
    /// The colour at the right end, where the button is.
    pub fn end(&self) -> Color32 {
        self.ahead.map_or(self.ink, |(_, on)| on)
    }
}

/// The shape of a range across time. What is behind today is a light tint, what lies ahead is
/// solid with the moving dots, so the seam shows how far it has come. `labels` stay clear.
pub(super) fn ground(
    ui: &Ui,
    v: &View<'_>,
    r: Rect,
    event: &EventItem,
    now_x: f32,
    round: u8,
    labels: &[Rect],
) -> Ground {
    let t = v.theme;
    let color = v.card_color(event);
    let painter = ui.painter();
    let view = ui.clip_rect();
    let tint = |k: f32| t.panel.lerp_to_gamma(color, k);
    match week::tone(event, v.now) {
        Tone::Past => {
            painter.rect_filled(r, round, style::shade(t, color));
            Ground {
                ink: style::shade_ink(t),
                ahead: None,
            }
        }
        Tone::Future => {
            let inset = if round < 8 { 3. } else { 5. };
            painter.rect_filled(r, round, tint(if t.dark { 0.20 } else { 0.13 }));
            painter.rect_filled(
                Rect::from_min_size(
                    r.left_top() + vec2(1., inset),
                    vec2(3., r.height() - 2. * inset),
                ),
                2,
                color,
            );
            Ground {
                ink: t.ink,
                ahead: None,
            }
        }
        Tone::Now => {
            let on = week::on_color(color);
            painter.rect_filled(r, round, tint(if t.dark { 0.42 } else { 0.34 }));
            let seam = now_x.clamp(r.left(), r.right());
            let ahead = Rect::from_min_max(pos2(seam, r.top()), r.max);
            let left = if seam > r.left() + 8. { 0 } else { round };
            let corners = egui::CornerRadius {
                nw: left,
                sw: left,
                ne: round,
                se: round,
            };
            painter.rect_filled(ahead, corners, color);
            super::waves::paint_field(
                ui,
                ahead.shrink(3.),
                Rect::from_min_max(
                    pos2(r.left().max(view.left() - 40.), r.top()),
                    pos2(r.right().min(view.right() + 40.), r.bottom()),
                ),
                on,
                super::waves::FieldPattern {
                    pattern: 0,
                    active: true,
                    reduced: v.reduced,
                    seed: super::waves::seed_of(task_id(event).unwrap_or(&event.title)),
                    center: Vec2::splat(0.5),
                    labels,
                },
            );
            painter.rect_filled(ahead, corners, color.gamma_multiply(0.63));
            let front = painter.with_clip_rect(ahead.shrink2(vec2(0., 2.5)).intersect(view));
            for l in labels {
                if l.right() > ahead.left() {
                    style::veil(&front, *l, color);
                }
            }
            Ground {
                ink: t.ink,
                ahead: Some((ahead, on)),
            }
        }
    }
}

/// What waits on this page for a finer date: items of the timeline, and things written down
/// on their own. Only the day and year views carry earlier pending schedules forward.
pub(super) fn waiting(
    v: &View<'_>,
    placed: &[Placed<'_>],
    (first, end): (NaiveDate, NaiveDate),
    late: &'static str,
) -> Vec<Waiting> {
    let today = v.now.date();
    let mut out: Vec<Waiting> = placed
        .iter()
        .filter(|p| p.home.page == v.page && !p.task.completed)
        .filter(|p| p.home.pending && p.home.overlaps(first, end))
        .map(|p| Waiting {
            key: Source::Task(p.task.id.clone()),
            title: p.task.title.clone(),
            cat: p.cat,
            late: "",
        })
        .collect();
    for (s, cat) in super::place::pending_schedules(v.snap, v.cats) {
        let start = s.start.date();
        let old = !late.is_empty() && start < first && first <= today && today < end;
        if super::place::pending_page(s) == v.page && (old || (first..end).contains(&start)) {
            out.push(Waiting {
                key: Source::Schedule(s.id.clone(), start),
                title: s.title.clone(),
                cat,
                late: if old { late } else { "" },
            });
        }
    }
    out.sort_by_key(|w| w.cat);
    out
}

pub(super) fn show(ui: &mut Ui, v: &View<'_>, counts: &mut ring::Counts) -> Option<Action> {
    let t = v.theme;
    let mut action = None;
    let area = ui.available_rect_before_wrap();
    let (first, end) = data::interval(Page::Month, v.date);
    let (first, end) = (first.date(), end.date());
    let lead = first.weekday().num_days_from_monday() as usize;
    let count = (end - first).num_days() as usize;
    let weeks = (lead + count).div_ceil(7);
    let placed = super::place::all(v.snap, v.cats);
    let waiting = waiting(v, &[], (first, end), "");
    let plans: Vec<_> = placed
        .iter()
        .filter(|p| p.home.page == Page::Month && p.home.overlaps(first, end))
        .filter(|p| p.task.range.grain == Grain::Month)
        .filter(|p| {
            p.task.children.is_empty()
                || p.task.children.iter().any(|c| c.range.grain == Grain::None)
        })
        .collect();
    let entries = entries(v, &placed, first, end);
    let dues = dues(v, first);

    // Walk the complete cells in date order, independent of window size and popup state.
    // A range appears in several cells. A recurring schedule has distinct occurrences.
    let mut seen = std::collections::HashSet::new();
    for date in first.iter_days().take(count) {
        for h in entries.get(&date).into_iter().flatten() {
            let event = &h.event;
            if let Some(id) = task_id(event)
                && !seen.insert(id)
            {
                continue;
            }
            counts.event(event);
        }
        for (cat, due) in dues.get(&date).into_iter().flatten() {
            match due.of {
                Recurring::Bill(bill) => counts.add(*cat, &bill.name, bill.is_paid(date)),
                Recurring::Event(e) => counts.event(e),
            }
        }
    }
    for p in &plans {
        counts.add(p.cat, &p.task.title, p.task.completed);
    }
    counts.waiting(v, &waiting);
    for parts in &mut counts.parts {
        parts.sort_by_key(|item| std::cmp::Reverse(item.occurrences));
    }

    let chips = week::tray_layout(ui, &waiting, area.width() - GUTTER - 4.);
    let tray_rows = chips.iter().map(|(_, r)| r.bottom()).fold(CHIP, f32::max);
    let tray_height = tray_rows.min(2. * (CHIP + 8.)) + 17.;
    let tray = Rect::from_min_max(pos2(area.left(), area.bottom() - tray_height), area.max);
    let plans_height = if plans.is_empty() { 0. } else { 36. };
    let grid = Rect::from_min_max(
        // Cells are drawn 2 smaller all round, so that the outer ones end at the margins.
        pos2(area.left() - 2., area.top() + WEEK_HEADER),
        pos2(area.right() + 2., tray.top() - plans_height - 5.),
    );
    let size = vec2(grid.width() / 7., grid.height().max(0.) / weeks as f32);
    if size.y <= 0. {
        return week::show_tray(ui, v, tray, &waiting, &chips, (Page::Month, first), |_| {
            None
        });
    }
    let cell = |n: usize| {
        Rect::from_min_size(
            grid.min + vec2((n % 7) as f32 * size.x, (n / 7) as f32 * size.y),
            size,
        )
    };
    let target = |p: Pos2| {
        if !grid.contains(p) {
            return None;
        }
        let col = (((p.x - grid.left()) / size.x) as usize).min(6);
        let row = (((p.y - grid.top()) / size.y) as usize).min(weeks - 1);
        let n = row * 7 + col;
        (lead..lead + count)
            .contains(&n)
            // The grid paints its own cell highlight. The shared tray still labels the drop.
            .then(|| {
                (
                    first + Duration::days((n - lead) as i64),
                    Rangef::new(p.x, p.x),
                )
            })
    };
    let dragged_day = ui
        .ctx()
        .dragged_id()
        .and_then(|_| ui.input(|i| i.pointer.interact_pos()))
        .and_then(target)
        .map(|(date, _)| date);
    for (i, name) in WEEKDAYS.iter().enumerate() {
        text(
            ui,
            pos2(cell(i).left() + 2. + TEXT, area.top() + WEEK_HEADER / 2.),
            Align2::LEFT_CENTER,
            *name,
            12.,
            t.muted,
        );
    }
    for n in 0..weeks * 7 {
        let r = cell(n).shrink(2.);
        if (lead..lead + count).contains(&n) {
            let date = first + Duration::days((n - lead) as i64);
            let held = entries.get(&date).map_or(&[][..], Vec::as_slice);
            let due = dues.get(&date).map_or(&[][..], Vec::as_slice);
            action = show_day(ui, v, r, date, held, due, dragged_day == Some(date)).or(action);
        } else {
            ui.painter()
                .rect_filled(r, 7, t.paper.lerp_to_gamma(t.panel, 0.4));
        }
    }
    if !plans.is_empty() {
        let plan_area = Rect::from_min_max(
            pos2(area.left(), tray.top() - plans_height),
            pos2(area.right(), tray.top()),
        );
        let mut strip = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("month-plans")
                .max_rect(plan_area),
        );
        strip.set_clip_rect(ui.clip_rect().intersect(plan_area));
        strip.horizontal(|ui| {
            ui.label(RichText::new("仅定月份").size(12.).color(t.muted));
            egui::ScrollArea::horizontal()
                .max_height(plans_height)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for p in plans {
                            let task = p.task;
                            let key = Source::Task(task.id.clone());
                            let color = v.source_color(&key, p.cat);
                            let can_place = p.home.pending && !task.completed;
                            let (r, response) = ui.allocate_exact_size(
                                vec2(160., 28.),
                                if can_place {
                                    Sense::click_and_drag()
                                } else {
                                    Sense::click()
                                },
                            );
                            let response = response.on_hover_cursor(if can_place {
                                egui::CursorIcon::Grab
                            } else {
                                egui::CursorIcon::PointingHand
                            });
                            let fill = if task.completed {
                                style::shade(t, color)
                            } else {
                                t.panel.lerp_to_gamma(
                                    color,
                                    if response.hovered() { 0.25 } else { 0.14 },
                                )
                            };
                            ui.painter().rect_filled(r, 6, fill);
                            line(
                                ui,
                                r.min + vec2(8., 5.),
                                r.width() - 16.,
                                &task.title,
                                bold(13.),
                                t.ink,
                            );
                            if can_place {
                                let response = response.on_hover_text("拖到某一天，或点开选择");
                                action = week::place_item(
                                    ui,
                                    t,
                                    &response,
                                    (&key, &task.title, color),
                                    (Page::Month, first),
                                    tray,
                                    target,
                                )
                                .or(action.take());
                            } else if response.clicked() {
                                action = Some(Action::Edit(key));
                            }
                        }
                    });
                });
        });
    }

    week::show_tray(ui, v, tray, &waiting, &chips, (Page::Month, first), target).or(action)
}

fn show_day(
    ui: &mut Ui,
    v: &View<'_>,
    r: Rect,
    date: NaiveDate,
    held: &[Held],
    due: &[(usize, Due<'_>)],
    drop_target: bool,
) -> Option<Action> {
    let t = v.theme;
    let rest = v.is_rest_day(date);
    let today = date == v.now.date();
    let selected = date == v.date;
    let heading = Rect::from_min_max(
        r.min,
        pos2(r.right(), (r.top() + DAY_HEADER).min(r.bottom())),
    );
    let open = ui
        .interact(heading, ui.id().with(("month-date", date)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let label = format!(
        "{}月{}日 {}",
        date.month(),
        date.day(),
        WEEKDAYS[date.weekday().num_days_from_monday() as usize]
    );
    open.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &label)
    });
    let open = open.on_hover_text(label);
    let fill = if selected || drop_target {
        t.panel
            .lerp_to_gamma(t.today, if t.dark { 0.23 } else { 0.13 })
    } else if open.hovered() {
        t.panel.lerp_to_gamma(t.ink, 0.08)
    } else if rest {
        t.panel.lerp_to_gamma(widgets::danger_color(t), 0.045)
    } else {
        t.panel
    };
    ui.painter().rect(
        r,
        7,
        fill,
        if today || drop_target {
            Stroke::new(1.5_f32, t.today)
        } else {
            Stroke::new(1_f32, t.hair)
        },
        StrokeKind::Inside,
    );
    let ink = if rest {
        widgets::danger_color(t)
    } else {
        t.ink
    };
    ui.painter().text(
        heading.left_center() + vec2(TEXT, 0.),
        Align2::LEFT_CENTER,
        date.day(),
        bold(14.),
        ink,
    );
    if today && r.width() >= 72. && r.height() >= DAY_HEADER + ITEM + 3. {
        text(
            ui,
            heading.right_center() - vec2(7., 0.),
            Align2::RIGHT_CENTER,
            "今天",
            12.,
            t.ink,
        );
    } else if today && r.height() >= DAY_HEADER + ITEM + 3. {
        ui.painter()
            .circle_filled(heading.right_center() - vec2(6., 0.), 2., t.today);
    }
    let mut action = open.clicked().then_some(Action::Go(Page::Day, date));

    let total = due.len() + held.len();
    let slots = ((r.height() - DAY_HEADER - 3.) / ITEM).max(0.) as usize;
    let shown = if total > slots {
        slots.saturating_sub(1)
    } else {
        total
    };
    let item_rect = |i| {
        Rect::from_min_size(
            pos2(r.left() + 3., heading.bottom() + i as f32 * ITEM),
            vec2((r.width() - 6.).max(0.), ITEM - 2.),
        )
    };
    for (i, (cat, bill)) in due.iter().take(shown).enumerate() {
        action = show_due(
            ui,
            v,
            item_rect(i),
            bill,
            date,
            t.mono.unwrap_or_else(|| v.cat_color(*cat)),
        )
        .or(action);
    }
    for (i, h) in held
        .iter()
        .take(shown.saturating_sub(due.len()))
        .enumerate()
    {
        action = show_item(ui, v, item_rect(i + due.len()), date, &h.event).or(action);
    }
    if total > shown {
        let more = if slots == 0 {
            Rect::from_min_max(heading.right_top() - vec2(22., 0.), heading.right_bottom())
        } else {
            item_rect(shown)
        };
        let response = ui
            .interact(more, ui.id().with(("month-more", date)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let label = if slots == 0 {
            format!("+{total}")
        } else {
            format!("＋{} 项", total - shown)
        };
        let (at, align) = if slots == 0 {
            (more.center(), Align2::CENTER_CENTER)
        } else {
            (
                more.left_center() + vec2(ITEM_TEXT, 0.),
                Align2::LEFT_CENTER,
            )
        };
        text(ui, at, align, label, 12., t.muted);
        egui::Popup::from_toggle_button_response(&response)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(267.);
                ui.label(RichText::new(format!("{}月{}日", date.month(), date.day())).strong());
                egui::ScrollArea::vertical()
                    .max_height(280.)
                    .show(ui, |ui| {
                        for (cat, bill) in due {
                            let (r, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 23.),
                                Sense::hover(),
                            );
                            action = show_due(
                                ui,
                                v,
                                r,
                                bill,
                                date,
                                t.mono.unwrap_or_else(|| v.cat_color(*cat)),
                            )
                            .or(action.take());
                        }
                        for h in held {
                            let (r, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 23.),
                                Sense::hover(),
                            );
                            action = show_item(ui, v, r, date, &h.event).or(action.take());
                        }
                    });
                if matches!(action, Some(Action::Edit(_) | Action::EditBill(_))) {
                    ui.close();
                }
            });
    }
    action
}

fn show_item(ui: &Ui, v: &View<'_>, r: Rect, date: NaiveDate, event: &EventItem) -> Option<Action> {
    let t = v.theme;
    let color = v.card_color(event);
    let response = ui
        .interact(
            r,
            ui.id().with(("month-item", date, &event.source)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(&event.title);
    week::turning(ui, v, event, |event| {
        let faded = event.done || event.end <= v.now;
        let fill = if faded && !response.hovered() {
            style::shade(t, color)
        } else {
            t.panel
                .lerp_to_gamma(color, if response.hovered() { 0.28 } else { 0.14 })
        };
        ui.painter().rect_filled(r, 4, fill);
        ui.painter().rect_filled(
            Rect::from_min_size(r.min + vec2(2., 3.), vec2(2., r.height() - 6.)),
            1,
            if faded {
                style::shade_mark(t, color)
            } else {
                color
            },
        );
        let timed = !event.all_day && event.fuzzy_slot.is_none() && r.width() >= 128.;
        if timed {
            text(
                ui,
                r.right_center() - vec2(5., 0.),
                Align2::RIGHT_CENTER,
                event.start.format("%H:%M"),
                12.,
                t.muted,
            );
        }
        line(
            ui,
            r.min + vec2(ITEM_TEXT, 2.),
            r.width() - if timed { 50. } else { 10. },
            &event.title,
            FontId::proportional(12.),
            if faded { style::shade_ink(t) } else { t.ink },
        );
    });
    response
        .clicked()
        .then(|| Action::Edit(event.source.clone()))
}

/// One recurring schedule or fixed expense on its day.
pub(super) fn show_due(
    ui: &Ui,
    v: &View<'_>,
    cell: Rect,
    due: &Due<'_>,
    date: NaiveDate,
    color: Color32,
) -> Option<Action> {
    let (come, late) = match &due.of {
        Recurring::Event(e) if e.end <= v.now => (f32::from(u8::from(due.faded)), false),
        Recurring::Event(e) => (
            style::completing(ui, &e.source, due.faded, v.reduced),
            false,
        ),
        Recurring::Bill(b) => (
            style::completing(ui, ("bill", &b.id, date), due.faded, v.reduced),
            date < v.now.date(),
        ),
    };
    let ticked = style::finishing(come).0;
    style::turning(ui, come, due.faded, |faded| {
        paint_due(
            ui,
            v,
            cell,
            &Due {
                faded,
                alert: late && !faded,
                ..due.clone()
            },
            date,
            color,
            ticked,
        )
    })
}

fn paint_due(
    ui: &Ui,
    v: &View<'_>,
    cell: Rect,
    due: &Due<'_>,
    date: NaiveDate,
    color: Color32,
    ticked: f32,
) -> Option<Action> {
    let t = v.theme;
    let id = match &due.of {
        Recurring::Event(e) => ui.id().with(("due", &e.source)),
        Recurring::Bill(b) => ui.id().with(("bill", &b.id, date)),
    };
    let ink = match (due.alert, due.faded) {
        (true, _) => widgets::danger_color(t),
        (_, true) => style::shade_ink(t),
        _ => t.ink,
    };
    let compact = cell.width() < 76.;
    let r = cell;
    let response = ui
        .interact(r, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(match &due.of {
            Recurring::Bill(b) => bill_hint(b, date, v.now.date()),
            Recurring::Event(_) => "每月循环".into(),
        });
    let edge = if response.hovered() {
        t.muted
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect(
        r,
        4,
        if due.faded {
            style::shade(t, color)
        } else {
            color.gamma_multiply(0.18)
        },
        Stroke::new(1_f32, edge),
        StrokeKind::Inside,
    );
    let mut left = r.left() + if compact { 2. } else { ITEM_TEXT };
    let mut action = None;
    if let Recurring::Bill(bill) = &due.of {
        // The tick stays its own target: paying is not editing.
        let tick = Rect::from_center_size(
            pos2(left + if compact { 5. } else { 6. }, r.center().y),
            Vec2::splat(if compact { 10. } else { 12. }),
        );
        let hit = ui
            .interact(tick.expand(4.), id.with("paid"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if due.faded {
                "改为未付"
            } else {
                "标记已付"
            });
        ui.painter().rect_stroke(
            tick,
            3,
            Stroke::new(
                1_f32,
                if hit.hovered() {
                    t.ink
                } else {
                    ink.gamma_multiply(0.7)
                },
            ),
            StrokeKind::Inside,
        );
        style::tick(ui.painter(), tick, ticked, ink);
        if hit.clicked() {
            action = Some(Action::Pay(bill.id.clone(), date));
        }
        left = tick.right() + if compact { 2. } else { 5. };
    }
    let label = if compact {
        due.name
            .chars()
            .take(((r.right() - left) / 11.).floor().max(1.) as usize)
            .collect()
    } else if r.width() >= 104. && !due.detail.is_empty() {
        format!("{}  {}", due.name, due.detail)
    } else {
        due.name.clone()
    };
    line(
        ui,
        pos2(
            left,
            r.top() + (r.height() - if compact { 14. } else { 16. }) / 2.,
        ),
        r.right() - left - if compact { 0. } else { 3. },
        &label,
        FontId::proportional(if compact { 11. } else { 12. }),
        ink,
    );
    if response.clicked() && action.is_none() {
        action = Some(match &due.of {
            Recurring::Bill(bill) => Action::EditBill(bill.id.clone()),
            Recurring::Event(e) => Action::Edit(e.source.clone()),
        });
    }
    action
}

fn bill_hint(bill: &FixedItem, due: NaiveDate, today: NaiveDate) -> String {
    let state = match (due - today).num_days() {
        _ if bill.is_paid(due) => "已付".into(),
        n if n < 0 => format!("逾期 {} 天", -n),
        0 => "今天到期".into(),
        n => format!("还有 {n} 天到期"),
    };
    let mut hint = format!(
        "{} · 每月 {} 日 · {state}",
        yuan(bill.amount_fen),
        bill.due_day
    );
    if !bill.notes.is_empty() {
        hint += &format!("\n{}", bill.notes);
    }
    hint
}
