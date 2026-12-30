use super::halftone::Picture;
use super::*;
use std::collections::HashMap;

const CARD_HEIGHT: f32 = 88.0;
const GAP: f32 = 14.0;
pub(super) const HEADER_HEIGHT: f32 = 60.;
/// The least width of the card a level hangs from, and so of the cards in it.
const LAYER_WIDTH: f32 = 216.;
/// The way back at the bottom, and the room it takes there.
const TRAIL_HEIGHT: f32 = 40.;
const TRAIL_ROOM: f32 = 66.;
/// The time panel of an opened card, and the gap to it.
const PANEL_WIDTH: f32 = 340.;
const PANEL_GAP: f32 = 24.;

#[derive(Default)]
pub(super) struct State {
    plan: Option<String>,
    path: Vec<String>,
    selected: Option<String>,
    locate_pending: bool,
    /// Last input of a gesture caught at today. Ignore its remaining wheel momentum.
    stopped_at_today: Option<f64>,
    /// Right of this the station's fade no longer reaches the words of a card.
    clear: f32,
    /// How strongly to mark today's date on an opened level.
    deep: f32,
    /// Days scrolled away from today, and the eased value on screen.
    day: f32,
    shown_day: f32,
    y: f32,
    layer_scroll: f32,
    browse_step: f32,
    stamp: Option<Rect>,
    /// By file or sample name; `None` for a file that could not be read.
    pictures: HashMap<String, Option<Picture>>,
    flight: Flight,
    /// The card under the pointer, which the keys act on.
    pointed: Option<String>,
    /// The card just clicked, when and where: a second click there is meant for it, though
    /// it has set off to its new place by then.
    clicked: Option<(String, f64, Pos2)>,
    /// The opened card whose time is being set, and the panel for it.
    timing: Option<String>,
    pub(super) time: Option<editor::TimePanel>,
    /// Where it lies in the field, since when, and the one before it, fading since then.
    time_at: Option<Rect>,
    time_since: f64,
    time_gone: Option<(editor::TimePanel, Rect, f64)>,
}

impl State {
    pub(super) fn locate(&mut self, snap: &Snapshot, task_id: &str) {
        if let Some(i) = snap.plan_of(task_id) {
            let mut path = Vec::new();
            model::ancestry(&snap.timelines[i].tasks, task_id, &mut path);
            path.pop();
            self.plan = Some(snap.timelines[i].id.clone());
            self.path = path.iter().map(|task| task.id.clone()).collect();
            self.selected = Some(task_id.to_owned());
            self.locate_pending = true;
            self.layer_scroll = 0.0;
            self.stopped_at_today = None;
        }
    }

    fn home(&mut self) {
        self.plan = None;
        self.selected = None;
        self.path.clear();
        self.locate_pending = false;
        self.day = 0.0;
        self.stopped_at_today = None;
        self.y = 0.0;
        self.layer_scroll = 0.0;
    }

    /// A time that could not be written is put back first, and the level stays open.
    fn held(&mut self) -> bool {
        self.time.as_mut().is_some_and(|time| time.give_up())
    }

    fn back(&mut self) {
        if self.held() || self.timing.take().is_some() {
            return;
        }
        if let Some(parent) = self.path.pop() {
            self.selected = Some(parent);
            self.layer_scroll = 0.0;
            self.stopped_at_today = None;
        } else {
            self.plan = None;
            self.selected = None;
        }
    }

    /// One click opens a level at once; a second one in the same spot, whatever has moved
    /// there meanwhile, sets the time of the card first clicked, or puts its panel away.
    fn second_click(&mut self, ui: &Ui) {
        let Some((id, since, at)) = &self.clicked else {
            return;
        };
        let wait = ui.ctx().options(|o| o.input_options.max_double_click_delay);
        let on = ui.input(|i| {
            let pressed = i.pointer.press_start_time().unwrap_or(i.time);
            i.pointer
                .latest_pos()
                .is_some_and(|p| p.distance(*at) < 8.0)
                && pressed.min(i.time) - since <= wait
        });
        if !on {
            self.clicked = None;
            return;
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(wait));
        let spot = ui
            .interact(
                Rect::from_center_size(*at, Vec2::splat(20.0)),
                ui.id().with("second-click"),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if spot.clicked() {
            let id = id.clone();
            self.clicked = None;
            if self.path.last() == Some(&id) && !self.held() {
                self.timing = if self.timing.is_some() {
                    None
                } else {
                    Some(id)
                };
            }
        }
    }

    fn focus(&mut self, plan: &Plan, task: Option<&Task>) {
        self.stopped_at_today = None;
        self.plan = Some(plan.id.clone());
        self.selected = task.map(|item| item.id.clone());
    }

    fn drill(&mut self, plan: &Plan, task: &Task) {
        if self.held() {
            return;
        }
        if let Some(index) = self.path.iter().position(|id| *id == task.id) {
            self.path.truncate(index);
        } else {
            let mut path = Vec::new();
            model::ancestry(&plan.tasks, &task.id, &mut path);
            self.path = path.iter().map(|item| item.id.clone()).collect();
        }
        self.focus(plan, Some(task));
        self.layer_scroll = 0.0;
    }
}

/// Demo cards sharing a photo also share one decoded texture.
fn sample_photo(name: &str) -> Option<&'static [u8]> {
    macro_rules! photos {
        ($($file:literal),+ $(,)?) => {
            match name {
                $($file => Some(include_bytes!(concat!("../../fixtures/photos/", $file))),)+
                _ => None,
            }
        };
    }
    photos!(
        "cma-101249.jpg",
        "cma-101257.jpg",
        "cma-101259.jpg",
        "cma-102608.jpg",
        "cma-102609.jpg",
        "cma-102611.jpg",
        "cma-103244.jpg",
        "cma-106088.jpg",
        "cma-106960.jpg",
        "cma-106961.jpg",
        "cma-106962.jpg",
        "cma-106968.jpg",
        "cma-111643.jpg",
        "cma-111647.jpg",
        "cma-111651.jpg",
        "cma-111652.jpg",
        "cma-111654.jpg",
        "cma-115405.jpg",
        "cma-118800.jpg",
        "cma-120221.jpg",
        "cma-120224.jpg",
        "cma-120225.jpg",
        "cma-120228.jpg",
        "cma-120238.jpg",
        "cma-120239.jpg",
        "cma-120286.jpg",
        "cma-121607.jpg",
        "cma-122351.jpg",
        "cma-123046.jpg",
        "cma-123364.jpg",
        "cma-125104.jpg",
        "cma-125234.jpg",
        "cma-125249.jpg",
        "cma-126086.jpg",
        "cma-126087.jpg",
        "cma-127250.jpg",
        "cma-128392.jpg",
        "cma-130391.jpg",
        "cma-134072.jpg",
        "cma-135185.jpg",
        "cma-135382.jpg",
        "cma-136510.jpg",
        "cma-136911.jpg",
        "cma-137224.jpg",
        "cma-140408.jpg",
        "cma-141639.jpg",
        "cma-142579.jpg",
        "cma-143751.jpg",
        "cma-147017.jpg",
        "cma-147930.jpg",
        "cma-149415.jpg",
        "cma-151342.jpg",
        "cma-151904.jpg",
        "cma-152317.jpg",
        "cma-152397.jpg",
        "cma-152398.jpg",
        "cma-152399.jpg",
        "cma-152400.jpg",
        "cma-152434.jpg",
        "cma-152490.jpg",
        "cma-152492.jpg",
        "cma-152493.jpg",
        "cma-152494.jpg",
        "cma-152495.jpg",
        "cma-152497.jpg",
        "cma-152501.jpg",
        "cma-152502.jpg",
        "cma-152551.jpg",
        "cma-156101.jpg",
        "cma-156533.jpg",
        "cma-156858.jpg",
        "cma-166357.jpg",
        "cma-170235.jpg",
        "cma-172815.jpg",
        "cma-172828.jpg",
        "cma-438886.jpg",
        "cma-679352.jpg",
        "cma-679353.jpg",
        "cma-92936.jpg",
        "cma-93014.jpg",
        "cma-95272.jpg",
        "cma-95356.jpg",
        "cma-95381.jpg",
        "cma-97307.jpg",
        "cma-97313.jpg",
    )
}

/// How long a card takes to its new place when a level opens or closes, how long one that
/// leaves takes to fade, and how far apart the children set off.
const FLY: f32 = 0.46;
const LEAVE: f32 = 0.24;
const STAGGER: f32 = 0.032;

/// A card as it was last painted.
#[derive(Clone)]
struct Shown {
    rect: Rect,
    opacity: f32,
    scale: f32,
    plan: String,
    dim: bool,
    vertical: bool,
}

/// Opening a level carries its card from where it was clicked to the head of the level, and
/// its children come out from under it; going back puts them in again. A change of mind
/// midway sets off from wherever the cards are.
#[derive(Default)]
struct Flight {
    place: Vec<String>,
    /// How far the whole field has moved: when this began, as last painted, and in the end.
    camera_from: Vec2,
    camera: Vec2,
    camera_to: Vec2,
    station_from: f32,
    station_shift: f32,
    frame: u64,
    /// When the last change of level was.
    since: Option<f64>,
    age: f32,
    /// Which items are done; that decides the places in a row as well.
    done: Option<u64>,
    from: HashMap<String, Shown>,
    shown: HashMap<String, Shown>,
}

/// Off quickly, settling slowly.
fn settle(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(5)
}

impl Flight {
    /// `place` is the row and the levels opened in it.
    fn begin(&mut self, ctx: &egui::Context, place: Vec<String>, done: u64, reduced: bool) {
        let frame = ctx.cumulative_frame_nr();
        let now = ctx.input(|i| i.time);
        let shown = std::mem::take(&mut self.shown);
        // Coming from another page there is nothing to set off from.
        if reduced || frame > self.frame + 1 {
            self.from.clear();
            self.since = None;
        } else if self.place != place {
            self.from = shown;
            self.camera_from = self.camera;
            self.station_from = self.station_shift;
            self.since = Some(now);
        } else if self.done.is_some_and(|before| before != done) {
            // A card is seen to be done before it makes way.
            self.from = shown;
            self.camera_from = self.camera;
            self.station_from = self.station_shift;
            self.since = Some(now + f64::from(style::DONE) * 0.5);
        }
        self.done = Some(done);
        self.place = place;
        self.frame = frame;
        self.age = self.since.map_or(f32::INFINITY, |t| (now - t) as f32);
        if self.flying() {
            ctx.request_repaint();
        } else {
            self.from.clear();
        }
    }

    fn flying(&self) -> bool {
        self.age < FLY + 6.0 * STAGGER
    }

    fn look(&mut self, camera: Vec2, station_shift: f32) -> Vec2 {
        let t = if self.flying() {
            settle(self.age / FLY)
        } else {
            1.0
        };
        self.station_shift = egui::lerp(self.station_from..=station_shift, t);
        self.camera_to = camera;
        self.camera = self.camera_from + (camera - self.camera_from) * t;
        self.camera
    }

