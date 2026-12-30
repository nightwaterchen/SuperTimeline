use super::*;
use egui::{RichText, ScrollArea, TextEdit, scroll_area::ScrollBarVisibility};
use std::sync::mpsc::Receiver;
use super_timeline_rust::domain::{
    rest_day::{RegionMode, RestDaySettings, RestDayYearData},
    timeline_import::{self, PreparedImport},
};
use super_timeline_rust::storage::Workspace;

pub(super) enum Outcome {
    Keep,
    Close,
    Next(Action),
}
pub(super) struct Dialog {
    body: Body,
    plan_prompt: Option<assistant_ui::PromptPopup>,
    confirm: bool,
    problem: String,
    /// What the form held when it opened, to tell whether leaving would lose anything.
    before: Option<String>,
    /// Asking whether to give up what was typed, and what to do then.
    leaving: Option<Intent>,
    suspended_task: Option<Box<Dialog>>,
    start_task_after_plan: bool,
    reveal_plan: bool,
}
enum Body {
    Schedule(edit_schedule::Form),
    Task {
        plan: usize,
        parent: Option<String>,
        task: Task,
        input: String,
        annual: bool,
        review: assistant_ui::TaskReviewForm,
        /// Times on the day; none while a one-day item is still pending.
        slot: Option<place::Slot>,
    },
    Place(place::Form),
    Plan(Plan),
    Manage,
    Categories {
        cats: Vec<style::CategoryDef>,
        active: usize,
        adding: bool,
        new_name: String,
        new_color: usize,
        new_custom_color: Option<u32>,
        new_rules: style::CategoryRules,
        new_sub_name: String,
        removed_ids: Vec<String>,
    },
    Bill(FixedItem, String),
    Import {
        input: String,
        file: String,
        preview: Option<PreparedImport>,
        lines: Vec<String>,
        export_mode: bool,
        export_plan_idx: usize,
        export_notice: String,
        // One immutable export for the preview, clipboard and file in this dialog.
        export_json: Option<Result<String, String>>,
    },
    Assistant(assistant_ui::AssistantPanel),
    Settings {
        tab: u8,
        look: Look,
        dark: bool,
        rest: RestDaySettings,
        holiday_rx: Option<Receiver<Result<RestDayYearData, String>>>,
        fetched_holiday: Option<RestDayYearData>,
        holiday_status: String,
    },
}
enum Intent {
    Save,
    Delete,
    Cancel,
    Next(Action),
    Reload,
    FeedsDirty,
    Plan(Plan),
    NewPlanPrompt,
    NewPlanForTask,
    ReorderPlan(usize, isize),
    Preview,
}
fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}
pub(super) fn input(ui: &mut Ui, label: &str, value: &mut String) -> egui::Response {
    ui.label(
        RichText::new(label)
            .size(13.0)
            .color(ui.visuals().text_color().gamma_multiply(0.85)),
    );
    ui.add(
        TextEdit::singleline(value)
            .margin(egui::Margin::symmetric(10, 7))
            .desired_width(f32::INFINITY),
    )
}
/// The name of what is being edited. A new one is ready to be typed at once.
pub(super) fn name_input(ui: &mut Ui, label: &str, value: &mut String) {
    let response = input(ui, label, value);
    if value.is_empty()
        && ui
            .data_mut(|d| d.remove_temp::<bool>(first_field()))
            .is_some()
    {
        response.request_focus();
    }
}
fn first_field() -> egui::Id {
    egui::Id::new("editor-first-field")
}
pub(super) fn notes(ui: &mut Ui, value: &mut String) {
    ui.label(
        RichText::new("备注")
            .size(13.0)
            .color(ui.visuals().text_color().gamma_multiply(0.85)),
    );
    ui.add(
        TextEdit::multiline(value)
            .margin(egui::Margin::symmetric(10, 7))
            .desired_rows(2)
            .desired_width(f32::INFINITY),
    );
}
pub(super) fn color_dot(ui: &mut Ui, color: Color32, selected: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(24., 24.), Sense::click());
    ui.painter()
        .rect_filled(Rect::from_center_size(r.center(), vec2(18., 18.)), 5, color);
    if selected || resp.hovered() {
        ui.painter().rect_stroke(
            Rect::from_center_size(r.center(), vec2(22., 22.)),
            6,
            Stroke::new(
                if selected { 1.8_f32 } else { 1.0_f32 },
                ui.visuals().text_color(),
            ),
            StrokeKind::Inside,
        );
    }
    resp.clicked()
}
fn family_color_picker(
    ui: &mut Ui,
    t: Theme,
    cat: &style::CategoryDef,
    active_hex: &mut Option<String>,
    inherit: bool,
) -> Color32 {
    let family = cat.family(t.scheme);
    let cur_color = active_hex
        .as_deref()
        .map(|c| ink(c, t.scheme))
        .unwrap_or_else(|| cat.base_color(t.scheme));
    ui.horizontal_wrapped(|ui| {
        if inherit
            && widgets::pill_chip(
                ui,
                t,
                "跟随上级",
                active_hex.is_none(),
                None,
                cat.base_color(t.scheme),
            )
            .clicked()
        {
            *active_hex = None;
        }
        for c in family {
            let hex = widgets::hex_color(c);
            let is_sel = active_hex
                .as_deref()
                .is_some_and(|v| ink(v, t.scheme) == c || v.eq_ignore_ascii_case(&hex));
            if color_dot(ui, c, is_sel) {
                *active_hex = Some(hex);
            }
        }
        let mut pick = cur_color;
        if widgets::custom_color(ui, &mut pick).changed() {
            *active_hex = Some(widgets::hex_color(pick));
        }
    });
    active_hex
        .as_deref()
        .map(|c| ink(c, t.scheme))
        .unwrap_or_else(|| cat.base_color(t.scheme))
}
fn primary(ui: &mut Ui, label: &str, t: Theme) -> bool {
    widgets::action_button(ui, t, label, widgets::ButtonTone::Primary, true).clicked()
}
fn active_plan(s: &Snapshot, id: &str) -> Result<usize, String> {
    s.timelines
        .iter()
        .position(|p| p.id == id)
        .ok_or("找不到大类".into())
}
fn task_body(
    s: &Snapshot,
    dir: Option<&std::path::Path>,
    i: usize,
    parent: Option<String>,
    task: Task,
) -> Body {
    let annual = task
        .extra
        .get("annualFocus")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let mut path = vec![];
    let parent = if model::ancestry(&s.timelines[i].tasks, &task.id, &mut path) {
        path.iter().rev().nth(1).map(|t| t.id.clone())
    } else {
        parent
    };
    let review = assistant_ui::TaskReviewForm::from_task(&task, dir);
    Body::Task {
        plan: i,
        parent,
        input: task.range.input(),
        slot: place::Slot::of_task(&task),
        task,
        annual,
        review,
    }
}
fn suggested(grain: Grain, date: NaiveDate, c: &model::Constraint) -> String {
    let date = date.clamp(
        c.start.unwrap_or(NaiveDate::MIN),
        c.end.unwrap_or(NaiveDate::MAX),
    );
    match grain {
        Grain::None => String::new(),
        Grain::Year => date.year().to_string(),
        Grain::Month => date.format("%Y.%m").to_string(),
        Grain::Day => date.format("%Y.%m.%d").to_string(),
        Grain::Time => model::clock(c.min.max(540).min(c.max.saturating_sub(1))),
    }
}
/// When an item takes place: shared by its form and the panel beside its card.
#[allow(clippy::too_many_arguments)]
fn time_fields(
    ui: &mut Ui,
    t: Theme,
    s: &Snapshot,
    date: NaiveDate,
    plan_cat: &style::CategoryDef,
    (plan, parent): (usize, Option<&str>),
    grain: &mut Grain,
    when: &mut String,
    slot: &mut Option<place::Slot>,
) {
    let rules = plan_cat.rules;
    let cat_accent = plan_cat.base_color(t.scheme);
    let c = s.constraint(plan, parent);
    let grain_opts: Vec<(Grain, &str)> = std::iter::once(Grain::None)
        .chain(c.grains.iter().copied())
        .map(|g| (g, g.label()))
        .collect();
    ui.label(RichText::new("什么时候").size(12.0).color(t.muted));
    ui.add_space(3.0);
    if widgets::segmented_bar(ui, t, grain, &grain_opts, true, "task-grain") {
        let mut init = suggested(*grain, date, &c);
        if *grain == Grain::Time && rules.strict_time && !init.contains('—') {
            let st = model::minute(&init).unwrap_or(540);
            let en = (st + 60).min(1439);
            init = format!("{}—{}", model::clock(st), model::clock(en));
        }
        *when = init;
    }

    if *grain != Grain::None {
        ui.add_space(8.0);
        if *grain == Grain::Time {
            if rules.fuzzy_slots {
                let first = when
                    .split(['—', '-'])
                    .next()
                    .and_then(|x| model::minute(x.trim()))
                    .unwrap_or(540);
                let mut slot_cur = slot
                    .as_ref()
                    .filter(|s| s.still_fuzzy(first))
                    .and_then(|s| s.fuzzy.clone());
                if let Some(picked) =
                    widgets::cute_fuzzy_slot_cards(ui, t, &mut slot_cur, cat_accent)
                {
                    slot.get_or_insert_default().fuzzy = picked.map(str::to_owned);
                    if let Some(name) = picked {
                        let m = match name {
                            "上午" => 540u32,
                            "中午" => 720,
                            "下午" => 840,
                            _ => 1140,
                        };
                        *when = format!("{}—{}", model::clock(m), model::clock(m + 30));
                    }
                }
                ui.add_space(6.0);
            }
            if rules.pomodoro {
                if let Some(dur) = widgets::cute_pomodoro_pills(
                    ui,
                    t,
                    slot.as_ref().and_then(|s| s.pomo),
                    cat_accent,
                ) {
                    slot.get_or_insert_default().pomo = Some(dur);
                    let st = when
                        .split(['—', '-'])
                        .next()
                        .and_then(|x| model::minute(x.trim()))
                        .unwrap_or(540);
                    *when = format!(
                        "{}—{}",
                        model::clock(st),
                        model::clock((st + dur).min(1439))
                    );
                }
                ui.add_space(6.0);
            }
            let mut parts = when.split(['—', '-']);
            let cur_s = parts
                .next()
                .and_then(|x| model::minute(x.trim()))
                .unwrap_or(540) as i32;
            let cur_e = parts
                .next()
                .and_then(|x| model::minute(x.trim()))
                .map(|m| m as i32)
                .unwrap_or((cur_s + 60).min(1439));
            if let Some((ns, ne)) =
                widgets::cute_day_sky_bar(ui, t, cur_s, cur_e, false, cat_accent, "task-sky-time")
            {
                *when = format!("{}—{}", model::clock(ns as u32), model::clock(ne as u32));
            }
            ui.add_space(4.0);
        }

        let quick_now = date.and_hms_opt(13, 10, 0).unwrap();
        let quicks = model::quick_ranges(*grain, &c, quick_now, Some((372, 1098)));
        if !quicks.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for (label, qr) in &quicks {
                    if widgets::pill_chip(ui, t, label, false, None, cat_accent).clicked() {
                        let mut val = qr.input();
                        if *grain == Grain::Time && rules.strict_time && !val.contains('—') {
                            let st = model::minute(&val).unwrap_or(540);
                            let en = (st + 60).min(1439);
                            val = format!("{}—{}", model::clock(st), model::clock(en));
                        }
                        *when = val;
                    }
                }
            });
            ui.add_space(4.0);
        }

        ui.add(
            TextEdit::singleline(when)
                .margin(egui::Margin::symmetric(10, 7))
                .desired_width(f32::INFINITY),
        );
        let example = match *grain {
            Grain::Year => "例如 2026",
            Grain::Month => "例如 2026.09 或 2026.09—2026.12",
            Grain::Time if rules.strict_time => "要写明几点到几点，例如 09:30—11:00",
            Grain::Time => "例如 09:30 或 09:30—11:00",
            _ => "例如 2026.09.24 或 2026.09.24—2026.09.27",
        };
        ui.label(
            RichText::new(example)
                .size(12.0)
                .color(ui.visuals().text_color().gamma_multiply(0.7)),
        );
        // A one-day item stays pending until it meets its category's rule.
        if *grain == Grain::Day
            && place::needs_time(rules)
            && model::parse_input(Grain::Day, when, &c, date).is_ok_and(|r| r.start == r.end)
        {
            ui.add_space(8.0);
            let mut set = slot.is_some();
            if widgets::segmented_bar(
                ui,
                t,
                &mut set,
                &[(false, "时间待定"), (true, "排进当天")],
                true,
                "task-day-slot",
            ) {
                *slot = set.then(|| place::Slot::suggested(rules));
            }
            if let Some(slot) = slot {
                ui.add_space(6.0);
                slot.fields(ui, t, plan_cat);
            }
        }
    }
}

