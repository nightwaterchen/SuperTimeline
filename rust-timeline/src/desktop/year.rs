//! Year page: where the year is heading, and which month to do things in.
//! The twelve months lie side by side, all equally wide, so a bar is as long as what it stands
//! for. One row per plan of the timeline shows which part of life is busy and which has been
//! still. Names are written out; only the next level down is tucked away, and opens in place
//! by planning grain, as on the month page. The dots under a month are the things in it.
//! The wheel over the names enlarges a plan, over the months it turns the year.
use super::axis::{HEAD, Motion, Names, Need};
use super::month;
use super::place::Placed;
use super::week::{self, CHIP, GUTTER, HOUR, Tone, bold, pill, task_id};
use super::*;
use egui::Rangef;

/// Height of a lane as it is, beside an enlarged plan, and in one.
const LANE: f32 = 24.;
const SMALL: f32 = 19.;
const LARGE: f32 = 42.;
const PAD: f32 = 18.;
/// A bar at least this wide shows its shape; anything shorter is a mark.
const MARK: f32 = 12.;
/// Trackpad movement that turns the year.
const TURN: f32 = 200.;
/// Let the incoming year settle before another wheel step in the same direction.
const YEAR_PAUSE: f64 = 0.45;
/// A drag that turns the year, and how far the page has gone along by then.
const PULL: f32 = 120.;
const PULLED: f32 = 0.85;

#[derive(Default)]
pub(super) struct State {
    /// Stable category id. None shows every plan, including user categories.
    pub category: Option<String>,
    open: Option<String>,
    /// What is opened inside that, outermost first.
    steps: Vec<String>,
    pub motion: Motion,
    /// The plan of each row on screen; the yearly ones at the end have none.
    plans: Vec<String>,
    /// Movement not yet worth a year, and when the last bit of it came.
    turn: f32,
    turned: Option<f64>,
    last_wheel: Option<(f64, i32)>,
    year: i32,
    /// How far a drag short of a year has moved the page, from -1 to 1.
    pub pull: f32,
}

impl State {
    pub fn includes(&self, cats: &[style::CategoryDef], i: usize) -> bool {
        self.category
            .as_ref()
            .is_none_or(|id| cats.get(i).is_some_and(|cat| &cat.id == id))
    }

    pub fn select(&mut self, category: Option<String>) {
        if self.category != category {
            self.category = category;
            self.motion = Motion::default();
            self.plans.clear();
            self.open = None;
            self.steps.clear();
        }
    }
    /// The plan a new item goes to: the enlarged one, or the first on the page.
    pub fn plan(&self) -> Option<&String> {
        self.motion
            .focus
            .and_then(|i| self.plans.get(i))
            .or(self.plans.first())
    }
}

#[derive(Clone)]
struct Item {
    event: EventItem,
    /// Marked as one of the year's key items.
    key: bool,
    /// Its time is over and it was not finished.
    missed: bool,
    yearly: bool,
    holds: usize,
}

/// Where an item lies in its row.
struct Spot {
    lane: usize,
    bar: Rangef,
    /// Room for the words, inside the bar or beside it.
    words: Rangef,
    inside: bool,
}

struct Row {
    items: Vec<(Item, Spot)>,
    lanes: usize,
    /// The opened list, and the lane it lies under.
    list: Option<(usize, Vec<week::Step>)>,
}

/// A plan's name without the year it is for, which the page says already.
fn short_name(title: &str, year: i32) -> &str {
    let (full, two) = (year.to_string(), format!("{:02}", year % 100));
    let rest = title
        .strip_prefix(full.as_str())
        .or_else(|| title.strip_prefix(two.as_str()));
    let Some(rest) = rest else {
        return title;
    };
    let name = rest.trim_start().trim_start_matches('年').trim_start();
    // Digits right after it make it another number.
    if name.is_empty() || name.len() == rest.len() {
        title
    } else {
        name
    }
}