    /// Where a card bound for `rect` is now. `parent` is the card it comes out from.
    fn pose(&self, key: &str, rect: Rect, order: usize, parent: Option<&str>) -> (Rect, f32, f32) {
        if !self.flying() {
            return (rect, 1.0, 1.0);
        }
        if let Some(from) = self.from.get(key) {
            let t = settle(self.age / FLY);
            return (
                from.rect.lerp_towards(&rect, t),
                egui::lerp(from.opacity..=1.0, t),
                egui::lerp(from.scale..=1.0, t),
            );
        }
        let t = settle((self.age - order.min(6) as f32 * STAGGER) / FLY);
        let from = parent.and_then(|id| self.from.get(id));
        // What was not there before moves with the field.
        let rect = rect.translate(self.camera - self.camera_to);
        if key.starts_with('\0') && parent.is_none() {
            return (rect, 1.0, 1.0);
        }
        let field = self.camera - self.camera_from;
        let start = from.map_or(rect, |p| {
            Rect::from_center_size(p.rect.center() + field, rect.size())
        });
        let small = if from.is_some() { 0.82 } else { 0.94 };
        (start.lerp_towards(&rect, t), t, egui::lerp(small..=1.0, t))
    }
}

/// Paints with `paint`, then shrinks the result about the middle of `rect`.
fn scaled(ui: &Ui, rect: Rect, scale: f32, paint: impl FnOnce()) {
    let next = || ui.ctx().graphics_mut(|g| g.entry(ui.layer_id()).next_idx());
    let start = next();
    paint();
    if scale < 1.0 {
        let to = egui::emath::TSTransform::from_translation(rect.center().to_vec2())
            * egui::emath::TSTransform::from_scaling(scale)
            * egui::emath::TSTransform::from_translation(-rect.center().to_vec2());
        let end = next();
        ui.ctx()
            .graphics_mut(|g| g.entry(ui.layer_id()).transform_range(start, end, to));
    }
}

/// The picture of an item, read once.
pub(super) fn picture<'a>(
    ui: &Ui,
    task: &Task,
    cache: &'a mut HashMap<String, Option<Picture>>,
) -> Option<&'a mut Picture> {
    let path = cover_path(task);
    let key = path.or_else(|| task.extra.get("demoImage")?.as_str())?;
    cache
        .entry(key.to_owned())
        .or_insert_with(|| match path {
            Some(path) => Picture::read(ui.ctx(), key, &std::fs::read(path).ok()?),
            None => Picture::read(ui.ctx(), key, sample_photo(key)?),
        })
        .as_mut()
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Tone {
    Past,
    Now,
    Future,
    Undated,
}

fn tone(task: &Task, now: NaiveDateTime) -> Tone {
    match task.range.phase(now) {
        Phase::Past => Tone::Past,
        // Finished ahead of its last day: it is behind us, not still to come.
        Phase::Now if task.completed => Tone::Past,
        Phase::Now => Tone::Now,
        Phase::Future => Tone::Future,
        Phase::Plan => Tone::Undated,
    }
}

/// A mark that changes whenever an item is completed or reopened.
fn finished(plans: &[&Plan]) -> u64 {
    fn note(tasks: &[Task], to: &mut impl std::hash::Hasher) {
        for task in tasks {
            if task.completed {
                std::hash::Hash::hash(&task.id, to);
            }
            note(&task.children, to);
        }
    }
    let mut to = std::hash::DefaultHasher::new();
    plans.iter().for_each(|plan| note(&plan.tasks, &mut to));
    std::hash::Hasher::finish(&to)
}

fn date_label(task: &Task) -> String {
    if let (true, Some(a), Some(b)) = (task.range.via_week, task.range.start, task.range.end) {
        let start = a.iso_week().week();
        let end = b.iso_week().week();
        if start == end {
            format!("第{start}周")
        } else {
            format!("第{start}—{end}周")
        }
    } else {
        task.range.label()
    }
}

pub(super) fn has_image(task: &Task) -> bool {
    cover_path(task).is_some() || task.extra.get("demoImage").is_some_and(|v| v.is_string())
}

fn cover_path(task: &Task) -> Option<&str> {
    task.extra.get("cover")?.get("path")?.as_str()
}

/// The card's own colour under the words, thinning out over the picture to their right.
pub(super) fn paint_ground(
    painter: &egui::Painter,
    r: Rect,
    corner: f32,
    words: f32,
    fill: Color32,
) {
    let id = egui::Id::new("timeline-ground");
    let ramp = painter
        .ctx()
        .data(|d| d.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let pixels = (0..64)
                .map(|i| {
                    let x = i as f32 / 63.0;
                    Color32::from_white_alpha(
                        (255.0 * (1.0 - x * x * (3.0 - 2.0 * x))).round() as u8
                    )
                })
                .collect();
            let image = egui::ColorImage::new([64, 1], pixels);
            let ramp =
                painter
                    .ctx()
                    .load_texture("timeline-ground", image, egui::TextureOptions::LINEAR);
            painter.ctx().data_mut(|d| d.insert_temp(id, ramp.clone()));
            ramp
        });
    // The texture holds its end colours beyond both edges.
    let from = words - 24.0;
    let at = |x: f32| (x - from) / 110.0;
    let uv = Rect::from_min_max(pos2(at(r.left()), 0.5), pos2(at(r.right()), 0.5));
    let fill = fill.gamma_multiply(0.56);
    painter.add(egui::epaint::RectShape::filled(r, corner, fill).with_texture(ramp.id(), uv));
}

fn card_width(ui: &Ui, task: &Task, tone: Tone, limit: f32, active_width: f32) -> f32 {
    let measure = |s: String, font| {
        ui.painter()
            .layout_no_wrap(s, font, Color32::WHITE)
            .size()
            .x
    };
    let content = measure(task.title.clone(), title_font()).max(
        measure(date_label(task), FontId::proportional(DATE_SIZE))
            + if tone == Tone::Past && !task.completed {
                73.0
            } else {
                48.0
            },
    ) + 28.0;
    let width = if tone == Tone::Now {
        active_width.max(content.min(224.0))
    } else {
        [126.0, 152.0, 182.0, 212.0, 252.0]
            .into_iter()
            .find(|&w| w >= content)
            .unwrap_or(252.0)
    };
    (width + if has_image(task) { 72.0 } else { 0.0 }).min(limit)
}

const DATE_SIZE: f32 = 13.;
fn title_font() -> FontId {
    FontId::new(16.0, egui::FontFamily::Name("bold".into()))
}
fn single_line(ui: &Ui, pos: Pos2, width: f32, s: &str, size: f32, color: Color32) {
    fitted_line(ui, pos, width, s, FontId::proportional(size), color);
}

fn fitted_line(ui: &Ui, pos: Pos2, width: f32, s: &str, font: FontId, color: Color32) {
    if width <= 0.0 {
        return;
    }
    let mut job = egui::text::LayoutJob::simple(s.to_owned(), font, color, width);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(pos, galley, color);
}

fn button(
    ui: &Ui,
    r: Rect,
    id: impl std::hash::Hash,
    title: &str,
    t: Theme,
    primary: bool,
) -> egui::Response {
    let response = ui
        .interact(r, ui.id().with(id), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let fill = if primary {
        t.ink
    } else if response.hovered() {
        t.panel
    } else {
        t.paper
    };
    let border = if response.has_focus() {
        t.ink
    } else if response.hovered() {
        t.muted
    } else {
        t.hair
    };
    ui.painter()
        .rect(r, 9, fill, Stroke::new(1.0_f32, border), StrokeKind::Inside);
    text(
        ui,
        r.center(),
        Align2::CENTER_CENTER,
        title,
        13.0,
        if primary { t.paper } else { t.ink },
    );
    response
}

fn dashed(ui: &Ui, r: Rect, color: Color32) {
    let mut points = Vec::with_capacity(24);
    let radius = 13.0;
    for (center, phase) in [
        (r.right_top() + vec2(-radius, radius), -1.0),
        (r.right_bottom() - vec2(radius, radius), 0.0),
        (r.left_bottom() + vec2(radius, -radius), 1.0),
        (r.left_top() + vec2(radius, radius), 2.0),
    ] {
        for i in 0..=5 {
            let angle = (phase + i as f32 / 5.0) * std::f32::consts::FRAC_PI_2;
            points.push(center + vec2(angle.cos(), angle.sin()) * radius);
        }
    }
    points.push(points[0]);
    ui.painter().extend(egui::Shape::dashed_line(
        &points,
        Stroke::new(1.0_f32, color),
        4.0,
        4.0,
    ));
}

/// Cards sliding under the station fade out over an eased ramp. Their words keep clear of it
/// for as long as the card has room.
fn fade_station_edge(ui: &Ui, field: Rect, width: f32, color: Color32) {
    let mut fade = egui::Mesh::default();
    let stops = [(0.0, 1.0), (0.35, 0.92), (0.7, 0.45), (1.0, 0.0)];
    for (x, a) in stops {
        let px = field.left() + width * x;
        fade.colored_vertex(pos2(px, field.top()), color.gamma_multiply(a));
        fade.colored_vertex(pos2(px, field.bottom()), color.gamma_multiply(a));
    }
    for i in 0..stops.len() as u32 - 1 {
        let k = i * 2;
        fade.add_triangle(k, k + 2, k + 3);
        fade.add_triangle(k, k + 3, k + 1);
    }
    ui.painter().add(egui::Shape::mesh(fade));
}

enum Entry<'a> {
    Task(&'a Task, Tone),
    Marker(String),
    Add(Option<&'a str>),
}

struct Card<'a> {
    entry: Entry<'a>,
    rect: Rect,
}

struct RowLayout {
    center: f32,
    band: f32,
    limit: f32,
    active_width: f32,
    compact: f32,
}

fn row<'a>(
    ui: &Ui,
    plan: &'a Plan,
    now: NaiveDateTime,
    RowLayout {
        center,
        band,
        limit,
        active_width,
        compact,
    }: RowLayout,
    opened: Option<&str>,
) -> Vec<Card<'a>> {
    let card_width = |ui: &Ui, task: &Task, tone, limit, active_width| {
        let w = card_width(ui, task, tone, limit, active_width);
        if opened == Some(task.id.as_str()) {
            w.max(LAYER_WIDTH)
        } else {
            w
        }
    };
    let items: Vec<_> = model::sorted(&plan.tasks)
        .into_iter()
        .map(|task| (task, tone(task, now)))
        .collect();
    let mut cards = Vec::new();
    let mut place = |entry, x, w| {
        cards.push(Card {
            entry,
            rect: Rect::from_min_size(pos2(x, 0.0), vec2(w, CARD_HEIGHT)),
        })
    };
    let active = items
        .iter()
        .find(|(_, phase)| *phase == Tone::Now)
        .map(|(task, _)| *task);
    if let Some(task) = active {
        let w = card_width(ui, task, Tone::Now, limit, active_width);
        place(Entry::Task(task, Tone::Now), center - w / 2.0, w);
    }
    let mut past: Vec<_> = items
        .iter()
        .filter(|(_, phase)| *phase == Tone::Past)
        .collect();
    past.sort_by_key(|(task, _)| {
        std::cmp::Reverse((
            task.range.end,
            task.range
                .last_minute()
                .unwrap_or_else(|| task.range.first_minute()),
        ))
    });
    let first_future = items.iter().find(|(_, tone)| *tone != Tone::Past);
    // Let the adjacent card slide into an empty today slot as the window
    // narrows. A hard breakpoint here moved a whole row by hundreds of pixels.
    let future_start = center + band / 2. + GAP;
    let past_end = center - band / 2. - GAP;
    let first_x = if let Some((task, phase)) = first_future.filter(|_| active.is_none()) {
        let narrow = center - card_width(ui, task, *phase, limit, active_width) / 2.;
        egui::lerp(future_start..=narrow, compact)
    } else {
        future_start
    };
    let first_past = active.is_none() && first_future.is_none();
    let mut x = if first_past && let Some((task, phase)) = past.first() {
        let narrow = center + card_width(ui, task, *phase, limit, active_width) / 2.;
        egui::lerp(past_end..=narrow, compact)
    } else {
        past_end.min(first_x - GAP)
    };
    let mut year = now.year();
    for (i, (task, phase)) in past.into_iter().enumerate() {
        if let Some(date) = task.range.end.map(|end| end.min(now.date()))
            && year != date.year()
        {
            let space = (27. + GAP)
                * if first_past && i == 0 {
                    1. - compact
                } else {
                    1.
                };
            if space >= 34. {
                place(Entry::Marker(date.year().to_string()), x - 27., 27.);
            }
            x -= space;
            year = date.year();
        }
        let w = card_width(ui, task, *phase, limit, active_width);
        x -= w;
        place(Entry::Task(task, *phase), x, w);
        x -= GAP;
    }
    x = if items.is_empty() {
        center - 44.0
    } else {
        first_x
    };
    year = now.year();
    let mut undated = false;
    for (i, (task, phase)) in items
        .into_iter()
        .filter(|(task, phase)| *phase != Tone::Past && !active.is_some_and(|a| a.id == task.id))
        .enumerate()
    {
        let marker = if phase == Tone::Undated && !undated {
            undated = true;
            Some("未定".to_owned())
        } else if let Some(date) = task.range.start
            && date.year() != year
        {
            year = date.year();
            Some(year.to_string())
        } else {
            None
        };
        if let Some(label) = marker {
            let space = (27. + GAP)
                * if active.is_none() && i == 0 {
                    1. - compact
                } else {
                    1.
                };
            if space >= 34. {
                place(Entry::Marker(label), x, 27.);
            }
            x += space;
        }
        let w = card_width(ui, task, phase, limit, active_width);
        place(Entry::Task(task, phase), x, w);
        x += w + GAP;
    }
    place(Entry::Add(None), x, 88.0);
    cards
}
/// Scrolling moves through days, not pixels: every row covers the same days, so a card
/// that lasts longer takes longer to pass the centre line and a short one runs by.
const DAYS_PER_POINT: f32 = 0.3;
const TODAY_RANGE: f32 = 5.0;
/// A pause between real wheel events, independent of egui's smoothing tail.
const SCROLL_PAUSE: f64 = 0.20;
const BROWSE_DAYS: f32 = 30.0;
/// A one-day item still gets this much of the scroll where its neighbours allow.
const SHORTEST: f32 = 12.0;
/// Noon today; day 0 starts at midnight.
const NOON: f32 = 0.5;