type Times = (Grain, String, Option<place::Slot>);
fn times(task: &Task) -> Times {
    (
        task.range.grain,
        task.range.input(),
        place::Slot::of_task(task),
    )
}

/// The time of the item whose level is open, set beside its card. A change is written as
/// soon as it is made; what is typed, when the field is left.
pub(super) struct TimePanel {
    pub id: String,
    /// As stored when last read, and as set here.
    was: Times,
    now: Times,
    /// What could not be written, and why.
    refused: Option<(Times, String)>,
    pub typing: bool,
    pub height: f32,
    /// Where it is on screen while there is more in it than fits.
    pub scrolls: Option<Rect>,
}

impl TimePanel {
    pub const PAD: f32 = 14.;
    pub fn open(task: &Task) -> Self {
        let was = times(task);
        Self {
            id: task.id.clone(),
            now: was.clone(),
            was,
            refused: None,
            typing: false,
            height: 250.,
            scrolls: None,
        }
    }
    /// Back to the stored time. Says whether something was given up that could not be written.
    pub fn give_up(&mut self) -> bool {
        self.now = self.was.clone();
        self.refused.take().is_some()
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        v: &View<'_>,
        at: Pos2,
        width: f32,
        most: f32,
    ) -> Option<Action> {
        let task = v.snap.task(&self.id)?;
        let plan = v.snap.plan_of(&self.id)?;
        if self.now == self.was {
            // Undone, or changed in another place.
            self.was = times(task);
            self.now = self.was.clone();
        }
        let t = v.theme;
        let mut path = vec![];
        model::ancestry(&v.snap.timelines[plan].tasks, &self.id, &mut path);
        let parent = path.iter().rev().nth(1).map(|t| t.id.as_str());
        let cat = &v.cats[place::plan_category(v.cats, &v.snap.timelines[plan])];
        let mut action = None;
        let ground = ui.painter().add(egui::Shape::Noop);
        let rect = Rect::from_min_size(at, vec2(width, self.height.min(most)));
        // Clicks between the controls do not fall through to the cards.
        ui.interact(rect, ui.id().with("time-panel"), Sense::click_and_drag());
        let inner = Rect::from_min_size(
            at + Vec2::splat(Self::PAD),
            vec2(width - 2. * Self::PAD, most - 2. * Self::PAD),
        );
        let mut body = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("time-panel", &self.id))
                .max_rect(inner),
        );
        let out = ScrollArea::vertical()
            .max_height(inner.height())
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
            .show(&mut body, |ui| {
                ui.set_width(inner.width());
                if let Some(id) = parent {
                    let hint = v.snap.describe_constraint(plan, id, v.date);
                    let pos = ui.cursor().right_top() + vec2(0., 1.);
                    ui.painter().text(
                        pos,
                        Align2::RIGHT_TOP,
                        hint,
                        FontId::proportional(12.),
                        t.muted,
                    );
                }
                let (grain, when, slot) = &mut self.now;
                time_fields(
                    ui,
                    t,
                    v.snap,
                    v.date,
                    cat,
                    (plan, parent),
                    grain,
                    when,
                    slot,
                );
                if let Some((_, reason)) = &self.refused {
                    let red = if t.dark {
                        Color32::from_rgb(255, 143, 124)
                    } else {
                        Color32::from_rgb(178, 58, 43)
                    };
                    ui.add_space(6.);
                    ui.label(
                        RichText::new(format!("没有保存：{reason}"))
                            .size(12.)
                            .color(red),
                    );
                }
                ui.add_space(10.);
                if widgets::action_button(ui, t, "更多设置…", widgets::ButtonTone::Secondary, true)
                    .on_hover_text("名称、颜色、备注、智能体、删除（E）")
                    .clicked()
                {
                    action = Some(Action::Edit(Source::Task(self.id.clone())));
                }
            });
        let height = out.content_size.y + 2. * Self::PAD;
        if (height - self.height).abs() > 0.5 {
            self.height = height;
            ui.ctx().request_repaint();
        }
        let rect = Rect::from_min_size(at, vec2(width, height.min(most)));
        self.scrolls = (height > most).then_some(rect);
        let stroke = Stroke::new(1_f32, t.hair);
        ui.painter().set(
            ground,
            egui::epaint::RectShape::new(rect, 14, t.paper, stroke, StrokeKind::Inside),
        );
        if !ui.is_enabled() {
            return None;
        }
        let ctx = ui.ctx();
        self.typing = ctx
            .memory(|m| m.focused())
            .is_some_and(|id| TextEdit::load_state(ctx, id).is_some());
        if self
            .refused
            .as_ref()
            .is_some_and(|(times, _)| *times != self.now)
        {
            self.refused = None;
        }
        let whole = !self.typing && ctx.dragged_id().is_none();
        if action.is_none() && whole && self.now != self.was && self.refused.is_none() {
            action = Some(Action::SaveTime);
        }
        action
    }
    pub fn save(&mut self, app: &mut Desktop, ctx: &egui::Context) {
        let s = app.state.snapshot();
        let Some((i, task)) = s.plan_of(&self.id).zip(s.task(&self.id)) else {
            return;
        };
        let mut body = task_body(s, app.store.root(), i, None, task.clone());
        if let Body::Task {
            task, input, slot, ..
        } = &mut body
        {
            (task.range.grain, *input, *slot) = self.now.clone();
        }
        match body.save(app, ctx, false) {
            Ok(()) => {
                if let Some(task) = app.state.snapshot().task(&self.id) {
                    self.was = times(task);
                    self.now = self.was.clone();
                }
            }
            Err(reason) => self.refused = Some((self.now.clone(), reason)),
        }
    }
}
pub(super) fn parse_amount(input: &str) -> Result<i64, String> {
    let invalid = "请输入非负金额，最多两位小数";
    let parts = input.trim().split_once('.').unwrap_or((input.trim(), ""));
    if parts.0.is_empty()
        || parts.1.len() > 2
        || ![parts.0, parts.1]
            .iter()
            .all(|v| v.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(invalid.into());
    }
    format!("{}{:0<2}", parts.0, parts.1)
        .parse()
        .map_err(|_| invalid.into())
}
impl Dialog {
    /// Whether it holds anything that is not saved yet.
    pub fn holds_input(&self) -> bool {
        !matches!(self.body, Body::Manage | Body::Assistant(_))
    }
    pub fn switch_export_mode(&mut self) {
        if let Body::Import { export_mode, .. } = &mut self.body {
            *export_mode = true;
        }
    }
    pub fn open_assistant_prompt_preview(&mut self) {
        if let Body::Assistant(panel) = &mut self.body {
            panel.open_prompt_preview();
        }
    }
    pub fn switch_settings_tab(&mut self, idx: u8) {
        if let Body::Settings { tab, .. } = &mut self.body {
            *tab = idx;
        }
    }
    pub fn select_category_index(&mut self, idx: usize) {
        if let Body::Categories {
            active,
            adding,
            cats,
            ..
        } = &mut self.body
            && !cats.is_empty()
        {
            *active = idx.min(cats.len() - 1);
            *adding = false;
        }
    }
    pub fn expand_task_review(&mut self) {
        if let Body::Task { review, .. } = &mut self.body {
            review.open = true;
        }
    }
    pub fn open(app: &Desktop, a: Action) -> Result<Option<Self>, String> {
        let start_task_after_plan = matches!(a, Action::NewYearPlan);
        let s = app.state.snapshot();
        let body = match a {
            Action::Edit(Source::Schedule(id, d)) => {
                let item = if id == data::DEFAULT_SLEEP_ID {
                    let mut s = Schedule::new(
                        data::DEFAULT_SLEEP_ID.into(),
                        "睡眠".into(),
                        planner::midnight(d) + Duration::minutes(22 * 60 + 30),
                        planner::midnight(d + Duration::days(1)) + Duration::minutes(7 * 60),
                        TimeCategory::Rest,
                    );
                    s.repeats = true;
                    s.span = ScheduleSpan::Day;
                    s.extra.insert("sleep".into(), true.into());
                    s
                } else {
                    data::schedule(s, &id)?.clone()
                };
                Body::Schedule(edit_schedule::Form::new(app, item, Some(d)))
            }
            Action::NewSchedule(d, cat, from, to) => {
                let cat_id = cat.name().to_owned();
                let mut item = Schedule::new(
                    uid(),
                    String::new(),
                    planner::midnight(d) + Duration::minutes(from.into()),
                    planner::midnight(d) + Duration::minutes(to.into()),
                    cat,
                );
                item.extra
                    .insert("categoryId".into(), cat_id.clone().into());
                let cats = style::read_categories(s, &app.look);
                let strict = cats
                    .iter()
                    .find(|c| c.id == cat_id)
                    .is_some_and(|c| c.rules.strict_time);
                if matches!(app.page, Page::Month | Page::Year) && !strict {
                    item.start = planner::midnight(d);
                    item.end = item.start + Duration::days(1);
                    item.extra.insert("allDay".into(), true.into());
                    if app.page == Page::Year {
                        item.span = ScheduleSpan::Year;
                        item.repeats = true;
                    }
                }
                Body::Schedule(edit_schedule::Form::new(app, item, None))
            }
            Action::NewScheduleIn(d, cat_id, from, to) => {
                let cats = style::read_categories(s, &app.look);
                let cat_def = cats.iter().find(|c| c.id == cat_id).unwrap_or(&cats[0]);
                let mut item = Schedule::new(
                    uid(),
                    String::new(),
                    planner::midnight(d) + Duration::minutes(from.into()),
                    planner::midnight(d) + Duration::minutes(to.into()),
                    cat_def.legacy(),
                );
                item.extra
                    .insert("categoryId".into(), cat_def.id.clone().into());
                if matches!(app.page, Page::Month | Page::Year) && !cat_def.rules.strict_time {
                    item.start = planner::midnight(d);
                    item.end = item.start + Duration::days(1);
                    item.extra.insert("allDay".into(), true.into());
                    if app.page == Page::Year {
                        item.span = ScheduleSpan::Year;
                        item.repeats = true;
                    }
                }
                Body::Schedule(edit_schedule::Form::new(app, item, None))
            }
            Action::Edit(Source::Task(id)) => {
                let i = s.plan_of(&id).ok_or("找不到时间线事项")?;
                task_body(s, app.store.root(), i, None, s.task(&id).unwrap().clone())
            }
            Action::NewTask(plan, parent) => {
                let i = active_plan(s, &plan)?;
                let c = s.constraint(i, parent.as_deref());
                // The year page settles things to a month.
                let month =
                    app.page == Page::Year && parent.is_none() && c.grains.contains(&Grain::Month);
                let g = if month {
                    Grain::Month
                } else {
                    *c.grains.last().unwrap_or(&Grain::None)
                };
                let range = model::parse_input(g, &suggested(g, app.date, &c), &c, app.date)
                    .unwrap_or_default();
                task_body(
                    s,
                    app.store.root(),
                    i,
                    parent,
                    Task {
                        id: uid(),
                        title: String::new(),
                        range,
                        color: None,
                        notes: String::new(),
                        completed: false,
                        children: vec![],
                        extra: Default::default(),
                    },
                )
            }
            Action::ManagePlans => Body::Manage,
            Action::Categories => {
                let cats = style::read_categories(s, &app.look);
                let adding = cats.len() < 6;
                Body::Categories {
                    cats,
                    active: 0,
                    adding,
                    new_name: String::new(),
                    new_color: 3,
                    new_custom_color: None,
                    new_rules: style::CategoryRules::default(),
                    new_sub_name: String::new(),
                    removed_ids: Vec::new(),
                }
            }
            Action::NewPlan | Action::NewYearPlan => {
                let cats = style::read_categories(s, &app.look);
                let selected = if app.page == Page::Year {
                    app.period.year.category.as_deref()
                } else {
                    None
                };
                let category = cats
                    .iter()
                    .find(|cat| Some(cat.id.as_str()) == selected)
                    .unwrap_or(&cats[0]);
                let scheme = app.look.scheme(app.state.preferences().dark);
                let mut extra = std::collections::BTreeMap::new();
                extra.insert("categoryId".into(), category.id.clone().into());
                extra.insert("pattern".into(), (category.pattern as u64).into());
                Body::Plan(Plan {
                    id: uid(),
                    title: String::new(),
                    color: widgets::hex_color(category.base_color(scheme)),
                    category: category.legacy().name().into(),
                    position: s
                        .timelines
                        .iter()
                        .map(|p| p.position)
                        .max()
                        .unwrap_or(-1)
                        .saturating_add(1),
                    tasks: vec![],
                    extra,
                })
            }
            Action::EditBill(id) | Action::Edit(Source::Bill(id, _)) => {
                let bill = s
                    .fixed_items
                    .iter()
                    .filter_map(Stored::parsed)
                    .find(|x| x.id == id)
                    .ok_or("找不到固定事项")?;
                Body::Bill(
                    bill.clone(),
                    format!("{}.{:02}", bill.amount_fen / 100, bill.amount_fen % 100),
                )
            }
            Action::Import => Body::Import {
                input: String::new(),
                file: String::new(),
                preview: None,
                lines: Vec::new(),
                export_mode: false,
                export_plan_idx: 0,
                export_notice: String::new(),
                export_json: None,
            },
            Action::Agent(id) => Body::Assistant(assistant_ui::AssistantPanel::open(app, id)),
            Action::Settings => Body::Settings {
                tab: 0,
                look: app.look.clone(),
                dark: app.state.preferences().dark,
                rest: app.state.preferences().rest_day_settings.clone(),
                holiday_rx: None,
                fetched_holiday: None,
                holiday_status: String::new(),
            },
            _ => return Err("这个操作没有编辑窗口".into()),
        };
        Ok(Some(Self {
            body,
            plan_prompt: None,
            confirm: false,
            problem: String::new(),
            before: None,
            leaving: None,
            suspended_task: None,
            start_task_after_plan,
            reveal_plan: false,
        }))
    }
    /// For screenshots: a new schedule with「每月 · 固定支出」picked.
    pub fn preview_fixed_expense(&mut self) {
        if let Body::Schedule(form) = &mut self.body {
            form.item.title = "物业费".into();
            form.item.repeats = true;
            form.item.span = ScheduleSpan::Month;
            form.bill = Some(("120".into(), 24, 2));
        }
    }
    pub fn place(form: place::Form) -> Self {
        Self {
            body: Body::Place(form),
            plan_prompt: None,
            confirm: false,
            problem: String::new(),
            before: None,
            leaving: None,
            suspended_task: None,
            start_task_after_plan: false,
            reveal_plan: false,
        }
    }
    fn title(&self, s: &Snapshot) -> (&'static str, Option<&'static str>, Option<&'static str>) {
        match &self.body {
            Body::Schedule(f) => {
                if f.item.id == data::DEFAULT_SLEEP_ID || data::schedule(s, &f.item.id).is_ok() {
                    ("编辑日程", Some("保存"), Some(f.delete_label()))
                } else {
                    ("新建日程", Some("创建"), None)
                }
            }
            Body::Task { task, .. } => {
                if s.task(&task.id).is_some() {
                    ("编辑时间线事项", Some("保存"), Some("删除事项和全部子项"))
                } else {
                    ("新增事项", Some("创建"), None)
                }
            }
            Body::Place(f) => (
                if f.is_new() {
                    "记一件待定"
                } else {
                    "排进日程"
                },
                Some("保存"),
                f.can_delete().then_some("删除这件待定"),
            ),
            Body::Plan(p) => {
                if active_plan(s, &p.id).is_ok() {
                    ("编辑大类", Some("保存"), Some("删除大类和全部事项"))
                } else {
                    ("新增大类", Some("创建"), None)
                }
            }
            Body::Bill(f, _) => {
                if s.fixed_items
                    .iter()
                    .filter_map(Stored::parsed)
                    .any(|b| b.id == f.id)
                {
                    ("编辑固定事项", Some("保存"), Some("删除每月固定事项"))
                } else {
                    ("每月固定事项", Some("创建"), None)
                }
            }
            Body::Manage => ("管理大类", None, None),
            Body::Categories { .. } => ("类别与规则", Some("保存"), None),
            Body::Settings { .. } => ("外观与工作区", Some("保存"), None),
            Body::Import {
                preview,
                export_mode,
                ..
            } => {
                if *export_mode {
                    ("导入 / 导出时间线", None, None)
                } else if preview.is_some() {
                    ("核对导入内容", Some("确认导入"), None)
                } else {
                    ("导入 / 导出时间线", Some("预览并检查"), None)
                }
            }
            Body::Assistant(_) => ("智能体", None, None),
        }
    }
    pub fn show(&mut self, ctx: &egui::Context, app: &mut Desktop) -> Result<Outcome, String> {
        let s = app.state.snapshot();
        let (title, ok, delete) = self.title(s);
        let t = app.look.theme(app.state.preferences().dark);
        let max_w = match self.body {
            Body::Assistant(_) => 420.,
            Body::Settings { .. } => 520.,
            Body::Schedule(_)
            | Body::Task { .. }
            | Body::Categories { .. }
            | Body::Plan(_)
            | Body::Manage => 508.,
            _ => 476.,
        };
        let w = (ctx.content_rect().width() - 66.).clamp(254., max_w);
        let mut action = None;
        // Size the dialog from the viewport and its purpose. Content changes
        // (recurrence, validation, delete confirmation) only affect the scroller.
        let screen = ctx.content_rect();
        let preferred = match self.body {
            Body::Plan(_) => 658.,
            Body::Manage => (210. + s.timelines.len() as f32 * 54.).min(580.),
            Body::Categories { .. } => 676.,
            Body::Schedule(_) => 692.,
            Body::Bill(..) => 578.,
            Body::Place(ref form) => form.height(),
            Body::Task { .. } => 664.,
            Body::Settings { .. } => 752.,
            Body::Import { .. } => 556.,
            Body::Assistant(ref panel) => panel.height(w),
        };
        let header = chrome::height(screen.width());
        let h = (screen.height() - header - 16.).min(preferred).max(180.);
        let top = ((screen.height() - h) / 2.).max(header);
        let origin = screen.min + vec2(((screen.width() - w - 40.) / 2.).round(), top.round());
        let id = egui::Id::new(("editor", title));
        let modal = egui::Modal::new(id)
            .area(
                egui::Area::new(id)
                    .kind(egui::UiKind::Modal)
                    .order(egui::Order::Foreground)
                    .sense(Sense::hover())
                    .fixed_pos(origin)
                    .default_size(vec2(w + 40., h))
                    .constrain(false)
                    .fade_in(false),
            )
            .frame(
                egui::Frame::new()
                    .inner_margin(19)
                    .fill(t.paper)
                    .corner_radius(10)
                    .stroke(Stroke::new(1_f32, t.hair)),
            )
            .show(ctx, |ui| {
                if self.plan_prompt.is_some() {
                    ui.disable();
                }
                ui.set_width(w);
                ui.set_min_height(h - 40.);
                let inner = Rect::from_min_size(ui.cursor().min, vec2(w, h - 40.));
                ui.heading(title);
                let message = if !self.problem.is_empty() {
                    self.problem.clone()
                } else if self.confirm {
                    format!("确认{}？", delete.unwrap_or_default())
                } else if self.leaving.is_some() {
                    "有改动还没保存，放弃吗？".to_owned()
                } else {
                    String::new()
                };
                let footer = Rect::from_min_size(inner.left_bottom() - vec2(0., 32.), vec2(w, 32.));
                let mut field_bottom = footer.top() - 14.;
                if !message.is_empty() {
                    let danger = if t.dark {
                        style::rgb(0xff9687)
                    } else {
                        style::rgb(0xaa3125)
                    };
                    let galley =
                        ui.painter()
                            .layout(message.clone(), FontId::proportional(14.), danger, w);
                    let height = galley.size().y.min(58.);
                    let note = Rect::from_min_size(
                        pos2(inner.left(), field_bottom - height),
                        vec2(w, height),
                    );
                    let mut status =
                        ui.new_child(egui::UiBuilder::new().id_salt("problem").max_rect(note));
                    status.set_clip_rect(note);
                    ScrollArea::vertical()
                        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
                        .max_height(height)
                        .show(&mut status, |ui| {
                            ui.colored_label(danger, &message);
                        });
                    field_bottom = note.top() - 8.;
                }
                let bounds = Rect::from_min_max(
                    pos2(inner.left(), ui.cursor().top() + 5.),
                    pos2(inner.right(), field_bottom),
                );
                let mut body =
                    ui.new_child(egui::UiBuilder::new().id_salt("fields").max_rect(bounds));
                body.set_clip_rect(bounds);
                let scroll = ScrollArea::vertical()
                    .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
                    .max_height(bounds.height())
                    .auto_shrink([false, false])
                    .show(&mut body, |ui| {
                        ui.set_width(w);
                        if self.before.is_none() {
                            ui.data_mut(|d| d.insert_temp(first_field(), true));
                        }
                        self.body.fields(
                            ui,
                            app,
                            t,
                            &mut action,
                            std::mem::take(&mut self.reveal_plan),
                        );
                        ui.data_mut(|d| d.remove::<bool>(first_field()));
                    });
                // Without a scroll bar, a fade at the bottom edge says there is more below.
                let below =
                    scroll.content_size.y - scroll.state.offset.y - scroll.inner_rect.height();
                if below > 1. {
                    let fade = Rect::from_min_max(
                        pos2(bounds.left(), bounds.bottom() - below.min(28.)),
                        bounds.max,
                    );
                    let mut mesh = egui::Mesh::default();
                    mesh.colored_vertex(fade.left_top(), Color32::TRANSPARENT);
                    mesh.colored_vertex(fade.right_top(), Color32::TRANSPARENT);
                    mesh.colored_vertex(fade.right_bottom(), t.paper);
                    mesh.colored_vertex(fade.left_bottom(), t.paper);
                    mesh.add_triangle(0, 1, 2);
                    mesh.add_triangle(0, 2, 3);
                    body.painter().add(mesh);
                }
                let mut controls =
                    ui.new_child(egui::UiBuilder::new().id_salt("footer").max_rect(footer));
                if self.leaving.is_some() && !self.confirm {
                    controls.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::action_button(
                                ui,
                                t,
                                "放弃改动",
                                widgets::ButtonTone::Danger,
                                true,
                            )
                            .clicked()
                            {
                                action = self.leaving.take();
                                self.before = Some(self.body.draft());
                            }
                            if widgets::action_button(
                                ui,
                                t,
                                "继续编辑",
                                widgets::ButtonTone::Secondary,
                                true,
                            )
                            .clicked()
                            {
                                self.leaving = None;
                            }
                        });
                    });
                } else if self.confirm {
                    controls.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::action_button(
                                ui,
                                t,
                                "确认删除",
                                widgets::ButtonTone::Danger,
                                true,
                            )
                            .clicked()
                            {
                                action = Some(Intent::Delete);
                            }
                            if widgets::action_button(
                                ui,
                                t,
                                "返回",
                                widgets::ButtonTone::Secondary,
                                true,
                            )
                            .clicked()
                            {
                                self.confirm = false;
                            }
                        });
                    });
                } else {
                    controls.horizontal(|ui| {
                        if delete.is_some()
                            && widgets::action_button(
                                ui,
                                t,
                                "删除",
                                widgets::ButtonTone::Danger,
                                true,
                            )
                            .clicked()
                        {
                            self.confirm = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(label) = ok
                                && (primary(ui, label, t)
                                    || ui.input_mut(|i| {
                                        i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)
                                    }))
                            {
                                action = Some(
                                    if matches!(&self.body, Body::Import { preview: None, .. }) {
                                        Intent::Preview
                                    } else {
                                        Intent::Save
                                    },
                                );
                            }
                            if widgets::action_button(
                                ui,
                                t,
                                if ok.is_some() { "取消" } else { "关闭" },
                                widgets::ButtonTone::Secondary,
                                true,
                            )
                            .clicked()
                            {
                                action = Some(Intent::Cancel);
                            }
                        });
                    });
                }
            });
        if let Some(popup) = &mut self.plan_prompt {
            if popup.show(ctx, t) {
                self.plan_prompt = None;
            }
            return Ok(Outcome::Keep);
        }
        let popup_was_open =
            matches!(&self.body, Body::Assistant(panel) if panel.has_prompt_popup());
        if let Body::Assistant(panel) = &mut self.body {
            panel.show_prompt_popup(ctx, t);
        }
        if self.before.is_none() {
            self.before = Some(self.body.draft());
        }
        if modal.should_close() && !popup_was_open {
            // Esc and a click outside are easily hit by accident; they step back from a
            // question first, and never throw away what was typed without asking.
            if self.leaving.is_some() || self.confirm {
                self.leaving = None;
                self.confirm = false;
            } else if self.before.as_ref() == Some(&self.body.draft()) {
                return Ok(self.finish_plan(None));
            } else {
                self.problem.clear();
                self.leaving = Some(Intent::Cancel);
            }
            return Ok(Outcome::Keep);
        }
        let Some(action) = action else {
            return Ok(Outcome::Keep);
        };
        self.problem.clear();
        if (matches!(action, Intent::Next(_))
            || (matches!(action, Intent::Cancel) && self.suspended_task.is_some()))
            && self.before.as_ref() != Some(&self.body.draft())
        {
            self.leaving = Some(action);
            return Ok(Outcome::Keep);
        }
        let result = match action {
            Intent::Cancel => Ok(self.finish_plan(None)),
            Intent::Next(a) => Ok(Outcome::Next(a)),
            Intent::NewPlanForTask => self.open_plan_for_task(app),
            Intent::Plan(p) => {
                self.body = Body::Plan(p);
                self.before = None;
                Ok(Outcome::Keep)
            }
            Intent::NewPlanPrompt => {
                if let Body::Plan(p) = &self.body {
                    self.plan_prompt = assistant_ui::PromptPopup::for_new_plan(app, &p.title);
                    ctx.request_repaint();
                }
                Ok(Outcome::Keep)
            }
            Intent::ReorderPlan(idx, dir) => {
                let mut snap = app.state.snapshot().clone();
                let target = idx as isize + dir;
                if target >= 0 && (target as usize) < snap.timelines.len() {
                    snap.timelines.swap(idx, target as usize);
                    for (i, p) in snap.timelines.iter_mut().enumerate() {
                        p.position = i as i32;
                    }
                    app.apply(ctx, Command::ReplaceSnapshot(snap))?;
                }
                Ok(Outcome::Keep)
            }
            Intent::Preview => self
                .body
                .preview(app.state.snapshot())
                .map(|_| Outcome::Keep),
            // Written elsewhere while the form was open: take that over, keep the form and
            // let the user save again knowing it.
            Intent::Save | Intent::Delete if let Ok(Some(found)) = app.store.outside() => {
                self.confirm = false;
                self.carry_over(app, ctx, found).map(|note| {
                    self.problem = note;
                    Outcome::Keep
                })
            }
            Intent::Save => self.save(app, ctx),
            Intent::Delete => self.body.save(app, ctx, true).map(|_| Outcome::Close),
            Intent::Reload => app.store.reload().map(|state| {
                app.replace_state(ctx, state);
                app.timeline = Default::default();
                Outcome::Close
            }),
            Intent::FeedsDirty => {
                app.events.feeds_dirty = true;
                Ok(Outcome::Keep)
            }
        };
        match result {
            Ok(o) => Ok(o),
            Err(e) => {
                self.problem = e;
                Ok(Outcome::Keep)
            }
        }
    }

    fn open_plan_for_task(&mut self, app: &Desktop) -> Result<Outcome, String> {
        let plan = Self::open(app, Action::NewPlan)?.ok_or("无法打开新增大类")?;
        self.suspended_task = Some(Box::new(std::mem::replace(self, plan)));
        Ok(Outcome::Keep)
    }

    fn save(&mut self, app: &mut Desktop, ctx: &egui::Context) -> Result<Outcome, String> {
        self.body.save(app, ctx, false)?;
        if let Body::Plan(plan) = &self.body {
            if self.start_task_after_plan {
                return Ok(Outcome::Next(Action::NewTask(plan.id.clone(), None)));
            }
            if self.suspended_task.is_some() {
                return Ok(self.finish_plan(active_plan(app.state.snapshot(), &plan.id).ok()));
            }
        }
        Ok(Outcome::Close)
    }

    fn finish_plan(&mut self, selected: Option<usize>) -> Outcome {
        let Some(mut task) = self.suspended_task.take() else {
            return Outcome::Close;
        };
        if let Some(selected) = selected
            && let Body::Task { plan, .. } = &mut task.body
        {
            *plan = selected;
            task.reveal_plan = true;
        }
        *self = *task;
        Outcome::Keep
    }

    fn carry_over(
        &mut self,
        app: &mut Desktop,
        ctx: &egui::Context,
        found: Workspace,
    ) -> Result<String, String> {
        if let Some(task) = &mut self.suspended_task
            && let Body::Task { plan, .. } = &mut task.body
        {
            let id = &app.state.snapshot().timelines[*plan].id;
            let at = active_plan(&found.snapshot, id)
                .map_err(|_| "原大类已在别处删除。请返回新增事项并选择其他大类。")?;
            let note = self.body.carry_over(app, ctx, found)?;
            *plan = at;
            return Ok(note);
        }
        self.body.carry_over(app, ctx, found)
    }
}

