#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::path::PathBuf;
use super_timeline_rust::{
    application::{AppState, Command},
    domain::planner::{self, FixedItem, Schedule, ScheduleSpan, TimeCategory},
    model::{self, Grain, Phase, Plan, Snapshot, Stored, Task},
    storage::Preferences,
};
mod view;
use view::*;
mod style;
mod theme_reveal;
use style::{Look, ink, text};
mod assistant_ui;
mod axis;
mod chrome;
mod clock;
mod data;
mod edit_schedule;
mod editor;
mod halftone;
mod month;
mod period;
mod place;
mod ring;
mod schedule;
mod sky;
#[cfg(test)]
mod tests;
mod timeline;
mod turn;
mod waves;
mod week;
mod widgets;
mod year;

struct Desktop {
    store: data::Store,
    state: AppState,
    events: data::Events,
    page: Page,
    date: NaiveDate,
    look: Look,
    timeline: timeline::State,
    schedule: schedule::State,
    period: period::State,
    dialog: Option<editor::Dialog>,
    error: Option<String>,
    capture: Option<PathBuf>,
    demo_now: Option<NaiveDateTime>,
    frames: u32,
    reveal: chrome::Reveal,
    theme_reveal: Option<theme_reveal::Reveal>,
    turn: turn::Turn,
}
fn now(demo: bool) -> NaiveDateTime {
    if demo {
        NaiveDate::from_ymd_opt(2026, 9, 24)
            .unwrap()
            .and_hms_opt(13, 10, 0)
            .unwrap()
    } else {
        chrono::Local::now().naive_local()
    }
}
impl Desktop {
    fn apply(&mut self, ctx: &egui::Context, command: Command) -> Result<(), String> {
        self.state.apply(&self.store, command)?;
        self.look = Look::read(self.state.preferences());
        style::configure(
            ctx,
            self.look.theme(self.state.preferences().dark),
            self.look.reduced,
        );
        Ok(())
    }
    fn replace_state(&mut self, ctx: &egui::Context, state: AppState) {
        self.theme_reveal = None;
        self.state = state;
        self.events = Default::default();
        self.events.feeds_dirty = true;
        self.look = Look::read(self.state.preferences());
        style::configure(
            ctx,
            self.look.theme(self.state.preferences().dark),
            self.look.reduced,
        );
        // What was just dropped or ticked is looked up in here.
        self.events
            .update(&self.state, &self.look, self.page, self.date);
    }
    /// Every change is saved at once, so with no form open there is nothing here to lose
    /// and what another program wrote can simply be taken over.
    fn sync(&mut self, ctx: &egui::Context) {
        // A file that is locked or half written is looked at again later.
        if let Ok(Some(found)) = self.store.outside()
            && let Ok(state) = self.store.adopt(found)
        {
            self.replace_state(ctx, state);
        }
    }
    fn act(&mut self, ctx: &egui::Context, action: Action) -> Result<(), String> {
        self.sync(ctx);
        match action {
            Action::Go(page, date) => {
                if self.page == Page::Timeline && page == Page::Timeline {
                    self.timeline = Default::default()
                }
                if self.page == page && matches!(page, Page::Day | Page::Year) {
                    let pull = std::mem::take(&mut self.period.year.pull);
                    self.turn.navigate(ctx, page, self.date, date, pull);
                }
                self.page = page;
                self.date = date;
            }
            Action::Locate(id) => {
                let task = self.state.snapshot().task(&id).ok_or("找不到事项")?;
                if let Some(d) = task.range.start {
                    self.date = d
                }
                self.timeline.locate(self.state.snapshot(), &id);
                self.page = Page::Timeline;
            }
            Action::Undo => self.apply(ctx, Command::Undo)?,
            Action::SaveTime => {
                if let Some(mut panel) = self.timeline.time.take() {
                    panel.save(self, ctx);
                    self.timeline.time = Some(panel);
                }
            }
            Action::SwitchDemo => {
                // Open successfully before releasing the old workspace. Never carry
                // undo, selection, pending edits, animations or textures across modes.
                let (store, mut state) = self.store.switch_mode()?;
                if !store.demo() {
                    // Carry only the visible theme across. Keep the user's other palette,
                    // categories, schedules and accessibility preferences in their workspace.
                    let dark = self.state.preferences().dark;
                    let index = usize::from(dark);
                    let mut look = Look::read(state.preferences());
                    if look.ground[index] != self.look.ground[index]
                        || look.set[index] != self.look.set[index]
                    {
                        look.ground[index] = self.look.ground[index];
                        look.set[index] = self.look.set[index];
                        let mut prefs = state.preferences().clone();
                        prefs.dark = dark;
                        let appearance = prefs.extra.entry("desktopAppearance".into()).or_default();
                        if !appearance.is_object() {
                            *appearance = serde_json::json!({});
                        }
                        appearance["ground"] = serde_json::json!(look.ground);
                        appearance["set"] = serde_json::json!(look.set);
                        state.apply(&store, Command::SetPreferences(prefs))?;
                    } else {
                        state.apply(&store, Command::SetDark(dark))?;
                    }
                }
                self.store = store;
                self.demo_now = None;
                self.date = now(self.store.demo()).date();
                self.page = Page::Timeline;
                self.timeline = Default::default();
                self.schedule = Default::default();
                self.period = Default::default();
                self.turn = Default::default();
                self.reveal = Default::default();
                self.dialog = None;
                self.replace_state(ctx, state);
                ctx.clear_animations();
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.store.title().into()));
            }
            Action::ToggleDark(center) => {
                let next = !self.state.preferences().dark;
                self.apply(ctx, Command::SetDark(next))?;
                self.theme_reveal =
                    (!self.look.reduced).then(|| theme_reveal::Reveal::capture(ctx, center));
            }
            Action::Toggle(_)
            | Action::MoveTo(..)
            | Action::ToggleSleepConfirm(..)
            | Action::SetPrepMinutes(..)
            | Action::Pay(..) => {
                let mut snap = self.state.snapshot().clone();
                match action {
                    Action::Toggle(key) => data::toggle(&mut snap, &key)?,
                    Action::MoveTo(key, start, end, cat_id, clear_fuzzy) => self
                        .events
                        .move_item_to(&mut snap, &key, start, end, &cat_id, clear_fuzzy)?,
                    Action::ToggleSleepConfirm(date, wake) => {
                        style::toggle_sleep_confirm(&mut snap, date, wake);
                    }
                    Action::SetPrepMinutes(date, mins) => {
                        style::set_prep_minutes_on(&mut snap, date, mins);
                    }
                    Action::Pay(id, date) => data::toggle(&mut snap, &Source::Bill(id, date))?,
                    _ => unreachable!(),
                }
                self.apply(ctx, Command::ReplaceSnapshot(snap))?;
            }
            Action::Place(page, key, from, unit) => {
                let today = self
                    .demo_now
                    .unwrap_or_else(|| now(self.store.demo()))
                    .date();
                let snap = self.state.snapshot();
                let form = place::Form::open(snap, &self.look, page, key, from, unit, today)?;
                // Only something dropped goes straight in; a click asks first.
                if unit.is_some() && form.ready() {
                    let mut snap = self.state.snapshot().clone();
                    form.save(&mut snap, false)?;
                    self.apply(ctx, Command::ReplaceSnapshot(snap))?;
                } else {
                    self.dialog = Some(editor::Dialog::place(form));
                }
            }
            other => {
                self.dialog = editor::Dialog::open(self, other)?;
            }
        }
        Ok(())
    }
    fn keyboard(&mut self, ctx: &egui::Context) -> Option<Action> {
        if ctx.wants_keyboard_input() {
            return None;
        }
        let today = self
            .demo_now
            .unwrap_or_else(|| now(self.store.demo()))
            .date();
        // Plain keys belong to whatever has the focus, is open or is being dragged.
        let free = ctx.memory(|m| m.focused().is_none())
            && ctx.dragged_id().is_none()
            && !egui::Popup::is_any_open(ctx);
        ctx.input_mut(|i| {
            use egui::{Key, Modifiers};
            if i.consume_key(Modifiers::COMMAND, Key::Z) {
                return Some(Action::Undo);
            }
            for (key, page) in [
                (Key::Num1, Page::Timeline),
                (Key::Num2, Page::Day),
                (Key::Num3, Page::Week),
                (Key::Num4, Page::Month),
                (Key::Num5, Page::Year),
            ] {
                if i.consume_key(Modifiers::COMMAND, key) {
                    return Some(Action::Go(page, self.date));
                }
            }
            if free && i.modifiers.is_none() {
                let step = |back, on| i8::from(i.key_pressed(on)) - i8::from(i.key_pressed(back));
                let dir = match self.page {
                    Page::Day => step(Key::ArrowLeft, Key::ArrowRight),
                    Page::Week => step(Key::PageUp, Key::PageDown),
                    _ => 0,
                };
                if dir != 0 {
                    return Some(Action::Go(
                        self.page,
                        style::shift(self.page, self.date, dir),
                    ));
                }
                if self.page != Page::Timeline && i.key_pressed(Key::T) {
                    return Some(Action::Go(self.page, today));
                }
            }
            if i.consume_key(Modifiers::COMMAND, Key::Comma) {
                return Some(Action::Settings);
            }
            if i.consume_key(Modifiers::COMMAND, Key::N) {
                return Some(match self.page {
                    Page::Timeline => Action::NewPlan,
                    Page::Year => self
                        .period
                        .new_item(self.state.snapshot(), &self.events.cats),
                    _ => Action::NewSchedule(self.date, TimeCategory::SelfTime, 540, 600),
                });
            }
            None
        })
    }
    fn frame(&mut self, ctx: &egui::Context) {
        // Windows briefly reports an empty client area when minimizing. Keep the
        // last real layout and all live editing/scroll state until restoration.
        if !ctx.content_rect().is_positive() || ctx.input(|i| i.viewport().minimized == Some(true))
        {
            return;
        }
        let demo = self.store.demo();
        let idle = self.dialog.as_ref().is_none_or(|d| !d.holds_input());
        if idle && (self.events.feeds_dirty || self.store.due(ctx.input(|i| i.time))) {
            self.sync(ctx);
        }
        let time = self.demo_now.unwrap_or_else(|| now(demo));
        let blocked = self.dialog.is_some() || self.error.is_some();
        if self.page != Page::Day || self.look.reduced || blocked {
            self.schedule.week.opening = None;
        }
        let mut action = if !blocked { self.keyboard(ctx) } else { None };
        let check_feeds = self.frames.is_multiple_of(60);
        self.events.refresh_feeds(self.store.root(), check_feeds);
        let pull = if self.page == Page::Year {
            self.period.year.pull
        } else {
            0.
        };
        let turn = self
            .turn
            .frame(ctx, self.page, self.date, self.look.reduced, pull);
        self.events
            .update(&self.state, &self.look, self.page, turn.date);
        let theme = self.look.theme(self.state.preferences().dark);
        let sys_locale = (!demo)
            .then(super_timeline_rust::platform::system_locale)
            .flatten();
        let v = View {
            page: self.page,
            snap: self.state.snapshot(),
            date: self.date,
            now: time,
            theme,
            cats: &self.events.cats,
            events: &self.events.all,
            totals: self.events.totals,
            cat_totals: &self.events.cat_totals,
            parts: &self.events.parts,
            patterns: self.look.patterns,
            reduced: self.look.reduced,
            prep_minutes: self.look.prep_minutes,
            can_undo: self.state.can_undo(),
            prefs: self.state.preferences(),
            locale: sys_locale.as_deref(),
            feed_alerts: &self.events.feed_alerts,
        };
        // The timeline page is the timeline alone; its navigation floats above on demand.
        let nav = if self.page == Page::Timeline {
            self.reveal.update(ctx, self.look.reduced, &self.timeline)
        } else {
            egui::TopBottomPanel::top("navigation")
                .exact_height(chrome::height(ctx.content_rect().width()))
                .show_separator_line(false)
                .frame(egui::Frame::NONE.fill(theme.paper))
                .show(ctx, |ui| {
                    let header = chrome::header(
                        ui,
                        &v,
                        &mut self.timeline,
                        &mut self.reveal,
                        &self.store,
                        blocked,
                    );
                    action = action.take().or(header);
                });
            1.
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme.paper))
            .show(ctx, |ui| {
                if blocked {
                    ui.disable()
                }
                let item = match self.page {
                    Page::Timeline => timeline::show(ui, &v, &mut self.timeline),
                    Page::Day | Page::Week => schedule::show(ui, &v, &mut self.schedule, turn),
                    Page::Month | Page::Year => period::show(ui, &v, &mut self.period, turn),
                };
                action = action.take().or(item);
            });
        if self.page == Page::Timeline && nav > 0. {
            let header = chrome::overlay(
                ctx,
                &v,
                &mut self.timeline,
                &mut self.reveal,
                &self.store,
                blocked,
                nav,
            );
            action = action.take().or(header);
        }
        if self.store.show_exit_hint && !blocked {
            if action.is_some() || egui::Popup::is_any_open(ctx) || nav < 1. {
                self.store.show_exit_hint = false;
            } else if chrome::exit_hint(ctx, theme) {
                action = Some(Action::SwitchDemo);
            } else if ctx.input(|i| i.pointer.any_click() || i.key_pressed(egui::Key::Escape)) {
                self.store.show_exit_hint = false;
            }
        }
        // Compose the current transition before a second click captures this frame.
        if let Some(reveal) = &mut self.theme_reveal
            && (self.look.reduced || blocked || !reveal.paint(ctx))
        {
            self.theme_reveal = None;
        }
        if let Some(message) = &self.error {
            let modal = egui::Modal::new("error".into()).show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 70.).min(410.));
                ui.heading("操作未完成");
                ui.label(message);
                ui.button("关闭").clicked()
            });
            if modal.inner || modal.should_close() {
                self.error = None;
            }
        } else if let Some(mut dialog) = self.dialog.take() {
            match dialog.show(ctx, self) {
                Ok(editor::Outcome::Keep) => self.dialog = Some(dialog),
                Ok(editor::Outcome::Close) => {}
                Ok(editor::Outcome::Next(next)) => {
                    if let Err(e) = self.act(ctx, next) {
                        self.error = Some(e)
                    }
                }
                Err(e) => {
                    self.error = Some(e);
                    self.dialog = Some(dialog);
                }
            }
        } else if let Some(next) = action {
            if let Err(e) = self.act(ctx, next) {
                self.error = Some(e)
            }
            ctx.request_repaint();
        }
        chrome::window_controls(ctx, theme, nav);
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }
}
fn write_png(path: &std::path::Path, image: &egui::ColorImage) {
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
    image::save_buffer_with_format(
        path,
        &bytes,
        image.width() as u32,
        image.height() as u32,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .expect("无法写入截图");
}

struct SmokeTour {
    dir: PathBuf,
    tick: u32,
    pending_shot: Option<PathBuf>,
    minimized_until: Option<std::time::Instant>,
}

impl SmokeTour {
    fn review_task(snapshot: &Snapshot) -> Option<&Task> {
        snapshot
            .timelines
            .iter()
            .find_map(|plan| plan.tasks.first())
            .map(|task| task.children.first().unwrap_or(task))
    }
}

struct Runner {
    desktop: Desktop,
    tour: Option<SmokeTour>,
}

impl eframe::App for Runner {
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        // A real click during the tour must not operate the connector or save a form.
        if self.tour.is_some() {
            input
                .events
                .retain(|e| matches!(e, egui::Event::Screenshot { .. }));
        }
    }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let shot_img = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let egui::Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });
        if let Some(tour) = &mut self.tour {
            if let Some(img) = &shot_img
                && let Some(dest) = tour.pending_shot.take()
            {
                write_png(&dest, img);
            }
            if let Some(until) = tour.minimized_until {
                if std::time::Instant::now() >= until {
                    tour.minimized_until = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                }
                ctx.request_repaint();
                self.desktop.frame(ctx);
                return;
            }
            tour.tick += 1;
            let demo = self.desktop.store.demo();
            let wheel_at = |ctx: &egui::Context, p: Pos2, dy: f32| {
                ctx.input_mut(|i| {
                    i.events.push(egui::Event::PointerMoved(p));
                    i.events.push(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0., dy),
                        modifiers: egui::Modifiers::NONE,
                    });
                });
            };
            let snap = |tour: &mut SmokeTour, ctx: &egui::Context, name: &str| {
                tour.pending_shot = Some(tour.dir.join(name));
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            };
            if demo {
                let d = self.desktop.date;
                match tour.tick {
                    10 => snap(tour, ctx, "01-timeline-wide.png"),
                    18 => wheel_at(ctx, pos2(640., 420.), -180.),
                    24 => {
                        let _ = self.desktop.act(ctx, Action::Go(Page::Day, d));
                    }
                    36 => snap(tour, ctx, "02-day-wide.png"),
                    44 => {
                        let _ = self.desktop.act(ctx, Action::Go(Page::Week, d));
                    }
                    56 => snap(tour, ctx, "03-week-wide.png"),
                    64 => {
                        let _ = self.desktop.act(ctx, Action::Go(Page::Month, d));
                    }
                    76 => snap(tour, ctx, "04-month-wide.png"),
                    84 => {
                        let _ = self.desktop.act(ctx, Action::Go(Page::Year, d));
                    }
                    96 => snap(tour, ctx, "05-year-wide.png"),
                    // Real Win32 Minimize -> Restore test
                    104 => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        tour.minimized_until =
                            Some(std::time::Instant::now() + std::time::Duration::from_millis(320));
                    }
                    // Resize real Win32 window to narrow 460x740 on Day view
                    112 => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(460., 740.)));
                        let _ = self.desktop.act(ctx, Action::Go(Page::Day, d));
                    }
                    128 => snap(tour, ctx, "06-day-narrow-460x740.png"),
                    // Restore 1280x820 and open Import/Export v1 dialog
                    136 => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(1280., 820.)));
                        let _ = self.desktop.act(ctx, Action::Go(Page::Timeline, d));
                    }
                    148 => {
                        let _ = self.desktop.act(ctx, Action::Import);
                        if let Some(dlg) = &mut self.desktop.dialog {
                            dlg.switch_export_mode();
                        }
                    }
                    160 => snap(tour, ctx, "07-export-v1-dialog.png"),
                    170 => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    _ => {}
                }
            } else {
                match tour.tick {
                    10 => {
                        let _ = self.desktop.act(ctx, Action::Agent(None));
                    }
                    20 => snap(tour, ctx, "08-mcp-connector.png"),
                    28 => {
                        let _ = self.desktop.act(ctx, Action::Categories);
                    }
                    38 => snap(tour, ctx, "09-categories.png"),
                    46 => {
                        let _ = self.desktop.act(ctx, Action::Settings);
                    }
                    56 => snap(tour, ctx, "10-settings-appearance.png"),
                    66 => {
                        if let Some(dialog) = &mut self.desktop.dialog {
                            dialog.switch_settings_tab(2);
                        }
                    }
                    76 => snap(tour, ctx, "11-settings-holidays-restday.png"),
                    84 => {
                        self.desktop.dialog = None;
                        if let Some(task) = SmokeTour::review_task(self.desktop.state.snapshot()) {
                            let _ = self
                                .desktop
                                .act(ctx, Action::Edit(Source::Task(task.id.clone())));
                            if let Some(dlg) = &mut self.desktop.dialog {
                                dlg.expand_task_review();
                            }
                        } else {
                            let _ = self.desktop.act(ctx, Action::NewPlan);
                        }
                    }
                    96 => {
                        let name =
                            if SmokeTour::review_task(self.desktop.state.snapshot()).is_some() {
                                "12-task-review-and-timeline.png"
                            } else {
                                "12-new-plan.png"
                            };
                        snap(tour, ctx, name);
                    }
                    106 => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    _ => {}
                }
            }
            ctx.request_repaint();
        }
        self.desktop.frame(ctx);
        if let Some(path) = &self.desktop.capture {
            self.desktop.frames += 1;
            if self.desktop.frames == 8 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            ctx.request_repaint();
            if let Some(image) = shot_img {
                write_png(path, &image);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}
fn run_mcp(dir: PathBuf) -> Result<(), String> {
    use rmcp::{
        ErrorData, RoleServer, ServerHandler, ServiceExt,
        model::{
            CallToolRequestParams, CallToolResponse, CallToolResult, Implementation,
            ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig,
        },
        service::RequestContext,
    };
    use serde_json::{Value, json};
    use super_timeline_rust::assistant::{COVER_GUIDE, mcp_all_tools, mcp_call};

    struct Adapter(PathBuf);
    impl ServerHandler for Adapter {
        fn get_info(&self) -> ServerConfig {
            ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
                .with_server_info(Implementation::new(
                    "super-timeline",
                    env!("CARGO_PKG_VERSION"),
                ))
                .with_instructions(format!(
                    "访问用户授权的超级时间线工作区。Harness 自己订阅和筛选 RSS / 热搜后，调用 source_update 将标题、原文地址和已下载封面写回已有事项。时间线改期等计划变更须先调用 session_sync 与 propose_changes 生成草案，向用户展示变更并征得确认后再调用 confirm 写入。{COVER_GUIDE}",
                ))
        }
        async fn list_tools(
            &self,
            _: Option<PaginatedRequestParams>,
            _: RequestContext<RoleServer>,
        ) -> Result<ListToolsResult, ErrorData> {
            let tools = serde_json::from_value(Value::Array(mcp_all_tools()))
                .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
            Ok(ListToolsResult::with_all_items(tools))
        }
        async fn call_tool(
            &self,
            params: CallToolRequestParams,
            _: RequestContext<RoleServer>,
        ) -> Result<CallToolResponse, ErrorData> {
            let dir = self.0.clone();
            let result = tokio::task::spawn_blocking(move || {
                mcp_call(
                    &dir,
                    &params.name,
                    Value::Object(params.arguments.unwrap_or_default()),
                )
            })
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
            Ok(match result {
                Ok(v) => CallToolResult::structured(if v.is_object() {
                    v
                } else {
                    json!({"items": v})
                }),
                Err(e) => CallToolResult::structured_error(json!({"error": e})),
            }
            .into())
        }
    }

    if !dir.is_absolute() {
        return Err("MCP 模式必须使用绝对数据目录路径".into());
    }
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?
        .block_on(async {
            let service = Adapter(dir)
                .serve(rmcp::transport::stdio())
                .await
                .map_err(|e| e.to_string())?;
            service.waiting().await.map_err(|e| e.to_string())?;
            Ok(())
        })
}

fn run() -> Result<(), String> {
    let mut root: Option<PathBuf> = None;
    let mut mcp_mode = false;
    let mut demo = false;
    let mut page = Page::Timeline;
    let mut size = vec2(1280., 820.);
    let mut capture = None;
    let mut smoke_tour: Option<PathBuf> = None;
    let mut theme = None;
    let mut inspect: Option<String> = None;
    let mut demo_now: Option<NaiveDateTime> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "mcp" => mcp_mode = true,
            "--demo" => demo = true,
            "--demo-clock" => {
                let raw = args.next().ok_or("缺少演示时刻，例如 23:45")?;
                let mins = model::minute(&raw).ok_or("演示时刻格式应为 HH:MM")?;
                let base = now(true).date();
                demo_now =
                    Some(base.and_hms_opt(0, 0, 0).unwrap() + Duration::minutes(i64::from(mins)));
            }
            "--data-dir" => root = Some(PathBuf::from(args.next().ok_or("缺少数据目录")?)),
            "--view" => {
                page = match args.next().as_deref() {
                    Some("timeline") => Page::Timeline,
                    Some("day") => Page::Day,
                    Some("week") => Page::Week,
                    Some("month") => Page::Month,
                    Some("year") => Page::Year,
                    _ => return Err("未识别的视图".into()),
                }
            }
            "--inspect" => inspect = Some(args.next().ok_or("缺少检查项")?),
            "--capture" => capture = Some(PathBuf::from(args.next().ok_or("缺少截图路径")?)),
            "--smoke-tour" => {
                smoke_tour = Some(PathBuf::from(args.next().ok_or("缺少漫游截图输出目录")?))
            }
            "--size" => {
                let value = args.next().ok_or("缺少窗口尺寸")?;
                let (x, y) = value.split_once('x').ok_or("窗口尺寸格式为 1280x820")?;
                size = vec2(
                    x.parse::<u16>().map_err(|_| "无效宽度")? as f32,
                    y.parse::<u16>().map_err(|_| "无效高度")? as f32,
                );
            }
            "--light" => theme = Some(false),
            "--dark" => theme = Some(true),
            _ => return Err(format!("未知参数 {arg}")),
        }
    }
    if mcp_mode {
        let dir = match root {
            Some(dir) => dir,
            None => super_timeline_rust::platform::default_data_dir()?,
        };
        return run_mcp(dir);
    }
    let preview = capture.is_some() || smoke_tour.is_some() || inspect.is_some();
    if !demo && (theme.is_some() || demo_now.is_some()) {
        return Err("指定明暗或演示时刻需要 --demo".into());
    }
    let (store, mut state) = if demo && preview {
        data::Store::open(None)?
    } else if smoke_tour.is_some() {
        data::Store::tour(root.as_deref())?
    } else {
        let dir = match root {
            Some(dir) => dir,
            None => super_timeline_rust::platform::default_data_dir()?,
        };
        if preview {
            data::Store::open(Some(dir))?
        } else {
            data::Store::launch(dir, demo)?
        }
    };
    let demo = store.demo();
    if let Some(dir) = &smoke_tour {
        std::fs::create_dir_all(dir).map_err(|e| format!("无法创建巡检截图目录，{e}"))?;
    }
    if let Some(dark) = theme {
        state.apply(&store, Command::SetDark(dark))?;
    }
    let look = Look::read(state.preferences());
    let title = store.title();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!(
                    "../../assets/icon/super-timeline.png"
                ))
                .expect("内置窗口图标"),
            )
            .with_decorations(false)
            .with_resizable(true)
            .with_inner_size(size)
            .with_min_inner_size(vec2(350., 410.))
            .with_taskbar(capture.is_none()),
        ..Default::default()
    };
    eframe::run_native(
        title,
        options,
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            if capture.is_some() {
                ctx.set_pixels_per_point(1.0);
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            }
            style::install_fonts(ctx);
            style::configure(ctx, look.theme(state.preferences().dark), look.reduced);
            // Captures show the resting layout without interactive startup navigation.
            let reveal = if capture.is_some() || smoke_tour.is_some() {
                chrome::Reveal::Hidden
            } else {
                Default::default()
            };
            let mut desktop = Desktop {
                store,
                state,
                events: Default::default(),
                page,
                date: now(demo).date(),
                look,
                timeline: Default::default(),
                schedule: Default::default(),
                period: Default::default(),
                dialog: None,
                error: None,
                capture,
                demo_now,
                frames: 0,
                reveal,
                theme_reveal: None,
                turn: Default::default(),
            };
            if let Some(mode) = inspect.as_deref() {
                match mode {
                    "demo-first" if demo => {
                        desktop.store.show_exit_hint = true;
                        desktop.reveal = Default::default();
                    }
                    mode if demo && mode.starts_with("timeline:") => {
                        desktop.page = Page::Timeline;
                        // The capture is taken on frame eight, well before a long flight ends.
                        desktop.look.reduced |= desktop.capture.is_some();
                        desktop
                            .timeline
                            .locate(desktop.state.snapshot(), &mode["timeline:".len()..]);
                    }
                    "new-schedule" => {
                        desktop.act(
                            ctx,
                            Action::NewSchedule(desktop.date, TimeCategory::SelfTime, 540, 570),
                        )?;
                    }
                    "pending" => {
                        desktop.page = Page::Week;
                        let monday = planner::start_of_week(desktop.date);
                        let key = Source::Schedule("w-pend-dentist".into(), monday);
                        let day = desktop.date + Duration::days(1);
                        desktop
                            .act(ctx, Action::Place(Page::Week, Some(key), monday, Some(day)))?;
                    }
                    "settings" => {
                        desktop.act(ctx, Action::Settings)?;
                    }
                    "settings-sleep" => {
                        desktop.act(ctx, Action::Settings)?;
                        if let Some(dlg) = &mut desktop.dialog {
                            dlg.switch_settings_tab(1);
                        }
                    }
                    "settings-rest" => {
                        desktop.act(ctx, Action::Settings)?;
                        if let Some(dlg) = &mut desktop.dialog {
                            dlg.switch_settings_tab(2);
                        }
                    }
                    "categories" => {
                        desktop.act(ctx, Action::Categories)?;
                    }
                    "categories-edit" => {
                        desktop.act(ctx, Action::Categories)?;
                        if let Some(dlg) = &mut desktop.dialog {
                            dlg.select_category_index(0);
                        }
                    }
                    "new-plan" => {
                        desktop.act(ctx, Action::NewPlan)?;
                    }
                    "manage" => {
                        desktop.act(ctx, Action::ManagePlans)?;
                    }
                    "task" => {
                        if let Some(first_id) = desktop
                            .state
                            .snapshot()
                            .timelines
                            .first()
                            .and_then(|p| p.tasks.first())
                            .map(|t| t.id.clone())
                        {
                            desktop.act(ctx, Action::Edit(Source::Task(first_id)))?;
                        }
                    }
                    "bill" => {
                        desktop.act(ctx, Action::EditBill("b-rent".into()))?;
                    }
                    "assistant" => {
                        desktop.act(ctx, Action::Agent(None))?;
                    }
                    "assistant-prompt" => {
                        desktop.act(ctx, Action::Agent(None))?;
                        if let Some(dlg) = &mut desktop.dialog {
                            dlg.open_assistant_prompt_preview();
                        }
                    }
                    "import" => {
                        desktop.act(ctx, Action::Import)?;
                    }
                    "import-export" => {
                        desktop.act(ctx, Action::Import)?;
                        if let Some(dlg) = &mut desktop.dialog {
                            dlg.switch_export_mode();
                        }
                    }
                    "month" => {
                        desktop.page = Page::Month;
                    }
                    "month-next" => {
                        desktop.page = Page::Month;
                        desktop.date += Duration::days(14);
                    }
                    "new-fixed" => {
                        desktop.page = Page::Month;
                        let act =
                            Action::NewSchedule(desktop.date, TimeCategory::SelfTime, 540, 600);
                        desktop.act(ctx, act)?;
                        if let Some(dialog) = &mut desktop.dialog {
                            dialog.preview_fixed_expense();
                        }
                    }
                    "day-top" => {
                        desktop.date += Duration::days(1);
                    }
                    _ => {}
                }
            }
            let tour = smoke_tour.map(|dir| SmokeTour {
                dir,
                tick: 0,
                pending_shot: None,
                minimized_until: None,
            });
            Ok(Box::new(Runner { desktop, tour }))
        }),
    )
    .map_err(|e| e.to_string())
}
fn main() {
    let is_mcp = std::env::args().skip(1).any(|a| a == "mcp");
    if let Err(err) = run() {
        eprintln!("{err}");
        if !is_mcp {
            rfd::MessageDialog::new()
                .set_title("超级时间线无法启动")
                .set_description(err)
                .set_level(rfd::MessageLevel::Error)
                .show();
        }
        std::process::exit(1);
    }
}