struct Flow {
    /// Day and the x that sits on the centre line on that day, both ascending.
    stops: Vec<(f32, f32)>,
}

impl Flow {
    fn new(cards: &[Card<'_>], today: NaiveDate, center: f32) -> Self {
        let mut items: Vec<_> = cards
            .iter()
            .filter_map(|card| match card.entry {
                Entry::Task(task, _) => Some((card.rect, task.range.start, task.range.end)),
                _ => None,
            })
            .collect();
        items.sort_by(|a, b| a.0.left().total_cmp(&b.0.left()));
        let day = |date: NaiveDate| (date - today).num_days() as f32;
        let mut stops = Vec::with_capacity(items.len() * 2 + 1);
        let mut last = f32::NEG_INFINITY;
        for (i, (rect, start, end)) in items.iter().enumerate() {
            let next = items
                .get(i + 1)
                .and_then(|n| n.1)
                .map_or(f32::INFINITY, day);
            let (from, to) = match *start {
                Some(start) => (day(start), day(end.unwrap_or(start)) + 1.0),
                // Undated items queue up behind the dated ones.
                None => (last.max(NOON), last.max(NOON) + SHORTEST),
            };
            let mut a = from.max(last);
            let mut b = to.max(a + 0.01);
            if next > a {
                b = b.min(next);
                if b - a < SHORTEST {
                    a = ((a + b - SHORTEST) / 2.0).max(last);
                    b = (a + SHORTEST).min(next).max(b);
                }
            } else {
                // Items sharing the same days share the scroll too.
                b = (a + b) / 2.0;
            }
            stops.push((a, rect.left()));
            stops.push((b, rect.right()));
            last = b;
        }
        if !stops.is_empty() {
            // Today keeps the resting layout, whatever is or is not on the line.
            for (day, x) in &mut stops {
                *day = if *x < center {
                    day.min(NOON)
                } else {
                    day.max(NOON)
                };
            }
            let at = stops.partition_point(|stop| stop.1 < center);
            stops.insert(at, (NOON, center));
        }
        Self { stops }
    }

    fn at(&self, day: f32) -> f32 {
        let i = self.stops.partition_point(|stop| stop.0 < day);
        match (i.checked_sub(1).map(|i| self.stops[i]), self.stops.get(i)) {
            (Some(a), Some(b)) => egui::remap(day, a.0..=b.0, a.1..=b.1),
            // Past either end the row waits with its outermost card on the line.
            (Some(edge), None) => edge.1,
            (None, Some(edge)) => edge.1,
            (None, None) => 0.0,
        }
    }

    /// Averaged over about two weeks, so a row eases between slow and fast cards.
    fn smooth(&self, day: f32) -> f32 {
        (-6..=6).map(|d| self.at(day + d as f32)).sum::<f32>() / 13.0
    }

    /// How far the row has moved from its resting place.
    fn offset(&self, day: f32) -> f32 {
        self.smooth(NOON) - self.smooth(NOON + day)
    }

    /// The scroll position that brings a card's middle to the centre line.
    fn day_of(&self, x: f32) -> f32 {
        let i = self.stops.partition_point(|stop| stop.1 < x);
        if i == 0 || i == self.stops.len() {
            return 0.0;
        }
        let (a, b) = (self.stops[i - 1], self.stops[i]);
        egui::remap(x, a.1..=b.1, a.0..=b.0) - NOON
    }
}

fn progress(task: &Task, now: NaiveDateTime) -> (String, Option<f32>) {
    if task.range.grain == Grain::Time
        && let Some(last) = task.range.last_minute()
    {
        let minute = now.hour() * 60 + now.minute();
        let elapsed = minute.saturating_sub(task.range.first_minute());
        let total = last.saturating_sub(task.range.first_minute()).max(1);
        (
            format!("还剩 {} 分钟", last.saturating_sub(minute)),
            Some(elapsed as f32 / total as f32),
        )
    } else if let (Some(start), Some(end)) = (task.range.start, task.range.end)
        && start < end
    {
        let n = (now.date() - start).num_days() + 1;
        let total = (end - start).num_days() + 1;
        (
            format!("第 {n} / {total} 天"),
            Some(n as f32 / total as f32),
        )
    } else {
        (task.notes.clone(), None)
    }
}

pub(super) fn progress_bar(r: Rect, kids: bool) -> Rect {
    Rect::from_min_max(
        pos2(r.left() + 13.0, r.bottom() - 10.0),
        pos2(r.right() - if kids { 60.0 } else { 12.0 }, r.bottom() - 6.0),
    )
}

/// Words on a picture, and the dark they stand on.
pub(super) const ON_PICTURE: Color32 = Color32::from_rgb(251, 245, 230);
pub(super) fn picture_ground(color: Color32) -> Color32 {
    Color32::from_rgb(12, 18, 32).lerp_to_gamma(color, 0.12)
}
/// Words on the colour of today.
const ON_TODAY: Color32 = Color32::from_rgb(21, 41, 74);
const DATE_Y: f32 = 11.0;
const TITLE_Y: f32 = 30.0;
const NOTE_Y: f32 = 56.0;
/// Where the date, title and note lines of a card sit, for the pattern to
/// thin out around them and for the blurred plate under each.
fn text_lines(ui: &Ui, task: &Task, r: Rect, right: f32, date_px: f32, note: &str) -> [Rect; 3] {
    let left = r.left() + 13.0;
    let room = (right - left - 8.0).max(0.0);
    let width = |s: &str, font| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), font, Color32::WHITE)
            .size()
            .x
    };
    [
        Rect::from_min_size(pos2(left, r.top() + DATE_Y), vec2(date_px.min(room), 18.0)),
        Rect::from_min_size(
            pos2(left, r.top() + TITLE_Y),
            vec2(width(&task.title, title_font()).min(room), 23.0),
        ),
        Rect::from_min_size(
            pos2(left, r.top() + NOTE_Y),
            vec2(width(note, FontId::proportional(12.0)).min(room), 16.0),
        ),
    ]
}
/// What the controls on a card need to know of it.
struct Face {
    fg: Color32,
    fill: Color32,
    picture: bool,
    dotted: bool,
}

/// Everything on a card but its controls. `hover` is how far the pointer has woken it, and
/// `ending` how far what was left of it has run out. `noted` is how much shows of the last line.
/// The words start right of `clear` where the card has room. `marked` is how far the date
/// carries the colour of today.
struct FaceEffects {
    pointed: bool,
    hover: f32,
    ending: f32,
    noted: f32,
    clear: f32,
    marked: f32,
}