impl Body {
    /// Moves the form onto what another program wrote. Fails, leaving everything as it is,
    /// when what it edits is no longer there.
    fn carry_over(
        &mut self,
        app: &mut Desktop,
        ctx: &egui::Context,
        found: Workspace,
    ) -> Result<String, String> {
        const GONE: &str =
            "正在编辑的内容或它的上级已在别处删除，无法保存。需要的话先复制文字，再取消。";
        let (old, new) = (app.state.snapshot(), &found.snapshot);
        let clash =
            self.target(old, app.state.preferences()) != self.target(new, &found.preferences);
        let lost = |id: &str| old.task(id).is_some() && new.task(id).is_none();
        match self {
            Self::Task {
                plan, parent, task, ..
            } => {
                let gone = lost(&task.id) || parent.as_deref().is_some_and(lost);
                let at = new
                    .plan_of(&task.id)
                    .or_else(|| active_plan(new, &old.timelines[*plan].id).ok());
                *plan = at.filter(|_| !gone).ok_or(GONE)?;
            }
            Self::Plan(p) if active_plan(old, &p.id).is_ok() => {
                active_plan(new, &p.id).map_err(|_| GONE)?;
            }
            _ => {}
        }
        let state = app.store.adopt(found)?;
        app.replace_state(ctx, state);
        Ok(if clash {
            "这一条刚在别处改过。你填的还在，再点一次会覆盖那边的改动。"
        } else {
            "其他内容刚在别处更新，已经载入。你填的还在，再点一次就会生效。"
        }
        .into())
    }
    /// The stored state this form would overwrite, for comparing.
    fn target(&self, s: &Snapshot, prefs: &Preferences) -> String {
        let task = |id: &str| {
            s.task(id).map(|t| {
                let mut t = t.clone();
                // Saving keeps these as stored.
                t.children.clear();
                t.extra.remove("cover");
                t.extra.remove("updatedAt");
                t
            })
        };
        let cats = s.extra.get("categories");
        match self {
            Self::Task { task: t, .. } => format!("{:?}", task(&t.id)),
            Self::Schedule(form) => format!("{:?}", (data::schedule(s, &form.item.id), cats)),
            Self::Place(form) => match &form.key {
                Some(Source::Task(id)) => format!("{:?}", task(id)),
                Some(Source::Schedule(id, _)) => format!("{:?}", data::schedule(s, id)),
                _ => String::new(),
            },
            Self::Plan(p) => {
                let plan = s.timelines.iter().find(|o| o.id == p.id).cloned();
                format!(
                    "{:?}",
                    plan.map(|p| Plan {
                        tasks: Vec::new(),
                        ..p
                    })
                )
            }
            Self::Categories { .. } => format!("{cats:?}"),
            Self::Bill(b, _) => {
                format!(
                    "{:?}",
                    s.fixed_items
                        .iter()
                        .filter_map(Stored::parsed)
                        .find(|o| o.id == b.id)
                )
            }
            Self::Settings { .. } => format!("{prefs:?}"),
            Self::Import { .. } | Self::Manage | Self::Assistant(_) => String::new(),
        }
    }
    /// What the user has filled in, for comparing. Empty where every step saves itself.
    fn draft(&self) -> String {
        match self {
            Self::Schedule(form) => format!("{form:?}"),
            Self::Task {
                task,
                input,
                annual,
                review,
                slot,
                ..
            } => format!(
                "{:?}",
                (
                    task,
                    input,
                    annual,
                    slot,
                    review.status,
                    &review.actual_start,
                    &review.actual_end,
                    &review.skip_reason
                )
            ),
            Self::Place(form) => format!("{form:?}"),
            Self::Plan(plan) => format!("{plan:?}"),
            Self::Categories {
                cats,
                new_name,
                new_sub_name,
                ..
            } => format!("{:?}", (cats, new_name, new_sub_name)),
            Self::Bill(bill, amount) => format!("{:?}", (bill, amount)),
            Self::Import { input, .. } => input.clone(),
            Self::Settings {
                look, dark, rest, ..
            } => format!("{:?}", (look, dark, rest)),
            Self::Manage | Self::Assistant(_) => String::new(),
        }
    }
    fn fields(
        &mut self,
        ui: &mut Ui,
        app: &Desktop,
        t: Theme,
        intent: &mut Option<Intent>,
        reveal_plan: bool,
    ) {
        let s = app.state.snapshot();
        if matches!(
            self,
            Self::Schedule(_) | Self::Task { .. } | Self::Place(_) | Self::Bill(..)
        ) {
            // Examples and hints beside the fields are there to be read.
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Small, egui::FontId::proportional(12.));
        }
        match self {
            Self::Schedule(f) => f.fields(ui, app, t),
            Self::Place(f) => f.fields(ui, t),
            Self::Task {
                plan,
                parent,
                task,
                input: when,
                annual,
                review,
                slot,
            } => {
                review.show_impact_banner(ui, t);
                if app.page == Page::Year && parent.is_none() && s.task(&task.id).is_none() {
                    ui.label(RichText::new("放进哪个大类").size(12.0).color(t.muted));
                    ui.horizontal_wrapped(|ui| {
                        let cats = style::read_categories(s, &app.look);
                        for (i, p) in s.timelines.iter().enumerate() {
                            let color = cats[place::plan_category(&cats, p)].base_color(t.scheme);
                            if widgets::pill_chip(ui, t, &p.title, *plan == i, Some(color), color)
                                .clicked()
                            {
                                *plan = i;
                            }
                        }
                        if widgets::pill_chip(ui, t, "＋ 新增大类", false, None, t.muted).clicked()
                        {
                            *intent = Some(Intent::NewPlanForTask);
                        }
                    });
                    ui.add_space(6.0);
                }
                let p = &s.timelines[*plan];
                let cats = style::read_categories(s, &app.look);
                let plan_cat_id = p
                    .extra
                    .get("categoryId")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&p.category);
                let plan_cat = &cats[style::find_category_index(
                    &cats,
                    plan_cat_id,
                    TimeCategory::from_name(&p.category),
                )];
                let cat_accent = plan_cat.base_color(t.scheme);
                let mut context = format!("{}  ·  {}", p.title, plan_cat.name);
                if let Some(id) = parent {
                    if let Some(above) = s.task(id) {
                        context.push_str(&format!("  /  {}", above.title));
                    }
                    let hint = s.describe_constraint(*plan, id, app.date);
                    if !hint.is_empty() {
                        context.push_str(&format!("  ·  {hint}"));
                    }
                }
                let summary = ui.horizontal_wrapped(|ui| {
                    widgets::status_pill(ui, &context, cat_accent, t.dark);
                });
                if reveal_plan {
                    // Keep the selected plan and the draft immediately below it in view.
                    ui.scroll_to_rect_animation(
                        summary.response.rect.expand2(vec2(0., 52.)),
                        None,
                        egui::style::ScrollAnimation::none(),
                    );
                }
                ui.add_space(6.0);

                widgets::section_card(ui, t, "", None, |ui| {
                    name_input(ui, "事项名称", &mut task.title);
                    ui.add_space(8.0);
                    time_fields(
                        ui,
                        t,
                        s,
                        app.date,
                        plan_cat,
                        (*plan, parent.as_deref()),
                        &mut task.range.grain,
                        when,
                        slot,
                    );
                });

                ui.add_space(8.0);
                widgets::section_card(ui, t, "颜色、标记和备注", None, |ui| {
                    ui.label(RichText::new("颜色").size(12.0).color(t.muted));
                    ui.add_space(4.0);
                    family_color_picker(ui, t, plan_cat, &mut task.color, true);
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if widgets::inline_switch(
                            ui,
                            t,
                            "已完成",
                            &mut task.completed,
                            cat_accent,
                            app.look.reduced,
                        )
                        .changed()
                        {
                            review.sync_completed_checkbox(task.completed);
                        }
                        widgets::inline_switch(
                            ui,
                            t,
                            "年度重点",
                            annual,
                            t.today,
                            app.look.reduced,
                        );
                    });
                    widgets::card_divider(ui, t);
                    notes(ui, &mut task.notes);
                });

                ui.add_space(8.0);
                if app.store.touring && review.open {
                    ui.scroll_to_cursor_animation(
                        Some(egui::Align::TOP),
                        egui::style::ScrollAnimation::none(),
                    );
                }
                if review.show(ui, task, app.store.root(), t) {
                    *intent = Some(Intent::FeedsDirty);
                }
                if s.task(&task.id).is_some() {
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if app.page != Page::Timeline
                            && widgets::action_button(
                                ui,
                                t,
                                "定位到时间线",
                                widgets::ButtonTone::Secondary,
                                true,
                            )
                            .clicked()
                        {
                            *intent = Some(Intent::Next(Action::Locate(task.id.clone())));
                        }
                        if widgets::action_button(
                            ui,
                            t,
                            "＋ 新增子事项",
                            widgets::ButtonTone::Secondary,
                            true,
                        )
                        .clicked()
                        {
                            *intent = Some(Intent::Next(Action::NewTask(
                                p.id.clone(),
                                Some(task.id.clone()),
                            )));
                        }
                        if widgets::action_button(ui, t, "智能体", widgets::ButtonTone::Ghost, true)
                            .clicked()
                        {
                            *intent = Some(Intent::Next(Action::Agent(Some(task.id.clone()))));
                        }
                    });
                }
            }
            Self::Plan(p) => {
                name_input(ui, "大类名称", &mut p.title);
                ui.add_space(8.0);
                if app.store.root().is_some() && active_plan(s, &p.id).is_err() {
                    ui.horizontal_wrapped(|ui| {
                        if widgets::action_button(
                            ui,
                            t,
                            "查看智能体提示词",
                            widgets::ButtonTone::Secondary,
                            true,
                        )
                        .clicked()
                        {
                            *intent = Some(Intent::NewPlanPrompt);
                        }
                        ui.colored_label(t.muted, "让智能体帮你规划");
                    });
                    ui.add_space(8.0);
                }

                let cats = style::read_categories(s, &app.look);
                let cur_id = p
                    .extra
                    .get("categoryId")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| p.category.clone());
                let prev_idx = style::find_category_index(
                    &cats,
                    &cur_id,
                    TimeCategory::from_name(&p.category),
                );
                let mut picked_idx = prev_idx;

                // 1. 归属与规则卡片（与日界面顶层类别完全一致）
                widgets::section_card(
                    ui,
                    t,
                    "属于哪一类",
                    Some("决定它在日页的哪一栏，以及时间怎么填"),
                    |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (idx, c) in cats.iter().enumerate() {
                                let col = c.base_color(t.scheme);
                                if widgets::pill_chip(
                                    ui,
                                    t,
                                    &c.name,
                                    picked_idx == idx,
                                    Some(col),
                                    col,
                                )
                                .clicked()
                                {
                                    picked_idx = idx;
                                }
                            }
                        });
                        if picked_idx != prev_idx {
                            let next_cat = &cats[picked_idx];
                            p.color = widgets::hex_color(next_cat.base_color(t.scheme));
                            p.extra
                                .insert("pattern".into(), (next_cat.pattern as u64).into());
                        }
                        let chosen_cat = &cats[picked_idx];
                        p.category = chosen_cat.legacy().name().into();
                        p.extra
                            .insert("categoryId".into(), chosen_cat.id.clone().into());
                        ui.add_space(6.0);
                        widgets::category_rule_pills(
                            ui,
                            t,
                            chosen_cat.rules,
                            chosen_cat.base_color(t.scheme),
                        );
                    },
                );

                ui.add_space(8.0);

                // 2. 色彩与纹样卡片（与日界面「小类与纹样」完全一致：5阶色彩家族 + 自定义取色 + 18种无字纹样）
                let chosen_cat = &cats[picked_idx];
                widgets::section_card(
                    ui,
                    t,
                    "颜色和纹样",
                    Some("用在时间线和日页、周页的卡片上"),
                    |ui| {
                        let mut color_opt = Some(p.color.clone());
                        let active_color =
                            family_color_picker(ui, t, chosen_cat, &mut color_opt, false);
                        if let Some(hex) = color_opt {
                            p.color = hex;
                        }
                        ui.add_space(6.0);
                        let mut pat = p
                            .extra
                            .get("pattern")
                            .and_then(|v| v.as_u64())
                            .map(|v| v as usize % waves::PATTERN_COUNT)
                            .unwrap_or(chosen_cat.pattern);
                        style::pattern_grid(ui, t, active_color, &mut pat, app.look.reduced);
                        p.extra.insert("pattern".into(), (pat as u64).into());
                    },
                );

                ui.add_space(8.0);

                // 3. 排序位置卡片（圆润步进器，告别裸 DragValue）
                widgets::section_card(ui, t, "", None, |ui| {
                    widgets::setting_row(
                        ui,
                        t,
                        "时间线排序",
                        Some("数字越小，在时间线里越靠上"),
                        |ui| {
                            widgets::number_stepper(ui, t, &mut p.position, 0, 9999, "plan-pos");
                        },
                    );
                });
            }
            Self::Manage => {
                let cats = style::read_categories(s, &app.look);
                let total = s.timelines.len();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("共 {total} 个时间线大类"))
                            .size(12.0)
                            .color(t.muted),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::action_button(
                            ui,
                            t,
                            "＋ 新增大类",
                            widgets::ButtonTone::Primary,
                            true,
                        )
                        .clicked()
                        {
                            *intent = Some(Intent::Next(Action::NewPlan));
                        }
                    });
                });
                ui.add_space(8.0);
                let names = s.timelines.iter().map(|p| {
                    ui.painter()
                        .layout_no_wrap(p.title.clone(), week::bold(14.), t.ink)
                        .size()
                        .x
                });
                let roomy = ui.available_width() > 440.;
                // Tags line up after the longest name, where there is room for that.
                let name_width = names.fold(0., f32::max).min(ui.available_width() - 320.);
                for (idx, p) in s.timelines.iter().enumerate() {
                    let cat_id = p
                        .extra
                        .get("categoryId")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&p.category);
                    let cat_def = &cats[style::find_category_index(
                        &cats,
                        cat_id,
                        TimeCategory::from_name(&p.category),
                    )];
                    egui::Frame::new()
                        .fill(widgets::card_bg(t))
                        .corner_radius(9)
                        .inner_margin(egui::Margin::symmetric(12, 9))
                        .stroke(Stroke::new(1.0_f32, widgets::soft_border(t)))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let dot = ink(&p.color, t.scheme);
                                let (dr, _) =
                                    ui.allocate_exact_size(vec2(12., 12.), Sense::hover());
                                ui.painter().circle_filled(dr.center(), 5.0, dot);
                                let name = ui.label(
                                    RichText::new(&p.title)
                                        .size(14.)
                                        .family(egui::FontFamily::Name("bold".into()))
                                        .color(t.ink),
                                );
                                ui.add_space((name_width - name.rect.width()).max(0.));
                                widgets::status_pill(
                                    ui,
                                    &cat_def.name,
                                    cat_def.base_color(t.scheme),
                                    t.dark,
                                );
                                if roomy {
                                    ui.label(
                                        RichText::new(format!("{} 项", p.tasks.len()))
                                            .size(12.0)
                                            .color(t.muted),
                                    );
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if widgets::action_button(
                                            ui,
                                            t,
                                            "＋ 事项",
                                            widgets::ButtonTone::Secondary,
                                            true,
                                        )
                                        .clicked()
                                        {
                                            *intent = Some(Intent::Next(Action::NewTask(
                                                p.id.clone(),
                                                None,
                                            )));
                                        }
                                        if widgets::action_button(
                                            ui,
                                            t,
                                            "编辑",
                                            widgets::ButtonTone::Ghost,
                                            true,
                                        )
                                        .clicked()
                                        {
                                            *intent = Some(Intent::Plan(p.clone()));
                                        }
                                        if widgets::action_button(
                                            ui,
                                            t,
                                            "↓",
                                            widgets::ButtonTone::Ghost,
                                            idx + 1 < total,
                                        )
                                        .clicked()
                                        {
                                            *intent = Some(Intent::ReorderPlan(idx, 1));
                                        }
                                        if widgets::action_button(
                                            ui,
                                            t,
                                            "↑",
                                            widgets::ButtonTone::Ghost,
                                            idx > 0,
                                        )
                                        .clicked()
                                        {
                                            *intent = Some(Intent::ReorderPlan(idx, -1));
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(5.0);
                }
            }
            Self::Bill(b, amount) => {
                widgets::section_card(ui, t, "固定事项", None, |ui| {
                    name_input(ui, "固定事项名称", &mut b.name);
                    ui.add_space(6.0);
                    input(ui, "金额（元）", amount);
                    ui.add_space(6.0);
                    let cats = style::read_categories(s, &app.look);
                    let now = place::bill_category(&cats, b);
                    ui.horizontal_wrapped(|ui| {
                        for (i, cat) in cats.iter().enumerate() {
                            let c = cat.base_color(t.scheme);
                            if widgets::pill_chip(ui, t, &cat.name, i == now, Some(c), c).clicked()
                            {
                                b.extra.insert("categoryId".into(), cat.id.clone().into());
                            }
                        }
                    });
                });
                ui.add_space(8.0);
                widgets::section_card(
                    ui,
                    t,
                    "每月日期与提醒",
                    Some("无该日时自动按月末计"),
                    |ui| {
                        widgets::cute_calendar_day_stepper(
                            ui,
                            t,
                            &mut b.due_day,
                            &mut b.reminder_days,
                        );
                    },
                );
                ui.add_space(8.0);
                widgets::section_card(ui, t, "", None, |ui| {
                    notes(ui, &mut b.notes);
                });
            }
            Self::Import {
                input: source,
                file,
                preview,
                lines,
                export_mode,
                export_plan_idx,
                export_notice,
                export_json,
            } => {
                if preview.is_none() {
                    widgets::segmented_bar(
                        ui,
                        t,
                        export_mode,
                        &[(false, "导入标准 v1"), (true, "导出标准 v1")],
                        true,
                        "import-export-mode",
                    );
                    ui.add_space(10.0);
                }
                if *export_mode {
                    widgets::section_card(ui, t, "导出大类 JSON", None, |ui| {
                        if s.timelines.is_empty() {
                            ui.small("当前暂无大类可供导出。");
                        } else {
                            if *export_plan_idx >= s.timelines.len() {
                                *export_plan_idx = 0;
                                *export_json = None;
                            }
                            let cur_plan = &s.timelines[*export_plan_idx];
                            widgets::setting_row(ui, t, "选择导出大类", None, |ui| {
                                egui::ComboBox::from_id_salt("export-v1-plan")
                                    .selected_text(&cur_plan.title)
                                    .show_ui(ui, |ui| {
                                        for (idx, p) in s.timelines.iter().enumerate() {
                                            if ui
                                                .selectable_label(*export_plan_idx == idx, &p.title)
                                                .clicked()
                                                && *export_plan_idx != idx
                                            {
                                                *export_plan_idx = idx;
                                                *export_json = None;
                                                export_notice.clear();
                                            }
                                        }
                                    });
                            });
                            ui.add_space(6.0);
                            let export = export_json.get_or_insert_with(|| {
                                timeline_import::export_plan_v1(
                                    &s.timelines[*export_plan_idx],
                                    None,
                                    chrono::Local::now().fixed_offset(),
                                )
                            });
                            match export {
                                Ok(json_text) => {
                                    ui.horizontal_wrapped(|ui| {
                                        if widgets::action_button(
                                            ui,
                                            t,
                                            "复制标准 v1 JSON",
                                            widgets::ButtonTone::Primary,
                                            true,
                                        )
                                        .clicked()
                                        {
                                            ui.ctx().copy_text(json_text.clone());
                                            *export_notice =
                                                "已复制标准 v1 时间线 JSON 到剪贴板。".into();
                                        }
                                        if widgets::action_button(
                                            ui,
                                            t,
                                            "导出为 JSON 文件",
                                            widgets::ButtonTone::Secondary,
                                            true,
                                        )
                                        .clicked()
                                        {
                                            let default_name = format!(
                                                "{}-timeline.json",
                                                s.timelines[*export_plan_idx].title
                                            );
                                            if let Some(path) = rfd::FileDialog::new()
                                                .set_file_name(&default_name)
                                                .add_filter("时间线", &["json"])
                                                .save_file()
                                            {
                                                match std::fs::write(&path, json_text.as_bytes()) {
                                                    Ok(()) => {
                                                        *export_notice =
                                                            format!("已导出到 {}", path.display());
                                                    }
                                                    Err(e) => {
                                                        *export_notice = format!("保存失败：{e}");
                                                    }
                                                }
                                            }
                                        }
                                    });
                                    if !export_notice.is_empty() {
                                        ui.add_space(4.0);
                                        ui.colored_label(
                                            widgets::success_color(t),
                                            export_notice.as_str(),
                                        );
                                    }
                                    ui.add_space(6.0);
                                    ui.add(
                                        TextEdit::multiline(json_text)
                                            .desired_width(f32::INFINITY)
                                            .desired_rows(9)
                                            .interactive(false),
                                    );
                                }
                                Err(e) => {
                                    ui.colored_label(widgets::danger_color(t), e.as_str());
                                }
                            }
                        }
                    });
                } else if let Some(prepared) = preview.as_ref() {
                    let plan_title = prepared.plan_title.clone();
                    let item_count = prepared.record.item_count;
                    let trail = prepared.parent_trail.join(" / ");
                    let mut go_back = false;
                    widgets::section_card(ui, t, "导入校验通过", None, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{plan_title}   ·   共 {item_count} 项"))
                                    .strong(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if widgets::action_button(
                                        ui,
                                        t,
                                        "返回修改",
                                        widgets::ButtonTone::Secondary,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        go_back = true;
                                    }
                                },
                            );
                        });
                        if !trail.is_empty() {
                            ui.small(trail);
                        }
                        ui.small("所有事项已通过校验。导入后可用 Ctrl+Z 撤销。");
                        widgets::card_divider(ui, t);
                        for line in lines.iter() {
                            ui.label(line);
                        }
                    });
                    if go_back {
                        *preview = None;
                    }
                } else {
                    widgets::section_card(ui, t, "导入标准 v1 JSON", None, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if widgets::action_button(
                                ui,
                                t,
                                "选择 JSON 文件",
                                widgets::ButtonTone::Secondary,
                                true,
                            )
                            .clicked()
                                && let Some(path) = rfd::FileDialog::new()
                                    .add_filter("时间线", &["json"])
                                    .pick_file()
                            {
                                match std::fs::read_to_string(&path) {
                                    Ok(content) => {
                                        *file = path
                                            .file_name()
                                            .unwrap_or_default()
                                            .to_string_lossy()
                                            .into_owned();
                                        *source = content;
                                        lines.clear();
                                    }
                                    Err(e) => *lines = vec![format!("读取失败，{e}")],
                                }
                            }
                            if !file.is_empty() {
                                widgets::status_pill(ui, file.as_str(), t.cats[0], t.dark);
                            }
                        });
                        ui.add_space(6.0);
                        ui.add(
                            TextEdit::multiline(source)
                                .desired_width(f32::INFINITY)
                                .desired_rows(7)
                                .hint_text("粘贴标准 v1 时间线或智能体回复"),
                        );
                        for problem in lines.iter() {
                            ui.colored_label(widgets::danger_color(t), problem);
                        }
                    });
                }
            }
            Self::Assistant(panel) => panel.show(ui, t),
            Self::Settings {
                tab,
                look,
                dark,
                rest,
                holiday_rx,
                fetched_holiday,
                holiday_status,
            } => {
                if let Some(rx) = holiday_rx
                    && let Ok(res) = rx.try_recv()
                {
                    *holiday_rx = None;
                    match res {
                        Ok(data) => {
                            let rest_cnt = data.rest_days.len();
                            let work_cnt = data.workday_overrides.len();
                            *holiday_status = format!(
                                "已获取 {} {} 年节假日（休 {} 天，调休班 {} 天），点「保存」生效。",
                                data.region_code, data.year, rest_cnt, work_cnt
                            );
                            *fetched_holiday = Some(data);
                        }
                        Err(e) => *holiday_status = e,
                    }
                }

                widgets::segmented_bar(
                    ui,
                    t,
                    tab,
                    &[
                        (0u8, "外观配色"),
                        (1u8, "睡眠与节律"),
                        (2u8, "节假日与工作区"),
                    ],
                    true,
                    "settings-main-tabs",
                );
                ui.add_space(10.0);

                if *tab == 0 {
                    // 1. 外观与配色卡片
                    widgets::section_card(ui, t, "", None, |ui| {
                        widgets::theme_preview_picker(ui, t, look, dark);
                        widgets::card_divider(ui, t);
                        ui.label(RichText::new("背景").size(13.0).color(t.ink));
                        ui.add_space(5.0);
                        widgets::ground_cards(ui, t, look, *dark);
                        ui.add_space(8.0);
                        ui.label(RichText::new("配色").size(13.0).color(t.ink));
                        ui.add_space(5.0);
                        widgets::set_cards(ui, t, look, *dark);
                        widgets::card_divider(ui, t);
                        widgets::setting_row(
                            ui,
                            t,
                            "减弱动态",
                            Some("停用波点呼吸与平滑位移动画"),
                            |ui| {
                                let reduced_now = look.reduced;
                                widgets::toggle_switch(
                                    ui,
                                    t,
                                    &mut look.reduced,
                                    t.cats[0],
                                    reduced_now,
                                    "settings-reduced",
                                );
                            },
                        );
                        widgets::card_divider(ui, t);
                        ui.label(RichText::new("日程卡配色模式").size(13.0).color(t.ink));
                        ui.add_space(5.0);
                        widgets::color_mode_cards(ui, t, look, *dark);
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "类别纹样、色彩家族、排序与迁移可在日视图「新建类别」中配置。",
                            )
                            .size(12.0)
                            .color(t.muted),
                        );
                    });
                } else if *tab == 1 {
                    // 2. 可爱的睡眠与节律目标卡片
                    widgets::section_card(
                        ui,
                        t,
                        "睡眠与节律",
                        Some("拖动星月滑轨设定每日睡眠与关灯缓冲"),
                        |ui| {
                            widgets::cute_sleep_rhythm_card(
                                ui,
                                t,
                                look.reduced,
                                &mut look.target_sleep_minutes,
                                &mut look.prep_minutes,
                            );
                        },
                    );
                    ui.add_space(8.0);
                    widgets::section_card(ui, t, "日视图节律联动", None, |ui| {
                        ui.label(
                            RichText::new(
                                "日视图会自动将起床高度线对齐至前夜睡眠底边；若因早起日程压缩睡眠低于目标时长，新建休息日程时会温柔提醒补足日间小睡。",
                            )
                            .size(12.0)
                            .color(t.muted),
                        );
                    });
                } else {
                    // 3. 休息日与法定节假日卡片
                    widgets::section_card(ui, t, "休息日与法定节假日", None, |ui| {
                        widgets::setting_row(
                            ui,
                            t,
                            "法定节假日与调休",
                            Some("结合地区节假日历自动标记休 / 班"),
                            |ui| {
                                widgets::toggle_switch(
                                    ui,
                                    t,
                                    &mut rest.statutory_enabled,
                                    t.cats[0],
                                    look.reduced,
                                    "settings-statutory",
                                );
                            },
                        );
                        widgets::card_divider(ui, t);
                        widgets::setting_row(ui, t, "节假日地区", None, |ui| {
                            if widgets::segmented_bar(
                                ui,
                                t,
                                &mut rest.region_mode,
                                &[
                                    (RegionMode::Auto, "跟随系统"),
                                    (RegionMode::Manual, "手动指定"),
                                ],
                                false,
                                "settings-region-mode",
                            ) && rest.region_mode == RegionMode::Manual
                                && rest.manual_region_code.is_none()
                            {
                                rest.manual_region_code = Some("CN".into());
                            }
                        });
                        if rest.region_mode == RegionMode::Manual {
                            ui.add_space(6.0);
                            let regions = [
                                ("CN", "中国大陆 (CN)"),
                                ("HK", "中国香港 (HK)"),
                                ("TW", "中国台湾 (TW)"),
                                ("JP", "日本 (JP)"),
                                ("US", "美国 (US)"),
                                ("GB", "英国 (GB)"),
                            ];
                            let cur_code = rest
                                .manual_region_code
                                .as_deref()
                                .unwrap_or("CN")
                                .to_owned();
                            let cur_label = regions
                                .iter()
                                .find(|(c, _)| *c == cur_code.as_str())
                                .map(|(_, l)| *l)
                                .unwrap_or("中国大陆 (CN)");
                            widgets::setting_row(ui, t, "选择国家或地区", None, |ui| {
                                egui::ComboBox::from_id_salt("settings-region-select")
                                    .selected_text(cur_label)
                                    .width(156.0)
                                    .show_ui(ui, |ui| {
                                        for (code, label) in regions {
                                            if ui
                                                .selectable_label(cur_code.as_str() == code, label)
                                                .clicked()
                                            {
                                                rest.manual_region_code = Some(code.into());
                                            }
                                        }
                                    });
                            });
                        }
                        widgets::card_divider(ui, t);
                        ui.label(RichText::new("每周休息日").size(13.0).color(t.ink));
                        ui.add_space(5.0);
                        widgets::weekday_beads(ui, t, &mut rest.weekly_rest_weekdays, t.cats[0]);
                        widgets::card_divider(ui, t);
                        let sys_loc = (!app.store.demo())
                            .then(super_timeline_rust::platform::system_locale)
                            .flatten();
                        let eff_region = rest.region_code(sys_loc.as_deref());
                        let cur_year = app.date.year();
                        let cached_exists = fetched_holiday.is_some()
                            || app
                                .state
                                .preferences()
                                .holiday_cache
                                .values()
                                .any(|r| r.region_code == eff_region && r.year == cur_year);
                        let fetching = holiday_rx.is_some();
                        ui.horizontal(|ui| {
                            if cached_exists {
                                widgets::status_pill(
                                    ui,
                                    &format!("已缓存 {eff_region} {cur_year}"),
                                    widgets::success_color(t),
                                    t.dark,
                                );
                            } else {
                                widgets::status_pill(
                                    ui,
                                    &format!("{eff_region} {cur_year} 未缓存"),
                                    t.muted,
                                    t.dark,
                                );
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let label = if fetching {
                                    "正在获取…".to_owned()
                                } else {
                                    "联网更新节假日".to_owned()
                                };
                                if widgets::action_button(
                                    ui,
                                    t,
                                    &label,
                                    widgets::ButtonTone::Secondary,
                                    !fetching && !app.store.demo(),
                                )
                                .clicked()
                                {
                                    let (tx, rx) = std::sync::mpsc::channel();
                                    *holiday_rx = Some(rx);
                                    *holiday_status = format!(
                                        "正在联网获取 {eff_region} {cur_year} 年节假日（零 token）…"
                                    );
                                    let ctx_clone = ui.ctx().clone();
                                    let reg = eff_region.clone();
                                    std::thread::spawn(move || {
                                        let res = super_timeline_rust::platform::fetch_holiday_year(
                                            &reg, cur_year,
                                        );
                                        let _ = tx.send(res);
                                        ctx_clone.request_repaint();
                                    });
                                }
                            });
                        });
                        if !holiday_status.is_empty() {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(holiday_status.as_str())
                                    .size(12.0)
                                    .color(t.muted),
                            );
                        }
                    });

                    ui.add_space(10.0);

                    // 4. 工作区维护（克制收纳，告别底部平铺大按钮）
                    widgets::section_card(ui, t, "工作区维护", None, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if widgets::action_button(
                                ui,
                                t,
                                "恢复默认外观",
                                widgets::ButtonTone::Secondary,
                                true,
                            )
                            .clicked()
                            {
                                *look = Look::default();
                            }
                            if widgets::action_button(
                                ui,
                                t,
                                if app.store.root().is_none() {
                                    "重置演示"
                                } else {
                                    "重新载入"
                                },
                                widgets::ButtonTone::Secondary,
                                true,
                            )
                            .clicked()
                            {
                                *intent = Some(Intent::Reload);
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(if app.store.root().is_none() {
                                "临时演示，关闭后不保存。"
                            } else if app.store.demo() {
                                "演示数据单独保存。可在右上角的更多菜单中退出演示。"
                            } else {
                                "日出、日落和月升按本机时区参考位置估算。"
                            })
                            .size(12.0)
                            .color(t.muted),
                        );
                    });
                }
            }
            Self::Categories {
                cats,
                active,
                adding,
                new_name,
                new_color,
                new_custom_color,
                new_rules,
                new_sub_name,
                removed_ids,
            } => {
                let mut picked: Option<usize> = None;
                ui.horizontal_wrapped(|ui| {
                    for (idx, cat) in cats.iter().enumerate() {
                        let c = cat.base_color(t.scheme);
                        let selected = !*adding && idx == *active;
                        if widgets::pill_chip(ui, t, &cat.name, selected, Some(c), c).clicked() {
                            picked = Some(idx);
                        }
                    }
                    // A name typed here is saved too, so it stays in sight on the other tabs.
                    let new = match new_name.trim() {
                        name if !name.is_empty() && !*adding => format!("＋ {name}"),
                        _ => "＋ 新建类别".to_owned(),
                    };
                    if cats.len() < 6
                        && widgets::pill_chip(ui, t, &new, *adding, None, t.cats[0]).clicked()
                    {
                        *adding = true;
                    }
                });
                if let Some(idx) = picked {
                    *active = idx;
                    *adding = false;
                }
                ui.add_space(8.0);
                if *adding {
                    widgets::section_card(ui, t, "创建新顶层类别", None, |ui| {
                        input(ui, "新类别名称", new_name);
                        ui.add_space(8.0);
                        let cur_new_col = new_custom_color
                            .map(|raw| style::adapt_color(raw, t.dark))
                            .unwrap_or_else(|| {
                                Look::palette(t.scheme)[*new_color % style::COLORS.len()]
                            });
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("基准主色").size(12.0).color(t.muted));
                            for (i, c) in Look::palette(t.scheme).into_iter().enumerate() {
                                if color_dot(ui, c, new_custom_color.is_none() && *new_color == i) {
                                    *new_color = i;
                                    *new_custom_color = None;
                                }
                            }
                            let mut pick = cur_new_col;
                            if widgets::custom_color(ui, &mut pick).changed() {
                                *new_custom_color = Some(style::pack_rgb(pick));
                            }
                        });
                        widgets::card_divider(ui, t);
                        edit_schedule::Form::rule_switches(ui, t, new_rules, app.look.reduced);
                        ui.add_space(10.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let can_add = !new_name.trim().is_empty() && cats.len() < 6;
                            if widgets::action_button(
                                ui,
                                t,
                                "继续设小类",
                                widgets::ButtonTone::Secondary,
                                can_add,
                            )
                            .clicked()
                            {
                                let id = format!("cat-{}", uuid::Uuid::new_v4().simple());
                                let mut def = style::CategoryDef {
                                    id,
                                    name: new_name.trim().to_owned(),
                                    color_index: *new_color,
                                    custom_color: *new_custom_color,
                                    pattern: 0,
                                    rules: *new_rules,
                                    subs: Vec::new(),
                                };
                                def.pattern = def.preset_pattern(cats.len());
                                cats.push(def);
                                *active = cats.len() - 1;
                                new_name.clear();
                                *new_custom_color = None;
                                *adding = false;
                            }
                        });
                    });
                } else if !cats.is_empty() {
                    let cur = (*active).min(cats.len() - 1);
                    *active = cur;
                    let mut move_dir: Option<isize> = None;
                    let mut reset_presets = false;
                    let mut delete_current = false;
                    let cat_count = cats.len();
                    let is_custom_cat =
                        !matches!(cats[cur].id.as_str(), "self" | "social" | "rest")
                            && cat_count > 1;
                    {
                        let cat = &mut cats[cur];
                        widgets::section_card(ui, t, "类别与规则", None, |ui| {
                            ui.horizontal(|ui| {
                                ui.add(
                                    TextEdit::singleline(&mut cat.name)
                                        .margin(egui::Margin::symmetric(10, 6))
                                        .desired_width(148.0),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if widgets::action_button(
                                            ui,
                                            t,
                                            "恢复预设",
                                            widgets::ButtonTone::Ghost,
                                            true,
                                        )
                                        .clicked()
                                        {
                                            reset_presets = true;
                                        }
                                        if is_custom_cat
                                            && widgets::action_button(
                                                ui,
                                                t,
                                                "删除迁出",
                                                widgets::ButtonTone::Danger,
                                                true,
                                            )
                                            .clicked()
                                        {
                                            delete_current = true;
                                        }
                                        if widgets::action_button(
                                            ui,
                                            t,
                                            "↓",
                                            widgets::ButtonTone::Secondary,
                                            cur + 1 < cat_count,
                                        )
                                        .clicked()
                                        {
                                            move_dir = Some(1);
                                        }
                                        if widgets::action_button(
                                            ui,
                                            t,
                                            "↑",
                                            widgets::ButtonTone::Secondary,
                                            cur > 0,
                                        )
                                        .clicked()
                                        {
                                            move_dir = Some(-1);
                                        }
                                    },
                                );
                            });
                            widgets::card_divider(ui, t);
                            let base_now = cat.base_color(t.scheme);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("大类主色").size(12.0).color(t.muted));
                                for (i, c) in Look::palette(t.scheme).into_iter().enumerate() {
                                    let is_on = cat.custom_color.is_none() && cat.color_index == i;
                                    if color_dot(ui, c, is_on) {
                                        cat.color_index = i;
                                        cat.custom_color = None;
                                    }
                                }
                                let mut pick = base_now;
                                if widgets::custom_color(ui, &mut pick).changed() {
                                    cat.custom_color = Some(style::pack_rgb(pick));
                                }
                            });
                            widgets::card_divider(ui, t);
                            edit_schedule::Form::rule_switches(
                                ui,
                                t,
                                &mut cat.rules,
                                app.look.reduced,
                            );
                            widgets::card_divider(ui, t);
                            let base = cat.base_color(t.scheme);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("下属小类").size(12.0).color(t.muted));
                                let mut remove_sub: Option<usize> = None;
                                for (si, sub) in cat.subs.iter().enumerate() {
                                    let sub_c = cat.sub_color(sub, t.scheme);
                                    if widgets::pill_chip(
                                        ui,
                                        t,
                                        &format!("{} ×", sub.name),
                                        false,
                                        Some(sub_c),
                                        sub_c,
                                    )
                                    .on_hover_text("点击移除此小类")
                                    .clicked()
                                    {
                                        remove_sub = Some(si);
                                    }
                                }
                                if let Some(si) = remove_sub {
                                    cat.subs.remove(si);
                                }
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.add(
                                    TextEdit::singleline(new_sub_name)
                                        .hint_text("添加新小类名称")
                                        .margin(egui::Margin::symmetric(8, 5))
                                        .desired_width(156.0),
                                );
                                if widgets::action_button(
                                    ui,
                                    t,
                                    "＋ 添加小类",
                                    widgets::ButtonTone::Secondary,
                                    !new_sub_name.trim().is_empty(),
                                )
                                .clicked()
                                {
                                    let nth = cat.subs.len() + 1;
                                    let pat = cat.preset_pattern(nth);
                                    cat.subs.push(style::SubCategory {
                                        id: format!("sub-{}", uuid::Uuid::new_v4().simple()),
                                        name: new_sub_name.trim().to_owned(),
                                        pattern: pat,
                                        shade: nth % 5,
                                        custom_color: None,
                                    });
                                    new_sub_name.clear();
                                }
                            });
                            widgets::card_divider(ui, t);
                            style::pattern_grid(ui, t, base, &mut cat.pattern, app.look.reduced);
                        });
                    }
                    if let Some(dir) = move_dir {
                        let target = (cur as isize + dir) as usize;
                        cats.swap(cur, target);
                        *active = target;
                    } else if delete_current {
                        let removed = cats.remove(cur);
                        removed_ids.push(removed.id);
                        *active = 0;
                    } else if reset_presets {
                        for c in cats.iter() {
                            if !matches!(c.id.as_str(), "self" | "social" | "rest") {
                                removed_ids.push(c.id.clone());
                            }
                        }
                        *cats = style::default_categories(&app.look);
                        *active = 0;
                    }
                }
            }
        }
    }
    fn preview(&mut self, snap: &Snapshot) -> Result<(), String> {
        let Self::Import {
            input,
            file,
            preview,
            lines,
            ..
        } = self
        else {
            unreachable!()
        };
        lines.clear();
        let checked = timeline_import::decode_import(input.as_bytes()).and_then(|doc| {
            timeline_import::preview_import(snap, &doc, chrono::Local::now().fixed_offset(), file)
        });
        match checked {
            Err(errors) => {
                lines.extend(errors.iter().map(ToString::to_string));
                Err(format!("发现 {} 处问题，尚未导入", errors.len()))
            }
            Ok(prepared) => {
                let mut candidate = snap.clone();
                prepared.clone().apply(&mut candidate)?;
                fn collect(lines: &mut Vec<String>, items: &[Task], id: &str, indent: usize) {
                    for t in items {
                        if t.extra.get("importId").and_then(|x| x.as_str()) == Some(id) {
                            lines.push(format!(
                                "{}{}    {}",
                                "　".repeat(indent),
                                t.range.input(),
                                t.title
                            ));
                        }
                        collect(lines, &t.children, id, indent + 1);
                    }
                }
                let p = active_plan(&candidate, &prepared.record.plan_id)?;
                collect(lines, &candidate.timelines[p].tasks, &prepared.record.id, 0);
                *preview = Some(prepared);
                Ok(())
            }
        }
    }

    fn save(&self, app: &mut Desktop, ctx: &egui::Context, delete: bool) -> Result<(), String> {
        let mut snap = app.state.snapshot().clone();
        match self {
            Self::Schedule(f) => f.save(&mut snap, delete)?,
            Self::Place(f) => f.save(&mut snap, delete)?,
            Self::Task {
                plan,
                parent,
                task,
                input,
                annual,
                review,
                slot,
            } => {
                if delete {
                    if !model::remove(&mut snap.timelines[*plan].tasks, &task.id) {
                        return Err("找不到事项".into());
                    }
                } else {
                    let mut draft = task.clone();
                    review.apply_to_task(&mut draft)?;
                    let c = snap.constraint(*plan, parent.as_deref());
                    if snap.task(&task.id).is_none_or(|old| {
                        old.range.grain != draft.range.grain || old.range.input() != *input
                    }) {
                        draft.range = model::parse_input(draft.range.grain, input, &c, app.date)?;
                    }
                    let cats = style::read_categories(&snap, &app.look);
                    let p = &snap.timelines[*plan];
                    let plan_cat_id = p
                        .extra
                        .get("categoryId")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&p.category);
                    let plan_cat = &cats[style::find_category_index(
                        &cats,
                        plan_cat_id,
                        TimeCategory::from_name(&p.category),
                    )];
                    if draft.range.grain == Grain::Time
                        && plan_cat.rules.strict_time
                        && draft.range.end_time.is_none()
                    {
                        return Err("这一类要写明几点到几点，例如 09:30—11:00".into());
                    }
                    let mut slot = slot.clone();
                    match draft.range.grain {
                        Grain::Day if draft.range.start == draft.range.end => match &slot {
                            Some(slot) => slot.write(&mut draft, plan_cat)?,
                            None => {
                                draft.range.start_time = None;
                                draft.range.end_time = None;
                            }
                        },
                        Grain::Time => {
                            if let Some(slot) = &mut slot
                                && !slot.still_fuzzy(draft.range.first_minute())
                            {
                                slot.fuzzy = None;
                            }
                        }
                        _ => slot = None,
                    }
                    let rules = plan_cat.rules;
                    let saved_extra = draft.extra.clone();
                    snap.save_task(*plan, parent.as_deref(), draft)?;
                    if let Some(saved) = model::find_mut(&mut snap.timelines[*plan].tasks, &task.id)
                    {
                        if let Some(sess_meta) = saved_extra.get("assistantSession") {
                            saved
                                .extra
                                .insert("assistantSession".into(), sess_meta.clone());
                        } else {
                            saved.extra.remove("assistantSession");
                        }
                        place::Slot::write_extra(slot.as_ref(), &mut saved.extra, rules);
                        if *annual {
                            saved.extra.insert("annualFocus".into(), true.into());
                        } else {
                            saved.extra.remove("annualFocus");
                        }
                    }
                }
            }
            Self::Plan(p) => {
                if delete {
                    snap.timelines.retain(|other| other.id != p.id);
                } else {
                    let mut plan = p.clone();
                    plan.title = plan.title.trim().into();
                    if plan.title.is_empty() {
                        return Err("请填写大类名称".into());
                    }
                    if snap
                        .timelines
                        .iter()
                        .any(|o| o.id != plan.id && o.title.trim() == plan.title)
                    {
                        return Err("大类名称已存在".into());
                    }
                    if let Ok(i) = active_plan(&snap, &p.id) {
                        // The form is about the plan itself; its items may have moved on.
                        plan.tasks = snap.timelines.remove(i).tasks;
                    }
                    snap.timelines.insert(
                        (plan.position.max(0) as usize).min(snap.timelines.len()),
                        plan,
                    );
                    for (index, p) in snap.timelines.iter_mut().enumerate() {
                        p.position = index as i32;
                    }
                }
            }
            Self::Bill(b, amount) => {
                if delete {
                    snap.fixed_items
                        .retain(|o| o.parsed().is_none_or(|o| o.id != b.id));
                } else {
                    let mut bill = b.clone();
                    bill.name = bill.name.trim().into();
                    if bill.name.is_empty() {
                        return Err("请填写固定事项名称".into());
                    }
                    bill.amount_fen = parse_amount(amount)?;
                    if let Some(old) = snap
                        .fixed_items
                        .iter_mut()
                        .filter_map(Stored::parsed_mut)
                        .find(|o| o.id == bill.id)
                    {
                        *old = bill
                    } else {
                        snap.fixed_items.push(Stored::Parsed(bill))
                    }
                }
            }
            Self::Categories {
                cats,
                new_name,
                new_color,
                new_custom_color,
                new_rules,
                removed_ids,
                ..
            } => {
                let mut next_cats = cats.clone();
                if !new_name.trim().is_empty() && next_cats.len() < 6 {
                    let id = format!("cat-{}", uuid::Uuid::new_v4().simple());
                    let mut def = style::CategoryDef {
                        id,
                        name: new_name.trim().to_owned(),
                        color_index: *new_color,
                        custom_color: *new_custom_color,
                        pattern: 0,
                        rules: *new_rules,
                        subs: Vec::new(),
                    };
                    def.pattern = def.preset_pattern(next_cats.len());
                    next_cats.push(def);
                }
                if next_cats.iter().any(|c| c.name.trim().is_empty()) {
                    return Err("类别名称不能为空".into());
                }
                style::write_categories(&mut snap, &next_cats);
                if !removed_ids.is_empty()
                    && let Some(fallback) = next_cats.first()
                {
                    let fallback_id = fallback.id.clone();
                    let fallback_legacy = fallback.legacy();
                    for sched in snap.schedules.iter_mut().filter_map(Stored::parsed_mut) {
                        if sched
                            .extra
                            .get("categoryId")
                            .and_then(|v| v.as_str())
                            .is_some_and(|cid| removed_ids.iter().any(|r| r == cid))
                        {
                            sched.category = fallback_legacy;
                            sched
                                .extra
                                .insert("categoryId".into(), fallback_id.clone().into());
                            sched.extra.remove("subCategoryId");
                        }
                    }
                    for plan in &mut snap.timelines {
                        if plan
                            .extra
                            .get("categoryId")
                            .and_then(|v| v.as_str())
                            .is_some_and(|cid| removed_ids.iter().any(|r| r == cid))
                        {
                            plan.category = fallback_legacy.name().into();
                            plan.extra
                                .insert("categoryId".into(), fallback_id.clone().into());
                        }
                    }
                }
            }
            Self::Settings {
                look,
                dark,
                rest,
                fetched_holiday,
                ..
            } => {
                let mut p = app.state.preferences().clone();
                p.dark = *dark;
                p.rest_day_settings = rest.clone();
                if let Some(data) = fetched_holiday {
                    let key = format!("{}:{}", data.region_code, data.year);
                    p.holiday_cache.insert(key, data.clone());
                }
                p.extra.insert(
                    "desktopAppearance".into(),
                    serde_json::to_value(look).map_err(|e| e.to_string())?,
                );
                return app.apply(ctx, Command::SetPreferences(p));
            }
            Self::Import {
                preview: Some(prepared),
                ..
            } => {
                let mut prepared = prepared.clone();
                let id = prepared.record.id.clone();
                prepared.set_imported_at(chrono::Local::now().fixed_offset());
                prepared.apply(&mut snap)?;
                return app.apply(ctx, Command::Import { snapshot: snap, id });
            }
            _ => return Err("请先完成预览".into()),
        }
        app.apply(ctx, Command::ReplaceSnapshot(snap))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn year_task_survives_creating_or_canceling_a_plan() {
        let mut app = crate::tests::app(Page::Year);
        let ctx = egui::Context::default();
        let old_id = app.state.snapshot().timelines[0].id.clone();
        let mut dialog = Dialog::open(&app, Action::NewTask(old_id, None))
            .unwrap()
            .unwrap();
        let initial = dialog.body.draft();
        dialog.before = Some(initial.clone());
        if let Body::Task {
            task,
            input,
            annual,
            review,
            ..
        } = &mut dialog.body
        {
            task.title = "待定的新事项".into();
            task.notes = "保留备注".into();
            *input = "未写完的日期".into();
            *annual = true;
            review.open = true;
        }
        let draft = dialog.body.draft();
        assert_ne!(draft, initial);

        dialog.open_plan_for_task(&app).unwrap();
        assert!(matches!(dialog.finish_plan(None), Outcome::Keep));
        assert!(matches!(dialog.body, Body::Task { plan: 0, .. }));
        assert_eq!(dialog.body.draft(), draft);
        assert_eq!(dialog.before.as_ref(), Some(&initial));

        let category = style::read_categories(app.state.snapshot(), &app.look)[1]
            .id
            .clone();
        app.period.year.category = Some(category.clone());
        dialog.open_plan_for_task(&app).unwrap();
        assert!(dialog.save(&mut app, &ctx).is_err());
        let Body::Plan(plan) = &mut dialog.body else {
            panic!("新增大类表单应保留");
        };
        assert_eq!(plan.extra["categoryId"].as_str(), Some(category.as_str()));
        plan.title = "专用于年页草稿测试".into();
        let new_id = plan.id.clone();
        assert!(matches!(
            dialog.save(&mut app, &ctx).unwrap(),
            Outcome::Keep
        ));
        let Body::Task { plan, review, .. } = &dialog.body else {
            panic!("应返回新增事项表单");
        };
        assert_eq!(app.state.snapshot().timelines[*plan].id, new_id);
        assert!(review.open);
        assert_eq!(dialog.body.draft(), draft);
        assert_eq!(dialog.before.as_ref(), Some(&initial));
    }

    #[test]
    fn creating_the_first_year_plan_starts_a_task() {
        let mut app = crate::tests::app(Page::Year);
        let ctx = egui::Context::default();
        let mut snap = app.state.snapshot().clone();
        snap.timelines.clear();
        app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
        let mut dialog = Dialog::open(&app, Action::NewYearPlan).unwrap().unwrap();
        let Body::Plan(plan) = &mut dialog.body else {
            panic!("应先打开新增大类表单");
        };
        plan.title = "第一个大类".into();
        let expected = plan.id.clone();
        let Outcome::Next(Action::NewTask(id, None)) = dialog.save(&mut app, &ctx).unwrap() else {
            panic!("应打开新增事项表单");
        };
        assert_eq!(id, expected);
        let task = Dialog::open(&app, Action::NewTask(id, None))
            .unwrap()
            .unwrap();
        assert!(matches!(task.body, Body::Task { plan: 0, .. }));
    }

    #[test]
    fn v1_preview_is_read_only_and_import_is_reversible() {
        let mut app = crate::tests::app(Page::Timeline);
        let ctx = egui::Context::default();
        let before = app.state.snapshot().timelines.len();
        let mut form = Body::Import {
            input: serde_json::json!({
                "format":"super-timeline/timeline","version":1,"plan":{"title":"独立导入测试","category":"rest"},
                "items":[{"title":"短途旅行","grain":"day","start":"2026-09-24","children":[
                    {"title":"出发","grain":"time","start":"2026-09-24","startTime":"09:00"}]}]
            })
            .to_string(),
            file: String::new(),
            preview: None,
            lines: vec![],
            export_mode: false,
            export_plan_idx: 0,
            export_notice: String::new(),
            export_json: None,
        };
        form.preview(app.state.snapshot()).unwrap();
        let Body::Import { lines, .. } = &form else {
            unreachable!()
        };
        assert_eq!(lines.len(), 2);
        assert_eq!(app.state.snapshot().timelines.len(), before);
        form.save(&mut app, &ctx, false).unwrap();
        assert_eq!(app.state.snapshot().timelines.len(), before + 1);
        app.act(&ctx, Action::Undo).unwrap();
        assert_eq!(app.state.snapshot().timelines.len(), before);
        if let Body::Import { input, preview, .. } = &mut form {
            *preview = None;
            *input = "{}".into();
        }
        assert!(form.preview(app.state.snapshot()).is_err());
        assert!(form.save(&mut app, &ctx, false).is_err());
        assert_eq!(app.state.snapshot().timelines.len(), before);
    }
    #[test]
    fn fixed_items_and_category_settings() {
        let mut app = crate::tests::app(Page::Month);
        let ctx = egui::Context::default();
        let bill = FixedItem::new("new-bill".into(), "房租".into(), 31, 0);
        let form = Body::Bill(bill, "328.05".into());
        form.save(&mut app, &ctx, false).unwrap();
        app.act(&ctx, Action::Pay("new-bill".into(), app.date))
            .unwrap();
        let saved = app
            .state
            .snapshot()
            .fixed_items
            .last()
            .unwrap()
            .parsed()
            .unwrap();
        assert_eq!(saved.amount_fen, 32805);
        assert_eq!(saved.due_date(app.date).day(), 30);
        assert!(saved.is_paid(app.date));
        assert!(parse_amount("1.999").is_err());
        let look = Look {
            patterns: [14, 14, 14],
            mono: Some(5),
            reduced: true,
            target_sleep_minutes: 450,
            prep_minutes: 45,
            ground: [1, 3],
            set: [3, 99],
            ..Default::default()
        };
        Body::Settings {
            tab: 0,
            look,
            dark: false,
            rest: RestDaySettings::default(),
            holiday_rx: None,
            fetched_holiday: None,
            holiday_status: String::new(),
        }
        .save(&mut app, &ctx, false)
        .unwrap();
        let prefs = Look::read(app.state.preferences());
        assert_eq!(prefs.patterns, [14; 3]);
        assert_eq!(prefs.target_sleep_minutes, 450);
        assert_eq!(prefs.prep_minutes, 45);
        assert_eq!(prefs.ground, [1, 3]);
        assert_eq!(prefs.set, [3, 0], "超出范围的配色回到原版");
        let t = prefs.theme(false);
        assert_eq!(t.card(TimeCategory::Social), t.card(TimeCategory::Rest));
        assert_ne!(t.cat(TimeCategory::Social), t.cat(TimeCategory::Rest));
    }
}