fn item(v: &View<'_>, placed: &[Placed<'_>], p: &Placed<'_>) -> Item {
    let event = month::plain_event(v, p);
    Item {
        key: p.task.extra.get("annualFocus").and_then(|x| x.as_bool()) == Some(true),
        missed: !event.done && event.end <= v.now,
        yearly: false,
        holds: month::below(v, placed, &event).len(),
        event,
    }
}

fn last_day(e: &EventItem) -> NaiveDate {
    (e.end - Duration::seconds(1)).date().max(e.start.date())
}

fn font(item: &Item, now: NaiveDateTime) -> FontId {
    if item.key || matches!(week::tone(&item.event, now), Tone::Now) {
        bold(13.0)
    } else {
        FontId::proportional(13.0)
    }
}

pub(super) fn show(
    ui: &mut Ui,
    v: &View<'_>,
    state: &mut State,
    frame: turn::Frame,
    counts: &mut ring::Counts,
) -> Option<Action> {
    let t = v.theme;
    let today = v.now.date();
    let year = v.date.year();
    let mut action = None;
    let area = ui.available_rect_before_wrap();
    let field = Rangef::new(area.left() + GUTTER, area.right());
    let (first, end) = data::interval(Page::Year, v.date);
    let (first, end) = (first.date(), end.date());

    if ui.is_enabled()
        && ui.input(|i| i.key_pressed(egui::Key::Escape))
        && ui.memory(|m| m.focused().is_none())
    {
        // One thing at a time, the innermost first, then the enlarged plan.
        if state.steps.pop().is_none() && state.open.take().is_none() {
            state.motion.focus = None;
        }
    }
    if state.year != year {
        state.year = year;
        state.open = None;
        state.steps.clear();
    }
    let unit = field.span() / 12.;
    let shift = frame.offset * (unit * 0.65).min(44.);
    let left = field.min + shift;
    let opacity = ui.opacity();
    ui.multiply_opacity(frame.opacity);
    // Position of the start of a day, within this year.
    let x_of = |date: NaiveDate| {
        let date = date.clamp(first, end);
        let months = (date.year() - year) * 12 + date.month0() as i32;
        left + unit * (months as f32 + date.day0() as f32 / model::month_end(date).day() as f32)
    };

    // Plans with anything in this year; an item inside another shown one opens under it.
    let placed = super::place::all(v.snap, v.cats);
    let mut inside = std::collections::HashSet::new();
    let mut names = Names {
        list: Vec::new(),
        least: LANE + PAD,
    };
    let mut plans: Vec<Vec<Item>> = Vec::new();
    state.plans.clear();
    for plan in &v.snap.timelines {
        if !state.includes(v.cats, super::place::plan_category(v.cats, plan)) {
            continue;
        }
        let mut items = Vec::new();
        for p in placed.iter().filter(|p| p.plan.id == plan.id) {
            let waits = p.home.page == Page::Year && p.home.pending && !p.task.completed;
            if waits || !p.home.overlaps(first, end) || inside.contains(p.task.id.as_str()) {
                continue;
            }
            week::under(p.task, &mut inside);
            items.push(item(v, &placed, p));
        }
        if !items.is_empty() {
            let color = t.mono.unwrap_or_else(|| style::ink(&plan.color, t.scheme));
            names
                .list
                .push((short_name(&plan.title, year).to_owned(), color));
            plans.push(items);
            state.plans.push(plan.id.clone());
        }
    }
    let yearly: Vec<Item> = v
        .events
        .iter()
        .filter(|e| state.includes(v.cats, e.cat_idx))
        .filter(|e| e.repeat == Some(ScheduleSpan::Year) && !e.is_prep)
        .filter(|e| e.start.date() < end && last_day(e) >= first)
        .map(|e| Item {
            event: e.clone(),
            key: false,
            missed: false,
            yearly: true,
            holds: 0,
        })
        .collect();
    if !yearly.is_empty() {
        names.list.push(("每年".into(), t.muted));
        plans.push(yearly);
    }

    let mut full = [0_usize; 12];
    for i in plans.iter().flatten() {
        // Count the visible bars, before opening their nested steps.
        counts.event(&i.event);
        let a = i.event.start.date().max(first).month0() as usize;
        let b = last_day(&i.event).min(end - Duration::days(1)).month0() as usize;
        full[a..=b].iter_mut().for_each(|n| *n += 1);
    }

    let wide = |s: &str, font: FontId| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), font, t.ink)
            .size()
            .x
    };
    let most = if field.span() > 700. { 210. } else { 120. };
    let rows: Vec<Row> = plans
        .into_iter()
        .map(|mut items| {
            // Long ones first, so they lie together on top, then by date.
            items.sort_by_key(|i| {
                let long = (last_day(&i.event) - i.event.start.date()).num_days() > 45;
                (!long, i.event.start, std::cmp::Reverse(i.event.end))
            });
            let mut lanes: Vec<Vec<Rangef>> = Vec::new();
            let items: Vec<(Item, Spot)> = items
                .into_iter()
                .map(|i| {
                    let a = x_of(i.event.start.date());
                    let b = x_of(last_day(&i.event) + Duration::days(1));
                    let bar = Rangef::new(a + 1., (b - 2.).max(a + 9.));
                    // The last days of the year stay on the page too.
                    let over = (bar.max - left - field.span() + 1.).max(0.);
                    let bar = Rangef::new(
                        if b - a < 11. { bar.min - over } else { bar.min },
                        bar.max - over,
                    );
                    let dates = week::when(i.event.start.date(), last_day(&i.event));
                    let title = wide(&i.event.title, font(&i, v.now))
                        .max(wide(&dates, FontId::proportional(11.)));
                    let room = title.min(most)
                        + if i.missed { 44. } else { 0. }
                        + if i.holds > 0 { 44. } else { 0. }
                        + 2.;
                    let inside = room + 16. <= bar.span();
                    let words = if inside {
                        Rangef::new(bar.min + 9., bar.max - 6.)
                    } else if bar.max + 6. + room <= left + field.span() {
                        Rangef::new(bar.max + 6., bar.max + 6. + room)
                    } else {
                        // Towards the end of the year the words go before the bar. In a narrow
                        // window neither side may hold them: cut short on the wider one.
                        let (before, after) =
                            (bar.min - 6. - left, left + field.span() - bar.max - 6.);
                        if before >= room.min(after) {
                            Rangef::new((bar.min - 6. - room).max(left), bar.min - 6.)
                        } else {
                            Rangef::new(bar.max + 6., left + field.span())
                        }
                    };
                    let all = Rangef::new(bar.min.min(words.min) - 5., bar.max.max(words.max) + 5.);
                    let free =
                        |l: &Vec<Rangef>| l.iter().all(|o| all.min >= o.max || all.max <= o.min);
                    let lane = lanes.iter().position(free).unwrap_or_else(|| {
                        lanes.push(Vec::new());
                        lanes.len() - 1
                    });
                    lanes[lane].push(all);
                    (
                        i,
                        Spot {
                            lane,
                            bar,
                            words,
                            inside,
                        },
                    )
                })
                .collect();
            let open = items
                .iter()
                .find(|(i, _)| i.holds > 0 && task_id(&i.event) == state.open.as_deref());
            let list = open.filter(|_| state.open.is_some()).map(|(i, spot)| {
                let mut out = Vec::new();
                month::unfold(
                    v,
                    &placed,
                    &month::below(v, &placed, &i.event),
                    0,
                    &state.steps,
                    &mut out,
                );
                (spot.lane, out)
            });
            Row {
                items,
                lanes: lanes.len(),
                list,
            }
        })
        .collect();

    let mut waiting = month::waiting(v, &placed, (first, end), "去年留下");
    waiting.retain(|item| state.includes(v.cats, item.cat));
    counts.waiting(v, &waiting);
    let chips = week::tray_layout(ui, &waiting, area.width() - GUTTER - 4.);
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
    let months_rect = Rect::from_x_y_ranges(field, Rangef::new(area.top(), tray.top()));
    let month_at = |x: f32| (((x - left) / unit) as i32).clamp(0, 11) as u32;

    action = head(ui, v, months_rect, left, &full).or(action);

    let need: Vec<Need> = rows
        .iter()
        .map(|r| {
            let tall = |lane: f32| r.lanes as f32 * lane + PAD;
            Need {
                plain: tall(LANE),
                small: tall(SMALL),
                large: tall(LARGE),
            }
        })
        .collect();
    let opened: Vec<f32> = rows
        .iter()
        .map(|r| {
            r.list
                .as_ref()
                .map_or(0., |(_, l)| l.len() as f32 * HOUR + 6.)
        })
        .collect();
    let levels = state.motion.rows(ui, v, &names, &need, &opened, body);

    // The empty parts: a click enlarges the plan there, the wheel or a drag turns the year.
    let blank = ui.interact(
        months_rect.intersect(body),
        ui.id().with("months"),
        Sense::click_and_drag(),
    );
    if let Some(p) = blank.interact_pointer_pos().filter(|_| blank.clicked()) {
        let row = levels.iter().position(|r| r.y.contains(p.y));
        state.motion.focus = row.filter(|_| state.motion.focus != row);
    }
    let step = turn(ui, state, &blank, months_rect);
    if step.is_none() && state.pull != 0. && (!blank.dragged() || state.turn.is_infinite()) {
        // Let go too early: the page goes back.
        state.pull *= (-ui.input(|i| i.stable_dt).min(0.05) * 14.).exp();
        if state.pull.abs() < 0.05 {
            state.pull = 0.;
        }
        ui.ctx().request_repaint();
    }
    if let Some(step) = step
        && let Some(date) = NaiveDate::from_ymd_opt(frame.target.year() + step, 1, 1)
            .filter(|d| (2..9999).contains(&d.year()))
    {
        action = Some(Action::Go(
            Page::Year,
            if date.year() == today.year() {
                today
            } else {
                date
            },
        ));
    }
    if rows.is_empty() {
        text(
            ui,
            pos2(field.center() + shift, body.center().y),
            Align2::CENTER_CENTER,
            if state.category.is_some() {
                "这个类别今年还没有安排"
            } else {
                "这一年还没有安排"
            },
            14.,
            t.muted,
        );
    }

    let now_x = if today < first {
        f32::NEG_INFINITY
    } else {
        x_of(today)
    };
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("year-rows").max_rect(body));
    child.set_clip_rect(ui.clip_rect().intersect(body).intersect(months_rect));
    {
        let ui = &child;
        for (row, level) in rows.iter().zip(&levels) {
            let extra = row
                .list
                .as_ref()
                .map_or(0., |(_, l)| l.len() as f32 * HOUR + 6.);
            let fit = ((level.y.span() - PAD - extra) / row.lanes as f32).clamp(LANE, LARGE);
            let lane = LANE + (SMALL - LANE) * level.small + (fit - LANE) * level.large;
            let top_of = |i: usize| {
                let below = row.list.as_ref().is_some_and(|(open, _)| i > *open);
                level.y.min + PAD / 2. + i as f32 * lane + if below { extra } else { 0. }
            };
            for (item, spot) in &row.items {
                let r = Rect::from_x_y_ranges(
                    spot.bar,
                    Rangef::new(top_of(spot.lane), top_of(spot.lane) + lane - 5.),
                );
                if !r.intersects(ui.clip_rect())
                    && !row.list.as_ref().is_some_and(|(l, _)| *l == spot.lane)
                {
                    continue;
                }
                let open =
                    task_id(&item.event).is_some() && task_id(&item.event) == state.open.as_deref();
                let (toggled, clicked) = show_item(ui, v, item, spot, r, now_x, open);
                if toggled {
                    state.steps.clear();
                    state.open = if open {
                        None
                    } else {
                        task_id(&item.event).map(str::to_owned)
                    };
                    if state.motion.focus.is_some() {
                        state.motion.focus = levels.iter().position(|l| l.y.min == level.y.min);
                    }
                } else if clicked {
                    action = Some(Action::Edit(item.event.source.clone()));
                }
                if let Some((_, list)) = row.list.as_ref().filter(|_| open) {
                    let x = Rangef::new(r.left().min(spot.words.min) - 4., r.right());
                    action = week::show_hours(ui, v, list, &mut state.steps, x, r.bottom() + 6.)
                        .or(action);
                }
            }
        }
    }

    ui.set_opacity(opacity);
    let target = |p: Pos2| {
        (months_rect.contains(p)).then(|| {
            let n = month_at(p.x);
            let x = left + unit * n as f32;
            (first.with_month(n + 1).unwrap(), Rangef::new(x, x + unit))
        })
    };
    week::show_tray(ui, v, tray, &waiting, &chips, (Page::Year, first), target).or(action)
}