fn face(
    ui: &Ui,
    r: Rect,
    plan: &Plan,
    (task, phase): (&Task, Tone),
    v: &View<'_>,
    pictures: &mut HashMap<String, Option<Picture>>,
    FaceEffects {
        pointed,
        hover,
        ending,
        noted,
        clear,
        marked,
    }: FaceEffects,
) -> Face {
    let t = v.theme;
    let quiet = phase == Tone::Past || task.completed;
    let active = phase == Tone::Now;
    let plan_index = v
        .snap
        .timelines
        .iter()
        .position(|entry| entry.id == plan.id)
        .unwrap_or(0);
    let color = ink(&v.snap.resolved_color(plan_index, &task.id), t.scheme);
    let luminance = 0.2126 * f32::from(color.r())
        + 0.7152 * f32::from(color.g())
        + 0.0722 * f32::from(color.b());
    let mut image = has_image(task)
        .then(|| picture(ui, task, pictures))
        .flatten();
    let on = if image.is_some() {
        ON_PICTURE
    } else if luminance > 112.0 {
        Color32::from_rgb(16, 33, 61)
    } else {
        Color32::from_rgb(251, 245, 230)
    };
    let fg = if quiet && image.is_some() {
        on.gamma_multiply(0.80)
    } else if quiet {
        style::shade_ink(t)
    } else if active || image.is_some() {
        on
    } else {
        t.ink
    };
    let fill = if image.is_some() {
        // Any picture carries light words once the side they stand on is dimmed.
        picture_ground(color)
    } else if active {
        color
    } else if quiet {
        style::shade(t, color)
    } else if phase == Tone::Undated {
        t.paper
    } else {
        t.paper
            .lerp_to_gamma(color, if t.dark { 0.20 } else { 0.13 })
    };
    let painter = ui.painter();
    painter.rect_filled(r, 14, fill);
    let date = date_label(task);
    let date_font = FontId::proportional(DATE_SIZE);
    let date_px = painter
        .layout_no_wrap(date.clone(), date_font.clone(), fg)
        .size()
        .x;
    let title_px = painter
        .layout_no_wrap(task.title.clone(), title_font(), fg)
        .size()
        .x;
    let beside = if phase == Tone::Past && !task.completed {
        75.0
    } else {
        25.0
    };
    let words = r.with_min_x(
        r.left()
            + (clear - r.left() - 13.0).clamp(
                0.0,
                (r.width() - 24.0 - title_px.max(date_px + beside)).max(0.0),
            ),
    );
    let small = |strength: f32| fg.gamma_multiply(if quiet { 1.0 } else { strength });
    let image_shown = image.is_some();
    // A cover without a picture of its own is the dots alone.
    let dotted = image.is_some() || (task.extra.contains_key("cover") && !quiet);
    let right = r.right();
    if dotted {
        let note = if active {
            progress(task, v.now).0
        } else {
            task.notes.clone()
        };
        let labels = text_lines(ui, task, words, right, date_px, &note);
        if let Some(image) = &mut image {
            // An item of a single day goes by the clock.
            let day = v.now.num_seconds_from_midnight() as f32 / 86_400.0;
            let edge = active.then(|| {
                let bar = progress_bar(r, !task.children.is_empty());
                let x = bar.left() + bar.width() * progress(task, v.now).1.unwrap_or(day);
                // Some of it always stays in dots, up to the last day, until it is done.
                egui::lerp(
                    x.min(r.right() - 0.16 * r.width())..=r.right() + 24.0,
                    ending,
                )
            });
            image.paint(
                ui,
                r,
                14.0,
                edge.map(halftone::Edge::Across),
                false,
                v.reduced,
            );
            if quiet {
                painter.rect_filled(r, 14, fill.gamma_multiply(0.58));
            }
        } else {
            let dots = if active {
                on.gamma_multiply(0.80)
            } else {
                t.ink.gamma_multiply(0.55)
            };
            super::waves::paint_field(
                ui,
                r.shrink(4.0),
                r,
                dots,
                super::waves::FieldPattern {
                    pattern: 0,
                    active: true,
                    reduced: v.reduced,
                    seed: super::waves::seed_of(&task.id),
                    center: Vec2::splat(0.5),
                    labels: &labels,
                },
            );
        }
        let end = labels.iter().map(Rect::right).fold(r.left(), f32::max);
        paint_ground(painter, r, 14.0, end, fill);
        if !active || image.is_some() {
            let edge =
                Rect::from_min_size(r.left_top() + vec2(1.0, 9.0), vec2(4.0, r.height() - 18.0));
            painter.rect_filled(
                edge,
                2,
                color.gamma_multiply(if quiet { 0.55 } else { 1.0 }),
            );
        }
    } else if active {
        let wave = Rect::from_min_max(r.min, pos2(right, r.bottom()));
        let labels = text_lines(ui, task, words, right, date_px, &progress(task, v.now).0);
        super::waves::paint_field(
            ui,
            wave.shrink(5.0),
            wave,
            on,
            super::waves::FieldPattern {
                pattern: 0,
                active: true,
                reduced: v.reduced,
                seed: super::waves::seed_of(&task.id),
                center: Vec2::splat(0.5),
                labels: &labels,
            },
        );
        painter.rect_filled(r, 14, fill.gamma_multiply(0.63));
        let clipped = painter.with_clip_rect(r.shrink(4.5).intersect(ui.clip_rect()));
        for line in labels {
            style::veil(&clipped, line, fill);
        }
    } else if phase == Tone::Future && !quiet {
        painter.rect_filled(
            Rect::from_min_size(r.left_top() + vec2(1.0, 9.0), vec2(4.0, r.height() - 18.0)),
            2,
            color,
        );
    } else if phase == Tone::Undated && !quiet {
        dashed(ui, r, color.gamma_multiply(0.60));
    }

    let kids = !task.children.is_empty();
    if hover > 0.0 && !active && !quiet && !dotted {
        for y in 0..5 {
            for x in 0..12 {
                let magnitude = ((x as f32 * 0.54 + 0.56 * y as f32).sin() + 1.0) / 2.0;
                let p = pos2(
                    right - 11.0 - x as f32 * 7.0 + (1.0 - hover) * 9.0,
                    r.bottom() - 10.0 - y as f32 * 6.0,
                );
                if x > 6 || y > 3 {
                    painter.rect_filled(
                        Rect::from_center_size(p, Vec2::splat(magnitude * 3.0)),
                        0,
                        color.gamma_multiply(0.25 * hover),
                    );
                }
            }
        }
    }

    let (note, progress) = if active {
        progress(task, v.now)
    } else {
        (task.notes.clone(), None)
    };
    let feed_alert = (!task.completed)
        .then(|| v.feed_alerts.get(&task.id).map(String::as_str))
        .flatten();
    let skipped = assistant_ui::is_task_skipped(task);
    // Shade, solid and tint already say done, under way and ahead; only what needs
    // attention gets a label.
    let tag = if task.completed {
        ""
    } else if feed_alert == Some("availability_after_plan") {
        "延期冲突"
    } else if skipped {
        "已跳过"
    } else if feed_alert == Some("source_updated") {
        "来源更新"
    } else if phase == Tone::Past {
        "未完成"
    } else {
        ""
    };
    let mut date_width = right - words.left() - 23.0 - 25.0;
    let mut note_width = right - words.left() - 23.0 - if kids { 50.0 } else { 0.0 };
    if !tag.is_empty() && (tag != "未完成" || pointed) {
        let tag_width = if matches!(tag, "延期冲突" | "来源更新") {
            52.0
        } else {
            43.0
        };
        let tag_inline = date_px + tag_width + 7.0 <= date_width;
        let children_gap = if tag_inline {
            25.0
        } else if kids {
            51.0
        } else {
            0.0
        };
        let tag_rect = Rect::from_min_size(
            pos2(
                right - tag_width - 9.0 - children_gap,
                r.top() + if tag_inline { DATE_Y + 1.0 } else { 59.0 },
            ),
            vec2(tag_width, 18.0),
        );
        painter.rect_filled(tag_rect, 5, if active { on } else { t.panel });
        text(
            ui,
            tag_rect.center(),
            Align2::CENTER_CENTER,
            tag,
            11.0,
            if active {
                color
            } else if tag == "延期冲突" || (phase == Tone::Past && !task.completed && !skipped)
            {
                if t.dark {
                    Color32::from_rgb(255, 143, 124)
                } else {
                    Color32::from_rgb(178, 58, 43)
                }
            } else {
                fg
            },
        );
        if tag_inline {
            date_width -= tag_width + 4.0;
        } else {
            note_width -= tag_width + 4.0;
        }
    }
    if marked > 0.0 {
        let pill = Rect::from_min_size(
            words.left_top() + vec2(7.0, DATE_Y - 1.5),
            vec2(date_px + 12.0, 19.0),
        );
        painter.rect_filled(pill, 6, t.today.gamma_multiply(marked));
    }
    fitted_line(
        ui,
        words.left_top() + vec2(13.0, DATE_Y),
        date_width,
        &date,
        date_font,
        small(0.78).lerp_to_gamma(ON_TODAY, marked),
    );
    fitted_line(
        ui,
        words.left_top() + vec2(13.0, TITLE_Y),
        right - words.left() - 22.0,
        &task.title,
        title_font(),
        fg,
    );
    single_line(
        ui,
        words.left_top() + vec2(13.0, NOTE_Y),
        note_width,
        &note,
        12.0,
        small(0.76).gamma_multiply(noted),
    );
    if let Some(progress) = progress {
        let bar = progress_bar(r, kids);
        painter.rect_filled(bar, 2, on.gamma_multiply(0.22));
        painter.rect_filled(
            Rect::from_min_size(
                bar.min,
                vec2(
                    bar.width() * egui::lerp(progress.clamp(0.0, 1.0)..=1.0, ending),
                    4.0,
                ),
            ),
            2,
            on,
        );
    }
    Face {
        fg,
        fill,
        picture: image_shown,
        dotted,
    }
}

struct CardRender<'a, 'v> {
    plan: &'a Plan,
    v: &'a View<'v>,
    state: &'a mut State,
    action: &'a mut Option<Action>,
}

struct CardLook {
    dim: bool,
    vertical: bool,
    near: f32,
}

fn task_card(
    ui: &Ui,
    r: Rect,
    (task, phase): (&Task, Tone),
    render: CardRender<'_, '_>,
    dim: bool,
    vertical: bool,
) {
    let CardRender {
        plan,
        v,
        state,
        action,
    } = render;
    let selected = state.selected.as_deref() == Some(&task.id);
    let id = ui.id().with(("timeline-card", &task.id));
    // Beside an opened level a dimmed card is only scenery: a click there goes back.
    let still = dim && !state.path.is_empty();
    let response = ui.interact(
        r,
        id,
        if still {
            Sense::hover()
        } else {
            Sense::click()
        },
    );
    let response = if still {
        response
    } else {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    };
    let ease = |name: &str, on: bool, time: f32| {
        ui.ctx().animate_bool_with_time_and_easing(
            id.with(name),
            on,
            if v.reduced { 0.0 } else { time },
            egui::emath::easing::cubic_out,
        )
    };
    // The interaction position can outlive the pointer by one frame after it leaves the window.
    let pointed = !still
        && ui.is_enabled()
        && ui.rect_contains_pointer(r)
        && ui.input(|i| i.pointer.hover_pos().is_some());
    if pointed {
        state.pointed = Some(task.id.clone());
    }
    let lift = ease(
        "lift",
        pointed && !selected && state.path.last() != Some(&task.id),
        0.2,
    );
    let r = if v.reduced {
        r
    } else {
        r.translate(vec2(0.0, -3.0 * lift))
    };
    let t = v.theme;
    let clear = state.clear;
    let marked = if is_today(task, v) && !still {
        state.deep
    } else {
        0.0
    };
    let hover = !still && (pointed || response.hovered());
    // The label and checkbox follow the pointer immediately, even while the dots fade out.
    let dot_hover = ease("hover-dots", hover, 0.2);
    let come = ui.ctx().animate_bool_with_time(
        id.with("completed"),
        task.completed,
        if v.reduced { 0.0 } else { style::DONE },
    );
    let changing = come != f32::from(u8::from(task.completed));
    let (ticked, ending, over) = style::finishing(come);
    let look = if changing {
        // The finished look comes over the open one, which goes once it is well covered.
        // Lines that differ take turns.
        let mut other = task.clone();
        other.completed = !task.completed;
        let (this, other) = ((task, phase), (&other, tone(&other, v.now)));
        let (open, done) = if task.completed {
            (other, this)
        } else {
            (this, other)
        };
        let turns = |x: f32| {
            if open.1 == Tone::Now {
                (2.0 * x - 1.0).max(0.0)
            } else {
                1.0
            }
        };
        let under = style::faded(ui, (3.0 * (1.0 - over)).min(1.0), || {
            face(
                ui,
                r,
                plan,
                open,
                v,
                &mut state.pictures,
                FaceEffects {
                    pointed,
                    hover: dot_hover,
                    ending,
                    noted: turns(1.0 - over),
                    clear,
                    marked,
                },
            )
        });
        let top = style::faded(ui, over, || {
            face(
                ui,
                r,
                plan,
                done,
                v,
                &mut state.pictures,
                FaceEffects {
                    pointed: false,
                    hover: 0.0,
                    ending: 0.0,
                    noted: turns(over),
                    clear,
                    marked,
                },
            )
        });
        Face {
            fg: under.fg.lerp_to_gamma(top.fg, over),
            fill: under.fill.lerp_to_gamma(top.fill, over),
            ..under
        }
    } else {
        face(
            ui,
            r,
            plan,
            (task, phase),
            v,
            &mut state.pictures,
            FaceEffects {
                pointed,
                hover: dot_hover,
                ending: 0.0,
                noted: 1.0,
                clear,
                marked,
            },
        )
    };
    let Face {
        fg,
        fill,
        picture,
        dotted,
    } = look;
    let painter = ui.painter();
    let right = r.right();
    let kids = !task.children.is_empty();
    let child_rect = Rect::from_min_size(pos2(right - 54.0, r.bottom() - 30.0), vec2(46.0, 23.0));
    if lift > 0.0 && !selected && !response.has_focus() {
        painter.rect_stroke(
            r.expand(2.5),
            16,
            Stroke::new(1.0_f32, t.muted.gamma_multiply(lift)),
            StrokeKind::Outside,
        );
    }
    if selected || response.has_focus() {
        painter.rect_stroke(
            r.expand(2.5),
            16,
            Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, t.ink),
            StrokeKind::Outside,
        );
    }
    if pointed {
        let at = Rect::from_min_size(pos2(right - 31.0, r.top() + 6.0), Vec2::splat(24.0));
        let check = ui
            .interact(at, id.with("done"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if task.completed {
                "取消完成（C）"
            } else {
                "完成（C）"
            });
        if picture {
            painter.rect_filled(at, 8, fill.gamma_multiply(0.77));
        }
        let mark = Rect::from_center_size(at.center(), Vec2::splat(14.0));
        let wash = if check.hovered() { 0.24 } else { 0.0 };
        painter.rect(
            mark,
            4,
            fg.gamma_multiply(ticked.max(wash)),
            Stroke::new(1.5_f32, fg),
            StrokeKind::Inside,
        );
        style::tick(painter, mark, ticked, fill);
        if check.clicked() {
            *action = Some(Action::Toggle(Source::Task(task.id.clone())));
        }
    }
    if kids {
        let open = state.path.contains(&task.id);
        let child = ui
            .interact(
                child_rect,
                id.with("children"),
                if still {
                    Sense::hover()
                } else {
                    Sense::click()
                },
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if open {
                "收起子项"
            } else {
                "展开子项（Enter）"
            });
        if child.clicked() {
            state.drill(plan, task);
        }
        if dotted {
            painter.rect_filled(child_rect, 7, fill.gamma_multiply(0.88));
        }
        painter.rect_filled(
            child_rect,
            7,
            fg.gamma_multiply(if child.hovered() { 0.24 } else { 0.12 }),
        );
        let count = task.children.len();
        let label = match (open, vertical) {
            (true, true) => format!("{count} ↑"),
            (true, false) => format!("{count} ←"),
            (false, true) => format!("{count} ↓"),
            (false, false) => format!("{count} →"),
        };
        text(
            ui,
            child_rect.center(),
            Align2::CENTER_CENTER,
            label,
            12.0,
            fg,
        );
    }
    let veil = ease("dim", dim && !selected && !hover, 0.25);
    if veil > 0.0 {
        painter.rect_filled(r.expand(2.0), 15, t.paper.gamma_multiply(0.68 * veil));
    }
    if response.clicked()
        && let Some(at) = response.interact_pointer_pos()
    {
        state.clicked = Some((task.id.clone(), ui.input(|i| i.time), at));
    }
    if response.clicked() {
        match state.path.iter().position(|id| *id == task.id) {
            Some(i) => {
                let below = state.path.get(i + 1).and_then(|id| v.snap.task(id));
                if let Some(below) = below {
                    state.drill(plan, below);
                }
            }
            None => state.drill(plan, task),
        }
    }
}

fn draw_card(
    ui: &Ui,
    rect: Rect,
    card: &Card<'_>,
    render: CardRender<'_, '_>,
    CardLook {
        dim,
        vertical,
        near,
    }: CardLook,
) {
    if !ui.clip_rect().intersects(rect) {
        return;
    }
    let t = render.v.theme;
    match &card.entry {
        Entry::Task(task, phase) => {
            task_card(ui, rect, (task, *phase), render, dim, vertical);
        }
        Entry::Marker(s) => {
            if !dim {
                text(ui, rect.center(), Align2::CENTER_CENTER, s, 12.0, t.muted);
            }
        }
        Entry::Add(parent) => {
            let CardRender {
                plan,
                state,
                action,
                ..
            } = render;
            let response = ui
                .interact(
                    rect,
                    ui.id().with(("timeline-add", &plan.id, parent)),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let near = if response.has_focus() { 1.0 } else { near };
            ui.painter()
                .rect_filled(rect, 14, t.paper.gamma_multiply(near));
            dashed(
                ui,
                rect,
                if response.hovered() || response.has_focus() {
                    t.muted
                } else {
                    t.hair.gamma_multiply(near)
                },
            );
            text(
                ui,
                rect.center() - vec2(0.0, 10.0),
                Align2::CENTER_CENTER,
                "+",
                20.0,
                t.muted.gamma_multiply(near),
            );
            text(
                ui,
                rect.center() + vec2(0.0, 11.0),
                Align2::CENTER_CENTER,
                if parent.is_some() {
                    "新增子项"
                } else {
                    "新增事项"
                },
                12.0,
                t.muted.gamma_multiply(near),
            );
            if response.clicked() {
                if parent.is_none() {
                    state.focus(plan, None);
                }
                *action = Some(Action::NewTask(plan.id.clone(), parent.map(str::to_owned)));
            }
        }
    }
}

/// `draw_card`, on its way when a level has just opened or closed.
fn fly_card(
    ui: &mut Ui,
    rect: Rect,
    card: &Card<'_>,
    (order, parent): (usize, Option<&str>),
    render: CardRender<'_, '_>,
    CardLook {
        dim,
        vertical,
        near,
    }: CardLook,
    // How much shows of a card in the way of an opened level.
    clear: f32,
) {
    let CardRender {
        plan,
        v,
        state,
        action,
    } = render;
    // Years and the places to add something move with the cards; `\0` is in no id.
    let key = match &card.entry {
        Entry::Task(task, _) => task.id.clone(),
        Entry::Marker(label) => format!("\0{} {label}", plan.id),
        Entry::Add(parent) => format!("\0{} + {}", plan.id, parent.unwrap_or_default()),
    };
    let (rect, opacity, scale) = state.flight.pose(&key, rect, order, parent);
    // Out of view as well: the column moves as one when a deeper level opens.
    let shown = Shown {
        rect,
        opacity,
        scale,
        plan: plan.id.clone(),
        dim,
        vertical,
    };
    state.flight.shown.insert(key, shown);
    if clear == 0.0 {
        return;
    }
    // Beside an opened level the rest is patches of its colours, out of focus.
    let soft = match &card.entry {
        Entry::Task(task, tone) => {
            let away = dim && !state.path.is_empty();
            let id = ui.id().with(("timeline-soft", &task.id));
            let soft = ui
                .ctx()
                .animate_bool_with_time(id, away, if v.reduced { 0.0 } else { 0.3 });
            if soft > 0.0 {
                let row = v
                    .snap
                    .timelines
                    .iter()
                    .position(|p| p.id == plan.id)
                    .unwrap_or_default();
                let color = ink(&v.snap.resolved_color(row, &task.id), v.theme.scheme);
                let strength = if v.theme.dark { 0.22 } else { 0.34 }
                    * if *tone == Tone::Past { 0.25 } else { 1.0 };
                ui.set_opacity(opacity * clear * soft);
                let patch = egui::epaint::RectShape::filled(
                    rect.shrink(3.0),
                    14,
                    color.gamma_multiply(strength),
                );
                ui.painter().add(patch.with_blur_width(20.0));
            }
            soft
        }
        _ => 0.0,
    };
    if soft == 1.0 {
        return;
    }
    ui.set_opacity(opacity * clear * (1.0 - soft));
    let painted = &*ui;
    scaled(painted, rect, scale, || {
        draw_card(
            painted,
            rect,
            card,
            CardRender {
                plan,
                v,
                state,
                action,
            },
            CardLook {
                dim,
                vertical,
                near,
            },
        );
    });
    ui.set_opacity(1.0);
}

/// The cards of the last level that are not on this one: back into their parent where it is
/// in view, or fading where they are. `home` stands in for a parent `stay` has no place for.
fn leaving(
    ui: &mut Ui,
    v: &View<'_>,
    state: &mut State,
    plans: &[&Plan],
    body: Rect,
    stay: &HashMap<&str, Rect>,
) {
    let t = settle(state.flight.age / LEAVE);
    if t >= 1.0 {
        return;
    }
    let mut gone: Vec<_> = state
        .flight
        .from
        .iter()
        .filter(|(id, _)| !stay.contains_key(id.as_str()))
        .map(|(id, s)| (id.clone(), s.clone()))
        .collect();
    gone.sort_by(|a, b| a.0.cmp(&b.0));
    let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("leaving").max_rect(body));
    ui.set_clip_rect(ui.clip_rect().intersect(body));
    ui.disable();
    for (id, from) in gone {
        let Some((task, plan)) = v
            .snap
            .task(&id)
            .zip(plans.iter().find(|p| p.id == from.plan))
        else {
            continue;
        };
        let parent = stay
            .iter()
            .find(|(p, _)| {
                v.snap
                    .task(p)
                    .is_some_and(|p| p.children.iter().any(|c| c.id == id))
            })
            .map(|(_, rect)| *rect);
        let to = parent.map_or(from.rect, |p| {
            Rect::from_center_size(p.center(), from.rect.size())
        });
        let rect = from.rect.lerp_towards(&to, t);
        let scale = egui::lerp(from.scale..=if parent.is_some() { 0.82 } else { 0.94 }, t);
        let opacity = from.opacity * (1.0 - t);
        state.flight.shown.insert(
            id,
            Shown {
                rect,
                opacity,
                scale,
                ..from.clone()
            },
        );
        ui.set_opacity(opacity);
        let card = Card {
            entry: Entry::Task(task, tone(task, v.now)),
            rect,
        };
        scaled(&ui, rect, scale, || {
            draw_card(
                &ui,
                rect,
                &card,
                CardRender {
                    plan,
                    v,
                    state,
                    action: &mut None,
                },
                CardLook {
                    dim: from.dim,
                    vertical: from.vertical,
                    near: 0.0,
                },
            );
        });
    }
}