/// Steps the year by the wheel, a drag or the left and right keys.
fn turn(ui: &Ui, state: &mut State, blank: &egui::Response, months: Rect) -> Option<i32> {
    if !ui.is_enabled() {
        return None;
    }
    if ui.memory(|m| m.focused().is_none()) {
        let pressed = |key| ui.input(|i| i.key_pressed(key));
        let step =
            i32::from(pressed(egui::Key::ArrowRight)) - i32::from(pressed(egui::Key::ArrowLeft));
        if step != 0 {
            return Some(step);
        }
    }
    let time = ui.input(|i| i.time);
    if blank.drag_started() {
        state.turned = None;
        state.turn = 0.;
    }
    let over = ui
        .input(|i| i.pointer.latest_pos())
        .is_some_and(|p| months.contains(p));
    let mut notches = 0.;
    let mut glide = if blank.dragged() {
        blank.drag_delta().x
    } else {
        0.
    };
    if over {
        for e in ui.input(|i| i.events.clone()) {
            if let egui::Event::MouseWheel { unit, delta, .. } = e {
                let by = if delta.x.abs() > delta.y.abs() {
                    delta.x
                } else {
                    delta.y
                };
                if unit == egui::MouseWheelUnit::Point {
                    glide += by
                } else {
                    notches += by
                }
            }
        }
    }
    let step = if notches != 0. {
        -notches.signum() as i32
    } else {
        // There may be no idle frame between two swipes.
        if !blank.dragged() && state.turned.is_some_and(|at| time - at > 0.2) {
            state.turned = None;
            state.turn = 0.;
        }
        if glide == 0. {
            return None;
        }
        // One swipe turns one year, however long it glides on.
        state.turned = Some(time);
        if state.turn.is_infinite() {
            return None;
        }
        state.turn += glide;
        let far = if blank.dragged() { PULL } else { TURN };
        if blank.dragged() {
            // The square root makes the page move evenly with the hand.
            state.pull = state.turn.signum() * PULLED * (state.turn.abs() / far).min(1.).sqrt();
        }
        if state.turn.abs() < far {
            return None;
        }
        let step = -state.turn.signum() as i32;
        state.turn = f32::INFINITY;
        step
    };
    if !blank.dragged() {
        // Drop extra ticks without postponing the next turn or delaying a reversal.
        if state
            .last_wheel
            .is_some_and(|(at, dir)| dir == step && time - at < YEAR_PAUSE)
        {
            return None;
        }
        state.last_wheel = Some((time, step));
    }
    Some(step)
}