/// Whether an item is the one day that is today.
fn is_today(task: &Task, v: &View<'_>) -> bool {
    let today = Some(v.now.date());
    task.range.grain == Grain::Day && task.range.start == today && task.range.end == today
}

type LayerLayout<'a> = (Vec<(Card<'a>, usize, usize)>, bool, Vec2, f32, Rect);

/// The levels opened in a row, hung from their card without moving it: the first goes down
/// from it, the next to the right from there, and so on by turns, as deep as it goes. Two
/// lines are always in full view, the one the opened card stands in and its children, and
/// they cross at that card. Each card comes with the number of its level and its place in
/// it. Also tells whether the last level goes down, where the field has to move to show it,
/// and where the opened card is.
fn arrange_layer<'a>(
    v: &View<'_>,
    tree: &[&'a Task],
    root: Rect,
    body: Rect,
    center: Pos2,
    narrow: bool,
) -> LayerLayout<'a> {
    let mut cards = Vec::new();
    let mut anchor = root;
    let mut vertical = true;
    let mut end = root.max;
    for (level, parent) in tree.iter().enumerate() {
        vertical = level % 2 == 0 || narrow;
        let (first, step) = if vertical {
            (vec2(0.0, CARD_HEIGHT + 24.0), vec2(0.0, CARD_HEIGHT + 10.0))
        } else {
            (
                vec2(root.width() + 24.0, 0.0),
                vec2(root.width() + 10.0, 0.0),
            )
        };
        let next = tree.get(level + 1);
        let slot = |order: usize| anchor.translate(first + step * order as f32);
        let mut children = model::sorted(&parent.children);
        // A narrow window has no room beside the column: what is not on the way makes room.
        if narrow && let Some(next) = next {
            children.retain(|task| task.id == next.id);
        }
        let open = next.and_then(|next| children.iter().position(|task| task.id == next.id));
        let count = children.len();
        for (order, task) in children.into_iter().enumerate() {
            let entry = Entry::Task(task, tone(task, v.now));
            cards.push((
                Card {
                    entry,
                    rect: slot(order),
                },
                level,
                order,
            ));
        }
        if let Some(order) = open {
            anchor = slot(order);
        } else {
            let size = if vertical {
                vec2(root.width(), 56.0)
            } else {
                vec2(88.0, CARD_HEIGHT)
            };
            let rect = Rect::from_min_size(slot(count).min, size);
            end = rect.max;
            cards.push((
                Card {
                    entry: Entry::Add(Some(&parent.id)),
                    rect,
                },
                level,
                count,
            ));
        }
    }
    let target = if vertical {
        center
    } else {
        // Its line goes on above and below it, and the first child is whole.
        let half = root.width() / 2.0;
        let x = (body.width() * 0.3).min(body.width() - 40.0 - root.width() - half);
        pos2(body.left() + x.max(26.0 + half), center.y)
    };
    let camera = target - anchor.center();
    let over = if vertical {
        end.y + camera.y - (body.bottom() - TRAIL_ROOM)
    } else {
        end.x + camera.x - (body.right() - 20.0)
    };
    (cards, vertical, camera, over.max(0.0), anchor)
}
fn category(plan: &Plan, t: Theme) -> (&str, Color32) {
    match plan.category.as_str() {
        "self" | "self_time" | "selfTime" => ("自我", t.cats[0]),
        "social" => ("社会", t.cats[1]),
        "rest" => ("休息", t.cats[2]),
        "" => ("自我", t.cats[0]),
        other => (other, t.muted),
    }
}

/// At rest a row shows its name only; `near` fades in its number and progress below.
fn station(ui: &Ui, plan: &Plan, i: usize, r: Rect, v: &View<'_>, state: &mut State, near: f32) {
    let t = v.theme;
    let y = r.center().y;
    let x = r.left() + style::gutter(ui.ctx().content_rect().width());
    let color = ink(&plan.color, t.scheme);
    let response = ui
        .interact(
            r,
            ui.id().with(("timeline-station", &plan.id)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(r.shrink2(vec2(7.0, (r.height() - 70.0) / 2.0)), 12, t.panel);
    }
    let chip = Rect::from_center_size(pos2(x + 3.0, y), vec2(6.0, 52.0));
    ui.painter().rect_filled(chip, 3, color);
    let compact = r.width() < 116.0;
    let left = x + if compact { 12.0 } else { 16.0 };
    let near = if response.has_focus() { 1.0 } else { near };
    let (category, color) = category(plan, t);
    let mut name = egui::text::LayoutJob::simple(
        plan.title.clone(),
        FontId::proportional(16.0),
        t.ink,
        (r.right() - left - if compact { 4.0 } else { 8.0 }).max(1.0),
    );
    name.wrap.max_rows = 2;
    let name = ui.painter().layout_job(name);
    let half = name.size().y / 2.0;
    ui.painter().galley(pos2(left, y - half), name, t.ink);
    ui.painter().circle_filled(
        pos2(left + 3.0, y + half + 11.0),
        3.0,
        color.gamma_multiply(near),
    );
    let completed = plan.tasks.iter().filter(|task| task.completed).count();
    let metric = if r.width() < 146.0 {
        format!("{completed}/{}", plan.tasks.len())
    } else {
        format!(
            "{:02} · {category} · 完成 {completed} / {}",
            i + 1,
            plan.tasks.len()
        )
    };
    single_line(
        ui,
        pos2(left + 11.0, y + half + 3.0),
        r.right() - left - 14.0,
        &metric,
        12.0,
        t.muted.gamma_multiply(near),
    );
    if response.clicked() && !state.held() {
        state.path.clear();
        state.timing = None;
        state.layer_scroll = 0.0;
        state.focus(plan, None);
    }
}

/// Where in the levels we are and the way back, at the foot of the page in every state.
fn trail(ui: &Ui, stage: Rect, plan: &Plan, drill: &[&Task], t: Theme) -> bool {
    let color = ink(&plan.color, t.scheme);
    let label = drill.iter().fold(plan.title.clone(), |path, task| {
        format!("{path} › {}", task.title)
    });
    let measure = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), FontId::proportional(13.0), t.ink)
            .size()
            .x
    };
    let back_label = "右键退出";
    let hint = "双击设置时间";
    let back = measure(back_label) + 26.0;
    let hint_width = measure(hint) + 20.0;
    // The button stays where it is; a longer way grows to the left of it.
    let right = (stage.center().x + 164.0).min(stage.right() - 12.0);
    let width = (measure(&label) + back + hint_width + 48.0)
        .min(620.0)
        .min(right - stage.left() - 12.0);
    let bottom = stage.bottom() - 14.0;
    let r = Rect::from_min_max(
        pos2(right - width, bottom - TRAIL_HEIGHT),
        pos2(right, bottom),
    );
    // Clicks beside the button do not fall through to the cards.
    ui.interact(r, ui.id().with("timeline-trail"), Sense::click());
    ui.painter().rect(
        r,
        14,
        t.panel,
        Stroke::new(1_f32, t.hair),
        StrokeKind::Inside,
    );
    ui.painter()
        .circle_filled(pos2(r.left() + 18.0, r.center().y), 4.0, color);
    single_line(
        ui,
        pos2(r.left() + 30.0, r.center().y - 9.0),
        width - back - hint_width - 46.0,
        &label,
        13.0,
        t.ink,
    );
    let at = Rect::from_min_max(
        pos2(r.right() - back - 5.0, r.top() + 5.0),
        r.max - Vec2::splat(5.0),
    );
    text(
        ui,
        pos2(at.left() - 10.0, r.center().y),
        Align2::RIGHT_CENTER,
        hint,
        13.0,
        t.muted,
    );
    button(ui, at, "timeline-back", back_label, t, true).clicked()
}

impl State {
    /// The centre line is on another day than today.
    fn away(&self) -> bool {
        self.path.is_empty() && self.shown_day.round() != 0.0
    }
    /// Leave a path from the cards to controls the overlay would cover.
    pub(super) fn header_control_at(&self, width: f32, x: f32) -> bool {
        chrome::two_rows(width) && self.stamp.is_some_and(|stamp| stamp.x_range().contains(x))
    }

    /// The today pill, or the day scrolled to; a click returns to today. The floating navigation repaints it in the same spot, so it
    /// stays put while the navigation is up.
    pub(super) fn stamp(&mut self, ui: &Ui, v: &View<'_>) -> bool {
        let Some(r) = self.stamp else {
            return false;
        };
        let away = self.away();
        let d = if away {
            v.now.date() + chrono::Duration::days(self.shown_day.round() as i64)
        } else {
            v.now.date()
        };
        let weekday = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"]
            [d.weekday().num_days_from_monday() as usize];
        let today = ui
            .interact(r, ui.id().with("timeline-today"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let t = v.theme;
        ui.painter()
            .rect_filled(r, 15, if away { t.panel } else { t.today });
        text(
            ui,
            r.center(),
            Align2::CENTER_CENTER,
            if away {
                format!("{}  {weekday}", d.format("%Y.%m.%d"))
            } else {
                format!(
                    "今天  {}  {weekday}  {}",
                    d.format("%m.%d"),
                    v.now.format("%H:%M")
                )
            },
            13.0,
            if away { t.ink } else { ON_TODAY },
        );
        if away {
            today.clone().on_hover_text("回到今天");
        }
        let clicked = today.clicked();
        if clicked {
            self.home();
        }
        clicked
    }
    pub(super) fn browse(&mut self, direction: i8) {
        self.stopped_at_today = None;
        if direction == 0 {
            self.home();
        } else {
            let step = if self.browse_step > 0.0 {
                self.browse_step
            } else {
                300.0
            };
            if self.path.is_empty() {
                self.day += BROWSE_DAYS * f32::from(direction);
            } else {
                self.layer_scroll += step * f32::from(direction);
            }
        }
    }
}

pub(super) fn show(ui: &mut Ui, v: &View<'_>, state: &mut State) -> Option<Action> {
    let t = v.theme;
    let size = ui.available_size_before_wrap();
    let (stage, _) = ui.allocate_exact_size(size, Sense::hover());
    let station_width = (stage.width() * 0.20).clamp(104.0, 272.0);
    let compact_timeline = ((800. - stage.width()) / 320.).clamp(0., 1.);
    let field_width = stage.width() - station_width;
    // Move only as far as needed to keep the current card clear of the station.
    let center = stage
        .center()
        .x
        .max(stage.left() + station_width + (field_width / 2.).min(178.));
    state.browse_step = (field_width * 0.67).clamp(110.0, 300.0);
    // The navigation lies over this strip, on two rows in a narrow window.
    let top = chrome::height(stage.width()).max(HEADER_HEIGHT);
    let body = Rect::from_min_max(
        pos2(stage.left(), (stage.top() + top).min(stage.bottom())),
        stage.max,
    );
    let active_width = (stage.width() * 0.23).clamp(138.0, 196.0);
    let limit = (stage.width() - station_width - 27.0).clamp(100.0, 320.0);
    let gap = ((stage.width() - 480.) * 0.09 + 18.).clamp(18., 36.);
    let mut band = active_width;
    let mut action = None;

    let page_input = ui.is_enabled() && !egui::Popup::is_any_open(ui.ctx());
    // A right click anywhere in the timeline body is one step back. Handle it
    // here so cards, their controls and the backdrop agree.
    let back = page_input
        && ui.input(|i| {
            i.key_pressed(egui::Key::Escape)
                || (i.pointer.secondary_clicked()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|pos| body.contains(pos)))
        });
    let typing = state.time.as_mut().filter(|time| time.typing);
    let page = typing.is_none();
    if back {
        state.clicked = None;
        if let Some(time) = typing {
            time.give_up();
        } else {
            state.back();
        }
    }
    let keys = (page_input && page).then(|| ui.ctx().clone());
    let key = |key| {
        keys.as_ref()
            .is_some_and(|ctx| ctx.input(|i| i.key_pressed(key)))
    };
    if key(egui::Key::T) {
        state.home();
    }
    if key(egui::Key::ArrowLeft) {
        state.browse(-1);
    }
    if key(egui::Key::ArrowRight) {
        state.browse(1);
    }
    state.pointed = None;
    let mut plans: Vec<_> = v.snap.timelines.iter().collect();
    plans.sort_by_key(|plan| plan.position);
    let focus = state
        .plan
        .as_deref()
        .and_then(|id| plans.iter().position(|p| p.id == id));
    if state.plan.is_some() && focus.is_none() {
        state.home();
    }
    if state
        .selected
        .as_deref()
        .is_some_and(|id| v.snap.task(id).is_none())
    {
        state.selected = None;
    }
    state.path.retain(|id| v.snap.task(id).is_some());
    let drill: Vec<_> = state.path.iter().filter_map(|id| v.snap.task(id)).collect();
    let path = state.path.clone();
    let place: Vec<_> = state.plan.iter().chain(&path).cloned().collect();
    state
        .flight
        .begin(ui.ctx(), place.clone(), finished(&plans), v.reduced);
    // Fit every row when they can keep a gap between cards; scroll beyond that.
    let pitch = (body.height() / plans.len().max(5) as f32).clamp(108.0, 156.0);
    let max_y = (plans.len() as f32 * pitch - body.height()).max(0.0);

    for plan in &plans {
        if let Some(task) = model::sorted(&plan.tasks)
            .into_iter()
            .find(|task| tone(task, v.now) == Tone::Now)
        {
            band = band.max(card_width(ui, task, Tone::Now, limit, active_width));
        }
    }
    let body_hit = ui.interact(
        body,
        ui.id().with("timeline-backdrop"),
        Sense::click_and_drag(),
    );
    let over = ui
        .input(|i| i.pointer.hover_pos())
        .unwrap_or(pos2(f32::MIN, f32::MIN));
    let own = state
        .time
        .as_ref()
        .and_then(|time| time.scrolls)
        .is_some_and(|r| r.contains(over));
    let scrolled = if ui.is_enabled() && body.contains(over) && !own {
        ui.input(|i| i.smooth_scroll_delta)
    } else {
        Vec2::ZERO
    };
    let dominant = if scrolled.x.abs() > scrolled.y.abs() {
        scrolled.x
    } else {
        scrolled.y
    };
    let pointer = if body_hit.dragged() {
        ui.input(|i| i.pointer.delta())
    } else {
        Vec2::ZERO
    };
    let shift = ui.input(|input| input.modifiers.shift);
    if body_hit.clicked() {
        state.back();
    }
    ui.painter().rect_filled(stage, 0, t.paper);
    let stamp = Rect::from_center_size(
        pos2(
            center,
            stage.top()
                + if chrome::two_rows(stage.width()) {
                    top / 2.0
                } else {
                    27.0
                },
        ),
        vec2(171.0_f32.min(stage.width() - 12.0), 30.0),
    );
    state.stamp = Some(stamp);
    let station_rect =
        Rect::from_min_max(body.min, pos2(body.left() + station_width, body.bottom()));
    let field = Rect::from_min_max(station_rect.right_top(), body.max);
    let focus_y = stage.center().y;
    let opened = drill.first().map(|task| task.id.as_str());
    let rows: Vec<_> = plans
        .iter()
        .map(|p| {
            row(
                ui,
                p,
                v.now,
                RowLayout {
                    center,
                    band: band + gap * 0.1,
                    limit,
                    active_width,
                    compact: compact_timeline,
                },
                opened,
            )
        })
        .collect();
    let flows: Vec<_> = rows
        .iter()
        .map(|cards| Flow::new(cards, v.now.date(), center))
        .collect();
    if drill.is_empty() {
        let mut first = 0.0_f32;
        let mut last = 0.0_f32;
        for flow in &flows {
            if let (Some(a), Some(b)) = (flow.stops.first(), flow.stops.last()) {
                first = first.min(a.0 - NOON);
                last = last.max(b.0 - NOON);
            }
        }
        // With every row in view there is nothing to scroll down to: the wheel moves time.
        let along = focus.is_some() || shift || max_y < 1.0;
        let scrolled_x = if along { dominant } else { scrolled.x };
        let days = -(scrolled_x + pointer.x) * DAYS_PER_POINT;
        let (now, raw) = ui.input(|i| (i.time, i.raw_scroll_delta));
        let wheel = scrolled_x != 0.0
            && (if along {
                raw != Vec2::ZERO
            } else {
                raw.x != 0.0
            });
        if body_hit.drag_started()
            || (wheel
                && state
                    .stopped_at_today
                    .is_some_and(|at| now - at >= SCROLL_PAUSE))
        {
            state.stopped_at_today = None;
        }
        if let Some(at) = &mut state.stopped_at_today {
            if wheel || body_hit.dragged() {
                *at = now;
            }
        } else {
            let next = (state.day + days).clamp(first, last);
            let returning = state.day * days < 0.0;
            if returning && (next.abs() <= TODAY_RANGE || state.day * next < 0.0) {
                // Keep the last visible position and ease to zero just like the today button.
                // Calling home() here would also discard the focused plan and vertical scroll.
                state.day = 0.0;
                state.stopped_at_today = Some(now);
            } else {
                state.day = next;
                state.shown_day = (state.shown_day + days).clamp(first, last);
            }
        }
        let scrolled_y = if along { 0.0 } else { -scrolled.y };
        let keyboard_y = if focus.is_none() {
            if key(egui::Key::ArrowDown) {
                pitch
            } else if key(egui::Key::ArrowUp) {
                -pitch
            } else {
                0.0
            }
        } else {
            0.0
        };
        state.y = (state.y + scrolled_y - pointer.y + keyboard_y).clamp(0.0, max_y);
        if state.locate_pending
            && let Some(i) = focus
        {
            state.y = (((i as f32 + 0.5) * pitch) - body.height() / 2.0).clamp(0.0, max_y);
            if let Some(card) = rows[i].iter().find(|card| {
                matches!(card.entry,
                Entry::Task(task, _) if state.selected.as_deref() == Some(&task.id))
            }) {
                state.day = flows[i].day_of(card.rect.center().x).clamp(first, last);
            }
        }
        state.locate_pending = false;
        let left = state.day - state.shown_day;
        if v.reduced || left.abs() < 0.05 {
            state.shown_day = state.day;
        } else {
            let dt = ui.input(|i| i.stable_dt).min(0.05);
            state.shown_day += left * (1.0 - (-10.0 * dt).exp());
            ui.ctx().request_repaint();
        }
        if plans.is_empty() {
            text(
                ui,
                body.center() - vec2(0.0, 14.0),
                Align2::CENTER_CENTER,
                "还没有大类",
                20.0,
                t.ink,
            );
            let at = body.center() + vec2(0.0, 28.0);
            for (dx, id, label, command) in [
                (-54.0, "timeline-new-plan", "＋ 新增大类", Action::NewPlan),
                (54.0, "timeline-import", "导入", Action::Import),
            ] {
                let r = Rect::from_center_size(at + vec2(dx, 0.0), vec2(100.0, 34.0));
                if button(ui, r, id, label, t, dx < 0.0).clicked() {
                    action = Some(command);
                }
            }
        }
    }

    let (y, shown_day) = (state.y, state.shown_day);
    // Everything lies on one field. Opening a level moves the field, never the card itself
    // within its row.
    let at = |i: usize, rect: Rect| {
        let y = body.top() + i as f32 * pitch - y + (pitch - CARD_HEIGHT) / 2.0;
        rect.translate(vec2(flows[i].offset(shown_day), y))
    };
    let root = focus.zip(opened).and_then(|(i, id)| {
        let card = rows[i]
            .iter()
            .find(|c| matches!(c.entry, Entry::Task(task, _) if task.id == id))?;
        Some(at(i, card.rect))
    });
    let mut layer = Vec::new();
    let mut camera = Vec2::ZERO;
    // The station's fade ends before the cards that rest beside it: those on today's line,
    // or the column of an opened level.
    let mut resting = rows
        .iter()
        .flatten()
        .filter(|card| card.rect.x_range().contains(center))
        .map(|card| card.rect.left())
        .fold(f32::INFINITY, f32::min);
    // No room for cards beside the column.
    let narrow = field.width() < 680.0;
    let now = ui.input(|i| i.time);
    state.timing = state.timing.take().filter(|id| path.last() == Some(id));
    if state.time.as_ref().map(|time| &time.id) != state.timing.as_ref() {
        state.time_gone = state
            .time
            .take()
            .zip(state.time_at.take())
            .map(|(time, at)| (time, at, now));
        state.time = state
            .timing
            .as_ref()
            .and(drill.last())
            .map(|task| editor::TimePanel::open(task));
        state.time_since = now;
    }
    let station_shift = focus.map_or(0., |i| {
        focus_y - (body.top() + (i as f32 + 0.5) * pitch - y)
    });
    if let Some(root) = root {
        let (cards, down, base, most, card) =
            arrange_layer(v, &drill, root, field, pos2(center, focus_y), narrow);
        if let Some(time) = &state.time {
            // In the corner between the two lines, on the side with more room.
            let card = card.translate(base);
            let page = Rect::from_min_max(
                field.min + vec2(8.0, 8.0),
                body.max - vec2(16.0, TRAIL_ROOM + 8.0),
            );
            let gap = if narrow { 12.0 } else { PANEL_GAP };
            let (above, below) = (
                card.top() - gap - page.top(),
                page.bottom() - card.bottom() - gap,
            );
            let width = if narrow {
                page.width()
            } else {
                (page.right() - card.right() - gap).clamp(280.0, PANEL_WIDTH)
            };
            let left = if narrow {
                page.left()
            } else {
                (card.right() + gap).min(page.right() - width)
            };
            let most = above.max(below).max(220.0).min(page.height());
            let top = if above > below {
                card.top() - gap - time.height.min(most)
            } else {
                (card.bottom() + gap).min(page.bottom() - most)
            };
            state.time_at = Some(Rect::from_min_size(
                pos2(left, top.max(page.top())) - base,
                vec2(width, most),
            ));
        }
        let step = if key(egui::Key::ArrowDown) {
            98.0
        } else if key(egui::Key::ArrowUp) {
            -98.0
        } else {
            0.0
        };
        let moved = dominant + if down { pointer.y } else { pointer.x };
        state.layer_scroll += step - moved;
        if state.locate_pending
            && let Some((card, ..)) = cards.iter().find(|(c, ..)| matches!(c.entry, Entry::Task(task, _) if state.selected.as_deref() == Some(&task.id)))
        {
            let to = card.rect.max + base;
            state.layer_scroll = if down {
                to.y - body.bottom() + TRAIL_ROOM + 30.0
            } else {
                to.x - body.right() + 30.0
            };
        }
        state.locate_pending = false;
        state.layer_scroll = state.layer_scroll.clamp(0.0, most);
        resting = root.left() + base.x;
        camera = base
            - if down {
                vec2(0.0, state.layer_scroll)
            } else {
                vec2(state.layer_scroll, 0.0)
            };
        layer = cards;
    } else {
        camera.y = station_shift;
    }
    let shown = state.flight.look(camera, station_shift);
    state.deep = ui.ctx().animate_bool_with_time(
        ui.id().with("timeline-deep"),
        !drill.is_empty(),
        if v.reduced { 0.0 } else { LEAVE },
    );
    state.stamp(ui, v);

    // How far a level is from the last one; those further than one away recede.
    let far = |level: usize| level + 2 < drill.len();
    let stay = rows
        .iter()
        .enumerate()
        .flat_map(|(i, cards)| cards.iter().map(move |card| (card, i)))
        .map(|(card, i)| (card, at(i, card.rect)))
        .chain(layer.iter().map(|(card, ..)| (card, card.rect)))
        .filter_map(|(card, rect)| match card.entry {
            Entry::Task(task, _) => Some((task.id.as_str(), rect.translate(camera))),
            _ => None,
        })
        .collect();
    let lines: Vec<_> = (0..plans.len())
        .map(|i| {
            Rect::from_min_size(
                pos2(body.left(), body.top() + i as f32 * pitch - state.y),
                vec2(stage.width(), pitch),
            )
        })
        .collect();
    let near: Vec<_> = (0..plans.len())
        .map(|i| {
            ui.ctx().animate_bool_with_time(
                ui.id().with(("timeline-near", &plans[i].id)),
                plans[i].tasks.is_empty()
                    || focus == Some(i)
                    || (drill.is_empty()
                        && ui.is_enabled()
                        && ui.rect_contains_pointer(lines[i].translate(shown))),
                if v.reduced { 0.0 } else { 0.14 },
            )
        })
        .collect();
    let fade = (field.width() * 0.09)
        .clamp(28.0, 92.0)
        .min(resting - field.left() - 4.0)
        .max(16.0);
    let fade = ui.ctx().animate_value_with_time(
        ui.id().with("station-fade"),
        fade,
        if v.reduced { 0.0 } else { LEAVE },
    );
    state.clear = field.left() + fade * 0.9;
    let mut tracks = ui.new_child(egui::UiBuilder::new().max_rect(field));
    tracks.set_clip_rect(ui.clip_rect().intersect(field));
    let mut order: Vec<_> = (0..plans.len()).collect();
    order.sort_by_key(|i| focus == Some(*i));
    for i in order {
        // What goes back into a card passes under its row and over the others.
        if focus == Some(i) {
            leaving(ui, v, state, &plans, field, &stay);
        }
        for card in &rows[i] {
            let rect = at(i, card.rect).translate(camera);
            let id = match card.entry {
                Entry::Task(task, _) => Some(task.id.as_str()),
                Entry::Add(_) if !drill.is_empty() => continue,
                _ => None,
            };
            if id.is_some() && id == opened {
                continue;
            }
            let dim = focus.is_some_and(|index| index != i) || drill.len() > 1;
            // What lies under an opened level would show between its cards.
            let covered = dim
                && layer
                    .iter()
                    .any(|(c, ..)| c.rect.translate(camera).expand(12.0).intersects(rect));
            let key = ui.id().with((
                "timeline-covered",
                &plans[i].id,
                id,
                card.rect.left().round() as i32,
            ));
            let covered =
                ui.ctx()
                    .animate_bool_with_time(key, covered, if v.reduced { 0.0 } else { LEAVE });
            fly_card(
                &mut tracks,
                rect,
                card,
                (0, None),
                CardRender {
                    plan: plans[i],
                    v,
                    state,
                    action: &mut action,
                },
                CardLook {
                    dim,
                    vertical: true,
                    near: near[i],
                },
                1.0 - covered,
            );
        }
    }
    if focus.is_none() {
        leaving(ui, v, state, &plans, field, &stay);
    }
    if let (Some(root), Some(i)) = (root, focus) {
        // The children start out under the card they belong to; the cards on the way lie on top.
        let (heads, kids): (Vec<_>, Vec<_>) = layer.iter().partition(
            |(card, ..)| matches!(card.entry, Entry::Task(task, _) if path.contains(&task.id)),
        );
        for (card, level, order) in kids {
            let parent = Some(drill[*level].id.as_str());
            let down = level % 2 == 1 || narrow;
            let rect = card.rect.translate(camera);
            fly_card(
                &mut tracks,
                rect,
                card,
                (*order, parent),
                CardRender {
                    plan: plans[i],
                    v,
                    state,
                    action: &mut action,
                },
                CardLook {
                    dim: far(*level),
                    vertical: down,
                    near: 1.0,
                },
                1.0,
            );
        }
        let first = Card {
            entry: Entry::Task(drill[0], tone(drill[0], v.now)),
            rect: root,
        };
        for (card, level) in std::iter::once((&first, 0))
            .chain(heads.into_iter().map(|(card, level, _)| (card, level + 1)))
        {
            let down = level % 2 == 0 || narrow;
            fly_card(
                &mut tracks,
                card.rect.translate(camera),
                card,
                (0, None),
                CardRender {
                    plan: plans[i],
                    v,
                    state,
                    action: &mut action,
                },
                CardLook {
                    dim: far(level),
                    vertical: down,
                    near: 1.0,
                },
                1.0,
            );
        }
    }
    fade_station_edge(&tracks, field, fade, t.paper);
    // The panel comes out from its card and goes with the field.
    let slip = if narrow {
        vec2(0.0, -12.0)
    } else {
        vec2(-18.0, 0.0)
    };
    if let Some((mut time, at, since)) = state.time_gone.take()
        && !v.reduced
        && now - since < f64::from(LEAVE)
    {
        let gone = settle((now - since) as f32 / LEAVE);
        let mut ui = tracks.new_child(egui::UiBuilder::new().id_salt("time-gone").max_rect(field));
        ui.disable();
        ui.set_opacity(1.0 - gone);
        time.show(
            &mut ui,
            v,
            at.min + shown + slip * gone,
            at.width(),
            at.height(),
        );
        state.time_gone = Some((time, at, since));
    }
    if let Some((time, at)) = state.time.as_mut().zip(state.time_at) {
        let come = if v.reduced {
            1.0
        } else {
            settle((now - state.time_since) as f32 / LEAVE)
        };
        if come < 1.0 {
            ui.ctx().request_repaint();
        }
        let mut ui = tracks.new_child(egui::UiBuilder::new().id_salt("time").max_rect(field));
        ui.set_opacity(come);
        let set = time.show(
            &mut ui,
            v,
            at.min + shown + slip * (1.0 - come),
            at.width(),
            at.height(),
        );
        action = action.or(set);
    }
    if !drill.is_empty() {
        let foot = Rect::from_min_max(
            pos2(stage.left(), stage.bottom() - TRAIL_ROOM - 16.0),
            stage.max,
        );
        let mut mesh = egui::Mesh::default();
        for (y, color) in [
            (foot.top(), Color32::TRANSPARENT),
            (foot.center().y, t.paper),
            (foot.bottom(), t.paper),
        ] {
            mesh.colored_vertex(pos2(foot.left(), y), color);
            mesh.colored_vertex(pos2(foot.right(), y), color);
        }
        for n in [0, 2] {
            mesh.add_triangle(n, n + 1, n + 2);
            mesh.add_triangle(n + 1, n + 2, n + 3);
        }
        ui.painter().add(mesh);
    }
    let mut stations = ui.new_child(egui::UiBuilder::new().max_rect(station_rect));
    stations.set_clip_rect(ui.clip_rect().intersect(station_rect));
    for (i, plan) in plans.iter().enumerate() {
        if focus.is_some_and(|active| active != i) {
            continue;
        }
        // The label stays on the midline as a deeper card takes its parent's place.
        let r = lines[i]
            .with_max_x(station_rect.right())
            .translate(vec2(0.0, state.flight.station_shift));
        if body.intersects(r) {
            station(&stations, plan, i, r, v, state, near[i]);
        }
    }
    if let Some(i) = focus
        && trail(ui, stage, plans[i], &drill, t)
    {
        state.timing = None;
        state.back();
    }
    state.second_click(ui);
    let target = state.pointed.clone().or_else(|| state.selected.clone());
    if action.is_none()
        && let Some(task) = target.and_then(|id| v.snap.task(&id))
        && let Some(plan) = v.snap.plan_of(&task.id).map(|i| &v.snap.timelines[i])
    {
        let source = || Source::Task(task.id.clone());
        if key(egui::Key::Enter) && !state.path.contains(&task.id) {
            state.drill(plan, task);
        } else if key(egui::Key::E) {
            action = Some(Action::Edit(source()));
        } else if key(egui::Key::C) {
            action = Some(Action::Toggle(source()));
        } else if key(egui::Key::A) {
            action = Some(Action::Agent(Some(task.id.clone())));
        }
    }
    if state.plan.iter().chain(&state.path).ne(&place) {
        ui.ctx().request_repaint();
    }
    action
}