/// The months above the rows, how full each one is, and the band of the current one.
fn head(ui: &Ui, v: &View<'_>, area: Rect, left: f32, full: &[usize; 12]) -> Option<Action> {
    let t = v.theme;
    let today = v.now.date();
    let unit = area.width() / 12.;
    let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
    let mut action = None;
    for (i, n) in full.iter().enumerate() {
        let r = Rect::from_min_size(pos2(left + unit * i as f32, area.top()), vec2(unit, HEAD));
        let date = v
            .date
            .with_day(1)
            .and_then(|d| d.with_month(i as u32 + 1))
            .unwrap();
        let current = (date.year(), date.month()) == (today.year(), today.month());
        let response = ui
            .interact(
                r.intersect(area),
                ui.id().with(("month", i)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{n} 件，打开这个月"));
        if current {
            let color = if t.dark {
                Color32::WHITE.gamma_multiply(0.07)
            } else {
                t.today.gamma_multiply(0.14)
            };
            painter.rect_filled(
                Rect::from_x_y_ranges(r.x_range(), Rangef::new(r.bottom(), area.bottom())),
                0,
                color,
            );
        }
        let name = if unit > 34. {
            format!("{}月", i + 1)
        } else {
            (i + 1).to_string()
        };
        let color = match (current, *n) {
            (true, _) => Color32::from_rgb(21, 41, 74),
            (_, 0) => t.muted,
            _ => t.ink,
        };
        let galley = painter.layout_no_wrap(
            name,
            if current {
                bold(14.)
            } else {
                FontId::proportional(14.)
            },
            color,
        );
        let word = Rect::from_center_size(pos2(r.center().x, r.top() + 15.), galley.size());
        if current || response.hovered() {
            painter.rect_filled(
                word.expand2(vec2(8., 3.)),
                7,
                if current { t.today } else { t.hair },
            );
        }
        painter.galley(word.min, galley, color);
        // One dot for each thing, so a busy month stands out by counting alone.
        let step = ((unit - 10.) / (*n).max(1) as f32).min(6.5);
        for k in 0..*n {
            let x = r.center().x + (k as f32 - (*n as f32 - 1.) / 2.) * step;
            painter.circle_filled(
                pos2(x, r.bottom() - 10.),
                (step * 0.34).clamp(0.8, 2.1),
                t.muted,
            );
        }
        if response.clicked() {
            action = Some(Action::Go(Page::Month, if current { today } else { date }));
        }
    }
    ui.painter().hline(
        Rangef::new(area.left() - GUTTER, area.right()),
        area.top() + HEAD,
        Stroke::new(1_f32, t.hair),
    );
    action
}

/// Draws an item and returns whether its button, and whether the item itself, was clicked.
fn show_item(
    ui: &Ui,
    v: &View<'_>,
    item: &Item,
    spot: &Spot,
    r: Rect,
    now_x: f32,
    open: bool,
) -> (bool, bool) {
    week::turning(ui, v, &item.event, |event| {
        let missed = item.missed && !event.done;
        paint_item(
            ui,
            v,
            &Item {
                event: event.clone(),
                missed,
                ..item.clone()
            },
            spot,
            r,
            now_x,
            open,
        )
    })
}

fn paint_item(
    ui: &Ui,
    v: &View<'_>,
    item: &Item,
    spot: &Spot,
    r: Rect,
    now_x: f32,
    open: bool,
) -> (bool, bool) {
    let t = v.theme;
    let e = &item.event;
    let past = matches!(week::tone(e, v.now), Tone::Past);
    let id = ui.id().with(("year-item", &e.source));
    let whole = Rect::from_x_y_ranges(
        Rangef::new(r.left().min(spot.words.min), r.right().max(spot.words.max)),
        r.y_range(),
    );
    let mut hint = format!(
        "{}\n{}",
        e.title,
        if item.yearly {
            "每年循环".into()
        } else {
            month::meta(v, e)
        }
    );
    if item.key {
        hint += "\n年度重点";
    }
    let response = ui
        .interact(whole, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(hint);
    if (response.hovered() || open) && !spot.inside {
        ui.painter()
            .rect_filled(whole.expand2(vec2(4., 1.)), 6, t.hair);
    }

    // Enlarged ones say when they are on a second line.
    let two = r.height() >= 28.;
    let title_font = font(item, v.now);
    let high = ui
        .painter()
        .layout_no_wrap(e.title.clone(), title_font.clone(), t.ink)
        .size()
        .y;
    let title_y =
        r.center().y - if two { high - 1. } else { high / 2. } + week::settle(ui, &title_font);
    let dates = week::when(e.start.date(), last_day(e));
    let button = if item.holds > 0 { 44. } else { 0. };
    let note = if item.missed { 44. } else { 0. };
    let width = spot.words.span() - button - note;
    let measure = |s: &str, font: FontId| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), font, t.ink)
            .size()
            .x
            .min(width)
    };
    let title_rect = Rect::from_min_size(
        pos2(spot.words.min, title_y),
        vec2(measure(&e.title, title_font.clone()), high),
    );
    let dates_rect = Rect::from_min_size(
        pos2(spot.words.min, title_y + high - 2.),
        vec2(measure(&dates, FontId::proportional(11.)), 14.),
    );
    let lines = if two { 2 } else { 1 };
    let words = |painter: &egui::Painter, fg: Color32| {
        week::line_on(
            ui,
            painter,
            title_rect.min,
            width + 1.,
            &e.title,
            title_font.clone(),
            fg,
        );
        if two {
            let small = FontId::proportional(11.);
            let fg = if past { fg } else { fg.gamma_multiply(0.76) };
            week::line_on(ui, painter, dates_rect.min, width + 1., &dates, small, fg);
        }
    };
    let ink = if spot.inside {
        let ground = month::ground(ui, v, r, e, now_x, 6, &[title_rect, dates_rect][..lines]);
        ground.words(ui, r, words);
        if response.hovered() || open {
            let edge = Stroke::new(
                if open { 1.5_f32 } else { 1_f32 },
                if open { t.ink } else { t.muted },
            );
            ui.painter()
                .rect_stroke(r.expand(1.), 7, edge, StrokeKind::Outside);
        }
        ground.end()
    } else {
        if r.width() < MARK {
            // Too short for a shape of its own: a mark on its day.
            let r = Rect::from_center_size(r.center(), vec2(r.width(), r.height().min(13.)));
            let color = v.card_color(e);
            ui.painter().rect_filled(
                r,
                3,
                if past {
                    style::shade_mark(t, color)
                } else {
                    color
                },
            );
        } else {
            month::ground(ui, v, r, e, now_x, 5, &[]);
        }
        let fg = if past { style::shade_ink(t) } else { t.ink };
        words(ui.painter(), fg);
        fg
    };
    if item.missed {
        text(
            ui,
            pos2(title_rect.right() + 7., title_rect.center().y),
            Align2::LEFT_CENTER,
            "未完成",
            11.,
            widgets::danger_color(t),
        );
    }
    let mut toggled = false;
    if item.holds > 0 {
        let h = (r.height() - 3.).min(18.);
        let at = if spot.inside {
            spot.words.max - 36.
        } else {
            title_rect.right() + note + 6.
        };
        let p = Rect::from_center_size(pos2(at + 18., r.center().y), vec2(36., h));
        if spot.inside {
            week::clear(ui, v, e, r, p);
        }
        let label = format!("{} {}", item.holds, if open { "↑" } else { "↓" });
        toggled = pill(
            ui,
            p,
            id.with("steps"),
            &label,
            ink,
            ink.gamma_multiply(0.12),
        );
    }
    (toggled, response.clicked() && !toggled)
}
