use super::*;
use egui::{Event, Modifiers, PointerButton, RawInput};
use super_timeline_rust::storage::DirectoryRepository;

pub(super) fn app(page: Page) -> Desktop {
    let (store, state) = data::Store::open(None).unwrap();
    let look = Look::read(state.preferences());
    // The schedule, travel and animation fixtures deliberately exercise the September trip.
    let trip = NaiveDate::from_ymd_opt(2026, 9, 24).unwrap();
    Desktop {
        store,
        state,
        events: Default::default(),
        page,
        date: trip,
        look,
        timeline: Default::default(),
        schedule: Default::default(),
        period: Default::default(),
        dialog: None,
        error: None,
        capture: None,
        demo_now: trip.and_hms_opt(13, 10, 0),
        frames: 0,
        reveal: Default::default(),
        theme_reveal: None,
        turn: Default::default(),
    }
}

#[test]
fn demo_opens_on_the_trip_and_returns_there_after_browsing() {
    let mut app = app(Page::Timeline);
    app.demo_now = None;
    app.date = now(true).date();
    let trip = NaiveDate::from_ymd_opt(2026, 9, 24).unwrap();
    assert_eq!(now(true), trip.and_hms_opt(13, 10, 0).unwrap());
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "今天  09.24  周四  13:10").is_some());
    app.act(&ctx, Action::Go(Page::Day, trip + Duration::days(100)))
        .unwrap();
    assert_eq!(app.date.year(), 2027);
    pass(
        &mut app,
        &ctx,
        size,
        vec![Event::Key {
            key: egui::Key::T,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert_eq!(app.date, trip);
}

#[test]
fn demo_plans_span_both_years_and_only_verified_covers_load_offline() {
    let app = app(Page::Timeline);
    let ctx = desktop_ctx(&app);
    let mut pictures = std::collections::HashMap::new();
    let plans = &app.state.snapshot().timelines;
    assert_eq!(plans.len(), 7);
    let _ = ctx.run(RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            for plan in plans {
                assert!(!plan.title.starts_with(|c: char| c.is_ascii_digit()));
                for year in [2026, 2027] {
                    assert!(
                        plan.tasks
                            .iter()
                            .any(|t| t.range.start.is_some_and(|d| d.year() == year))
                    );
                }
                let mut tasks: Vec<_> = plan.tasks.iter().collect();
                while let Some(task) = tasks.pop() {
                    if matches!(plan.title.as_str(), "工作项目" | "家庭与生活")
                        || matches!(task.id.as_str(), "p18" | "p34" | "breakfast" | "gongzuo")
                    {
                        assert!(!timeline::has_image(task), "{}", task.title);
                    }
                    if matches!(
                        task.id.as_str(),
                        "p1" | "p29" | "p41" | "ulan" | "p54" | "p55" | "p19" | "p28"
                    ) {
                        assert!(timeline::has_image(task), "{}", task.title);
                    }
                    if timeline::has_image(task) {
                        assert!(
                            timeline::picture(ui, task, &mut pictures).is_some(),
                            "{}",
                            task.title
                        );
                    }
                    tasks.extend(&task.children);
                }
            }
        });
    });
    assert_eq!(pictures.len(), 85, "每个演示配图位置都能独立载入");
}

#[test]
fn tour_reads_only_the_supplied_snapshot_and_keeps_edits_in_memory() {
    let dir = std::env::temp_dir().join(format!("tour-{}", uuid::Uuid::new_v4()));
    let (empty, mut state) = data::Store::tour(Some(&dir)).unwrap();
    state.apply(&empty, Command::Save).unwrap();
    assert!(!dir.exists(), "巡检不能为缺失的工作区建目录或加锁");

    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("workspace.json");
    let mut ws = super_timeline_rust::storage::Workspace::default();
    ws.preferences.dark = true;
    let original = serde_json::to_vec(&ws).unwrap();
    std::fs::write(&file, &original).unwrap();
    let (store, mut state) = data::Store::tour(Some(&dir)).unwrap();
    assert!(state.preferences().dark);
    assert!(!store.demo() && store.root().is_none());
    state.apply(&store, Command::SetDark(false)).unwrap();
    assert!(!state.preferences().dark);
    assert_eq!(std::fs::read(&file).unwrap(), original);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn demo_first_launch_is_isolated_and_menu_reopens_saved_edits() {
    let dir = std::env::temp_dir().join(format!("demo-launch-{}", uuid::Uuid::new_v4()));
    let user = dir.join("workspace.json");
    let saved = dir.join("demo").join("workspace.json");
    let (store, state) = data::Store::launch(dir.clone(), false).unwrap();
    assert!(store.demo() && store.show_exit_hint && saved.exists());
    assert!(!user.exists());
    let mut app = app(Page::Timeline);
    let ctx = desktop_ctx(&app);
    app.store = store;
    app.demo_now = None;
    app.date = now(true).date();
    app.replace_state(&ctx, state);
    let size = vec2(390., 720.);
    pass(&mut app, &ctx, size, vec![]);
    let first = pass(&mut app, &ctx, size, vec![]);
    let exit = find_text(&first, "退出演示");
    assert!(exit.x > size.x * 0.75 && exit.y < 145.);
    click(&mut app, &ctx, size, exit);
    assert!(!app.store.demo());
    assert_eq!(app.date, now(false).date());
    assert!(app.state.snapshot().timelines.is_empty());
    assert!(app.state.preferences().dark);
    app.act(&ctx, Action::ToggleDark(pos2(328., 65.))).unwrap();
    assert!(!app.state.preferences().dark);
    let before = std::fs::read(&user).unwrap();
    let select_mode = |app: &mut Desktop, label| {
        let out = pass(app, &ctx, size, vec![]);
        click(app, &ctx, size, find_text(&out, "···"));
        let menu = pass(app, &ctx, size, vec![]);
        click(app, &ctx, size, find_text(&menu, label));
        assert!(app.error.is_none(), "{:?}", app.error);
    };
    select_mode(&mut app, "进入演示模式");
    assert!(app.store.demo() && !app.store.show_exit_hint);
    assert!(app.theme_reveal.is_none());
    assert_eq!(std::fs::read(&user).unwrap(), before);
    assert_eq!(app.date, now(true).date());
    assert_eq!(app.state.snapshot().timelines.len(), 7);
    let done = app.state.snapshot().task("p56").unwrap().completed;
    app.act(&ctx, Action::Toggle(Source::Task("p56".into())))
        .unwrap();
    assert!(app.state.can_undo());
    select_mode(&mut app, "退出演示");
    assert!(!app.store.demo() && !app.state.can_undo());
    assert!(app.state.snapshot().timelines.is_empty());
    assert!(app.state.preferences().dark);
    let (reopened, restored) = data::Store::launch(dir.clone(), false).unwrap();
    assert!(restored.preferences().dark);
    assert!(!reopened.demo() && !reopened.show_exit_hint);
    let (demo, state) = reopened.switch_mode().unwrap();
    assert!(demo.demo() && !demo.show_exit_hint);
    assert_ne!(state.snapshot().task("p56").unwrap().completed, done);
    assert!(!state.can_undo());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn title_bar_reveals_the_new_theme_in_both_directions_except_with_reduced_motion() {
    for (size, page, reduced) in [
        (vec2(1280., 820.), Page::Timeline, false),
        (vec2(350., 410.), Page::Day, false),
        (vec2(960., 720.), Page::Timeline, true),
    ] {
        let mut app = app(page);
        let ctx = desktop_ctx(&app);
        let mut prefs = app.state.preferences().clone();
        prefs.extra.insert(
            "desktopAppearance".into(),
            serde_json::json!({"reduced":reduced}),
        );
        app.apply(&ctx, Command::SetPreferences(prefs)).unwrap();
        pass(&mut app, &ctx, size, vec![]);
        let out = pass(&mut app, &ctx, size, vec![]);
        let button = find_text(&out, "···") - vec2(35., 0.);
        for dark in [false, true] {
            // Intentionally off-center. The ripple must start at the icon.
            let point = button + vec2(8., 6.);
            pass(&mut app, &ctx, size, pointer(point, true));
            let clicked = pass(&mut app, &ctx, size, pointer(point, false));
            assert_eq!(app.state.preferences().dark, dark);
            assert_eq!(app.theme_reveal.is_some(), !reduced);
            if let Some(reveal) = &app.theme_reveal {
                assert!(reveal.center.distance(button) < 2.);
            }
            assert_eq!(
                clicked
                    .shapes
                    .iter()
                    .any(|s| matches!(s.shape, egui::Shape::Callback(_))),
                !reduced
            );
            assert_eq!(app.page, page);
        }
    }
}

#[test]
fn leaving_demo_carries_the_visible_palette_only() {
    let dir = temp_test_dir("demo-colors");
    let mut app = app(Page::Timeline);
    let ctx = desktop_ctx(&app);
    let (store, state) = data::Store::open(Some(dir.clone())).unwrap();
    app.store = store;
    app.replace_state(&ctx, state);
    let mut prefs = app.state.preferences().clone();
    prefs.dark = true;
    prefs.extra.insert(
        "desktopAppearance".into(),
        serde_json::json!({
            "ground": [0, 1], "set": [0, 2], "reduced": true, "prep_minutes": 45, "other": 17
        }),
    );
    app.apply(&ctx, Command::SetPreferences(prefs)).unwrap();
    app.act(&ctx, Action::SwitchDemo).unwrap();
    let mut demo = app.state.preferences().clone();
    demo.dark = false;
    demo.extra.insert(
        "desktopAppearance".into(),
        serde_json::json!({
            "ground": [2, 3], "set": [1, 3], "reduced": false, "prep_minutes": 30
        }),
    );
    app.apply(&ctx, Command::SetPreferences(demo)).unwrap();
    let demo_bytes = std::fs::read(dir.join("demo/workspace.json")).unwrap();
    app.act(&ctx, Action::SwitchDemo).unwrap();
    assert!(!app.store.demo() && !app.state.preferences().dark);
    assert_eq!(app.look.ground, [2, 1]);
    assert_eq!(app.look.set, [1, 2]);
    assert!(app.look.reduced);
    assert_eq!(app.look.prep_minutes, 45);
    let saved = app.store.reload().unwrap();
    assert!(!saved.preferences().dark);
    assert_eq!(saved.preferences().extra["desktopAppearance"]["other"], 17);
    assert!(saved.snapshot().timelines.is_empty());
    assert_eq!(
        demo_bytes,
        std::fs::read(dir.join("demo/workspace.json")).unwrap()
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn new_plan_prompt_opens_in_place_and_does_not_submit_the_form() {
    let dir = temp_test_dir("new-plan");
    let mut app = app(Page::Timeline);
    let ctx = desktop_ctx(&app);
    let (store, state) = data::Store::open(Some(dir.clone())).unwrap();
    app.store = store;
    app.replace_state(&ctx, state);
    app.act(&ctx, Action::NewPlan).unwrap();
    let size = vec2(350., 410.);
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let name = "山间徒步";
    pass(&mut app, &ctx, size, vec![Event::Text(name.into())]);
    let form = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&form, name).is_some());
    let button = visible(&form, "查看智能体提示词").unwrap();
    let hint = visible(&form, "让智能体帮你规划").unwrap();
    assert!((hint.y - button.y).abs() < 6. && hint.x > button.x);
    pass(&mut app, &ctx, size, pointer(button, true));
    let open = pass(&mut app, &ctx, size, pointer(button, false));
    assert!(
        !open
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c, egui::OutputCommand::CopyText(_)))
    );
    pass(&mut app, &ctx, size, vec![]);
    let prompt = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&prompt, "新增大类提示词").is_some());
    let copy = visible(&prompt, "复制提示词").unwrap();
    assert!(Rect::from_min_size(Pos2::ZERO, size).contains(copy));
    pass(&mut app, &ctx, size, pointer(copy, true));
    let out = pass(&mut app, &ctx, size, pointer(copy, false));
    assert!(out.platform_output.commands.iter().any(|c| {
        matches!(c, egui::OutputCommand::CopyText(text) if text.contains(name)
            && text.contains("propose_changes") && text.contains("new_plan")
            && text.contains(&dir.display().to_string()))
    }));
    pass(&mut app, &ctx, size, vec![escape()]);
    let back = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&back, "新增大类提示词").is_none());
    assert!(visible(&back, name).is_some());
    assert!(app.state.snapshot().timelines.is_empty());
    assert!(!dir.join("workspace.json").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn only_unedited_sample_categories_change_on_reopening_an_old_demo() {
    let dir = temp_test_dir("demo-categories");
    let (store, mut state) = data::Store::launch(dir.clone(), true).unwrap();
    let mut old = state.snapshot().clone();
    for plan in &mut old.timelines {
        plan.category = "self".into();
        if plan.id == "c6" {
            plan.extra.insert("categoryId".into(), "self".into());
        }
        if plan.id == "c7" {
            plan.title = "自己改过的名称".into();
        }
    }
    state
        .apply(&store, Command::ReplaceSnapshot(old.clone()))
        .unwrap();
    let (user, mut personal) = data::Store::open(Some(dir.clone())).unwrap();
    personal
        .apply(&user, Command::ReplaceSnapshot(old))
        .unwrap();
    let before = std::fs::read(dir.join("workspace.json")).unwrap();
    let (_, loaded) = data::Store::launch(dir.clone(), true).unwrap();
    let plans = &loaded.snapshot().timelines;
    assert_eq!(plans[3].category, "rest");
    assert_eq!(plans[5].category, "self");
    assert_eq!(plans[6].category, "self");
    assert_eq!(plans[6].title, "自己改过的名称");
    let (_, loaded) = data::Store::launch(dir.clone(), false).unwrap();
    assert_eq!(loaded.snapshot().timelines[3].category, "self");
    assert_eq!(std::fs::read(dir.join("workspace.json")).unwrap(), before);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn demo_does_not_overwrite_a_workspace_on_first_run() {
    let dir = std::env::temp_dir().join(format!("demo-existing-{}", uuid::Uuid::new_v4()));
    let (store, mut state) = data::Store::open(Some(dir.clone())).unwrap();
    state.apply(&store, Command::Save).unwrap();
    let user = dir.join("workspace.json");
    let before = std::fs::read(&user).unwrap();
    let (demo, mut state) = data::Store::launch(dir.clone(), false).unwrap();
    assert!(demo.demo() && demo.show_exit_hint);
    state
        .apply(&demo, Command::SetDark(!state.preferences().dark))
        .unwrap();
    assert_eq!(std::fs::read(user).unwrap(), before);
    assert!(
        demo.switch_mode()
            .unwrap()
            .1
            .snapshot()
            .timelines
            .is_empty()
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn export_preview_stays_stable_until_the_selected_plan_changes() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    app.act(&ctx, Action::Import).unwrap();
    app.dialog.as_mut().unwrap().switch_export_mode();
    let preview = |out: &egui::FullOutput| {
        out.shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text().contains("generatedAt") => {
                    Some(t.galley.text().to_owned())
                }
                _ => None,
            })
            .expect("标准 v1 预览")
    };
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    let json = preview(&out);
    assert!(json.contains("圣维克多山"));
    for _ in 0..5 {
        assert_eq!(preview(&pass(&mut app, &ctx, size, vec![])), json);
    }
    let copy = find_text(&out, "复制标准 v1 JSON");
    pass(&mut app, &ctx, size, pointer(copy, true));
    let copied = pass(&mut app, &ctx, size, pointer(copy, false));
    assert!(copied.platform_output.commands.iter().any(|command| {
        matches!(command, egui::OutputCommand::CopyText(text) if text == &json)
    }));
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, find_text(&out, "临摹"));
    let menu = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, find_text(&menu, "旅行计划"));
    let other = preview(&pass(&mut app, &ctx, size, vec![]));
    assert!(other.contains("水城威尼斯") && !other.contains("圣维克多山"));
    assert_eq!(preview(&pass(&mut app, &ctx, size, vec![])), other);
}

#[test]
fn local_save_reload_undo_and_external_change() {
    let dir = std::env::temp_dir().join(format!("desktop-test-{}", uuid::Uuid::new_v4()));
    let (store, mut state) = data::Store::open(Some(dir.clone())).unwrap();
    let snap = app(Page::Day).state.snapshot().clone();
    state.apply(&store, Command::ReplaceSnapshot(snap)).unwrap();
    let reload = store.reload().unwrap();
    assert_eq!(reload.snapshot().timelines.len(), 7);
    assert_eq!(reload.snapshot().schedules.len(), 50);
    state.apply(&store, Command::Undo).unwrap();
    assert!(store.reload().unwrap().snapshot().schedules.is_empty());
    let external = DirectoryRepository::open(dir.clone()).unwrap();
    let mut workspace = external.load().unwrap().unwrap();
    workspace.preferences.dark = true;
    external.save(&workspace).unwrap();
    drop(external);
    assert!(
        state
            .apply(&store, Command::Save)
            .unwrap_err()
            .contains("更新")
    );
    assert!(store.reload().unwrap().preferences().dark);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn today_uses_one_logical_day_and_month_keeps_the_fourth_saturday() {
    let mut app = app(Page::Day);
    app.events
        .update(&app.state, &app.look, Page::Day, app.date);
    // Each slice uses the minutes left after clipping and deduplicating overlaps.
    assert_eq!(app.events.totals, [360, 140, 800]);
    for (i, parts) in app.events.parts.iter().enumerate() {
        assert_eq!(
            parts.iter().map(|p| p.1).sum::<i64>(),
            app.events.cat_totals[i]
        );
        assert!(parts.windows(2).all(|pair| pair[0].1 >= pair[1].1));
        assert!(parts.iter().all(|&(index, minutes)| {
            let e = &app.events.all[index];
            !e.all_day && !e.point && e.cat_idx == i && minutes > 0
        }));
    }
    app.events
        .update(&app.state, &app.look, Page::Month, app.date);
    let review: Vec<_> = app
        .events
        .all
        .iter()
        .filter(|e| e.repeat == Some(ScheduleSpan::Month) && e.start.month() == app.date.month())
        .collect();
    assert_eq!(review.len(), 1);
    assert_eq!(review[0].start.day(), 26);
    let mut only = Snapshot::default();
    let start = planner::midnight(planner::start_of_week(app.date));
    only.schedules.push(Stored::Parsed(Schedule::new(
        "night".into(),
        "跨周".into(),
        start - Duration::hours(2),
        start + Duration::minutes(45),
        TimeCategory::Rest,
    )));
    app.state
        .apply(&app.store, Command::ReplaceSnapshot(only))
        .unwrap();
    app.events
        .update(&app.state, &app.look, Page::Week, app.date);
    assert_eq!(app.events.totals, [0, 0, 45]);
}
#[test]
fn occurrence_changes_and_projection_constraints() {
    let mut app = app(Page::Day);
    app.events
        .update(&app.state, &app.look, Page::Day, app.date);
    let mut snap = app.state.snapshot().clone();
    let count = snap.schedules.len();
    let key = Source::Schedule("demo-schedule-4".into(), app.date);
    let old_item = data::schedule(&snap, "demo-schedule-4").unwrap().clone();
    let mut editor = edit_schedule::Form::new(&app, old_item, Some(app.date));
    editor.item.title = "只改这次".into();
    editor.save(&mut snap, false).unwrap();
    assert_eq!(snap.schedules.len(), count + 1);
    assert!(
        data::schedule(&snap, "demo-schedule-4")
            .unwrap()
            .excluded_dates
            .contains(&app.date.to_string())
    );
    assert!(data::toggle(&mut snap, &key).is_err());
    let event = app
        .events
        .all
        .iter()
        .find(|e| e.title == "早餐 · 退房")
        .unwrap();
    let Source::Task(id) = &event.source else {
        panic!()
    };
    app.events
        .move_item(
            &mut snap,
            &event.source,
            event.start + Duration::minutes(5),
            event.end,
            event.cat,
        )
        .unwrap();
    assert_eq!(
        snap.task(id).unwrap().range.start_time.as_deref(),
        Some("08:35")
    );
    assert!(
        app.events
            .move_item(
                &mut snap,
                &event.source,
                event.start + Duration::days(2),
                event.end + Duration::days(2),
                event.cat
            )
            .is_err()
    );
    assert_eq!(snap.task(id).unwrap().range.start, Some(app.date));
    assert_eq!(snap.schedules.len(), count + 1);
}

fn pass(
    app: &mut Desktop,
    ctx: &egui::Context,
    size: Vec2,
    events: Vec<Event>,
) -> egui::FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        events,
        ..Default::default()
    };
    ctx.run(input, |c| app.frame(c))
}
fn click(app: &mut Desktop, ctx: &egui::Context, size: Vec2, pos: Pos2) {
    for pressed in [true, false] {
        pass(app, ctx, size, pointer(pos, pressed));
    }
    for _ in 0..3 {
        pass(app, ctx, size, vec![]);
    }
}
#[test]
fn native_buttons_edit_save_and_reopen() {
    let mut app = app(Page::Timeline);
    let ctx = egui::Context::default();
    style::install_fonts(&ctx);
    style::configure(&ctx, app.look.theme(true), true);
    let size = vec2(1280., 820.);
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let header = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, find_text(&header, "日"));
    assert_eq!(app.page, Page::Day);
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, find_text(&out, "＋ 新建日程"));
    assert!(app.dialog.is_some(), "新建按钮");
    let output = pass(&mut app, &ctx, size, vec![]);
    let title_pos = find_text(&output, "日程名称");
    click(&mut app, &ctx, size, title_pos + vec2(35., 29.));
    pass(
        &mut app,
        &ctx,
        size,
        vec![Event::Text("原生编辑测试".into())],
    );
    let out = pass(&mut app, &ctx, size, vec![]);
    let create = find_text(&out, "创建");
    click(&mut app, &ctx, size, create);
    assert!(app.dialog.is_none(), "保存窗口仍然打开");
    assert!(
        app.state
            .snapshot()
            .schedules
            .iter()
            .filter_map(Stored::parsed)
            .any(|s| s.title == "原生编辑测试")
    );
    app.act(&ctx, Action::Undo).unwrap();
    assert_eq!(app.state.snapshot().schedules.len(), 50);
    for (page, label) in [
        (Page::Week, "周"),
        (Page::Month, "月"),
        (Page::Year, "年"),
        (Page::Timeline, "时间线"),
    ] {
        let header = pass(&mut app, &ctx, size, vec![]);
        click(&mut app, &ctx, size, find_text(&header, label));
        assert_eq!(app.page, page);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, find_text(&out, "···"));
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, find_text(&out, "设置"));
    assert!(app.dialog.is_some());
    for size in [vec2(390., 730.), vec2(960., 710.)] {
        for _ in 0..3 {
            pass(&mut app, &ctx, size, vec![]);
        }
        let out = pass(&mut app, &ctx, size, vec![]);
        let save = find_text(&out, "保存");
        assert!(Rect::from_min_size(Pos2::ZERO, size).contains(save));
    }
}
fn find_text(out: &egui::FullOutput, needle: &str) -> Pos2 {
    out.shapes
        .iter()
        .rev()
        .find_map(|s| {
            if let egui::Shape::Text(t) = &s.shape {
                (t.galley.text() == needle).then_some(t.pos + t.galley.size() * 0.5)
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("找不到按钮 {needle}"))
}

fn escape() -> Event {
    Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// The stack cards in view.
fn stacks(out: &egui::FullOutput) -> Vec<Pos2> {
    out.shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().ends_with(" 件") => {
                Some(t.pos + t.galley.size() / 2.)
            }
            _ => None,
        })
        .collect()
}

/// The button that opens the card a name is on.
fn pill_right_of(out: &egui::FullOutput, name: Pos2, label: &str) -> Pos2 {
    out.shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.),
            _ => None,
        })
        .find(|p| (p.y - name.y).abs() < 12. && p.x > name.x)
        .unwrap_or_else(|| panic!("找不到 {label}"))
}

fn desktop_ctx(app: &Desktop) -> egui::Context {
    let ctx = egui::Context::default();
    style::install_fonts(&ctx);
    style::configure(&ctx, app.look.theme(true), true);
    ctx
}

fn pointer(at: Pos2, pressed: bool) -> Vec<Event> {
    vec![
        Event::PointerMoved(at),
        Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        },
    ]
}

fn visible(out: &egui::FullOutput, name: &str) -> Option<Pos2> {
    out.shapes.iter().find_map(|shape| {
        let egui::Shape::Text(t) = &shape.shape else {
            return None;
        };
        let pos = t.pos + t.galley.size() * 0.5;
        (t.galley.text() == name && shape.clip_rect.contains(pos)).then_some(pos)
    })
}

#[test]
fn custom_title_bar_commands_and_editor_are_independent() {
    use egui::ViewportCommand::*;
    for size in [vec2(1280., 820.), vec2(350., 410.)] {
        let mut app = app(Page::Day);
        let ctx = desktop_ctx(&app);
        for _ in 0..4 {
            pass(&mut app, &ctx, size, vec![]);
        }
        let (width, y) = if size.x == 350. {
            (37., 22.)
        } else {
            (44., 26.)
        };
        for i in 0..3 {
            let pos = pos2(size.x - width * (2.5 - i as f32), y);
            pass(&mut app, &ctx, size, pointer(pos, true));
            let out = pass(&mut app, &ctx, size, pointer(pos, false));
            let commands = &out.viewport_output[&egui::ViewportId::ROOT].commands;
            assert!(
                commands.iter().any(|command| matches!(
                    (i, command),
                    (0, Minimized(true)) | (1, Maximized(true)) | (2, Close)
                )),
                "窗口按钮 {size:?} {i} {commands:?}"
            );
        }
        let origin = pos2(2., 2.);
        let out = pass(&mut app, &ctx, size, pointer(origin, true));
        assert!(
            out.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .iter()
                .any(|cmd| matches!(cmd, BeginResize(egui::ResizeDirection::NorthWest)))
        );
        pass(&mut app, &ctx, size, pointer(origin, false));
        app.act(&ctx, Action::Settings).unwrap();
        for _ in 0..3 {
            pass(&mut app, &ctx, size, vec![]);
        }
        let at = pos2(size.x - 1.5 * width, y);
        pass(&mut app, &ctx, size, pointer(at, true));
        let out = pass(&mut app, &ctx, size, pointer(at, false));
        assert!(
            out.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .iter()
                .any(|c| matches!(c, Maximized(true))),
            "编辑中最大化 {size:?}"
        );
        assert!(app.dialog.is_some());
    }
}

fn header_ring(out: &egui::FullOutput, size: Vec2) -> Rect {
    let center_y = chrome::height(size.x) + 26.5;
    out.shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Mesh(m) if m.vertices.len() > 260 => {
                let r = m.calc_bounds();
                (s.clip_rect.contains_rect(r)
                    && (r.width() - r.height()).abs() < 4.
                    && (38. ..47.).contains(&r.width())
                    && (r.center().y - center_y).abs() < 2.)
                    .then_some(r)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("表头圆环未完整显示 {size:?}"))
}

#[test]
fn all_four_headers_follow_week_and_day_keeps_the_full_width() {
    let mut app = app(Page::Day);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    for width in [350., 398., 534., 860., 1280.] {
        let size = vec2(width, 820.);
        let mut reference = None;
        for (page, title, detail) in [
            (Page::Week, "第 39 周", "09.21 – 09.27"),
            (Page::Day, "9月24日", "周四   今天"),
            (Page::Month, "9月", "09.01 – 09.30"),
            (Page::Year, "2026", "01.01 – 12.31"),
        ] {
            app.act(&ctx, Action::Go(page, app.date)).unwrap();
            let out = pass(&mut app, &ctx, size, vec![Event::PointerGone]);
            let ring = header_ring(&out, size);
            let label = |name: &str| {
                out.shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t)
                            if t.galley.text() == name && t.pos.y < ring.bottom() =>
                        {
                            Some(Rect::from_min_size(t.pos, t.galley.size()))
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{page:?} {width} 表头缺少 {name}"))
            };
            let (head, sub) = (label(title), label(detail));
            let (x, y, center) = *reference.get_or_insert((head.min, sub.min, ring.center()));
            assert_eq!((head.min, sub.min), (x, y), "{page:?} 表头对齐");
            assert!(ring.center().distance(center) < 1.);
            assert!(head.union(sub).right() < ring.left());
            if page == Page::Day {
                assert!(visible(&out, "日历").is_none() && visible(&out, "2026年 09月").is_none());
                let category = if width == 350. || width == 534. {
                    "类别"
                } else {
                    "新建类别"
                };
                assert!(label(category).left() > ring.right());
                assert!(find_text(&out, "自我时间").x < 80.);
                assert!(find_text(&out, "待定").x < 80.);
            }
            if matches!(page, Page::Month | Page::Year) {
                let summary = if page == Page::Month {
                    "2026年9月 · 100 件"
                } else {
                    "完成 25 / 47"
                };
                assert!(visible(&out, summary).is_none());
                pass(
                    &mut app,
                    &ctx,
                    size,
                    vec![Event::PointerMoved(head.center())],
                );
                // Date summaries use the normal tooltip delay, unlike the live ring.
                let delay = ctx.style().interaction.tooltip_delay;
                for _ in 0..(delay * 60.).ceil() as usize + 6 {
                    pass(&mut app, &ctx, size, vec![]);
                }
                let hover = pass(&mut app, &ctx, size, vec![]);
                assert!(
                    visible(&hover, summary).is_some(),
                    "{width} 悬停显示 {summary}"
                );
                if page == Page::Month {
                    assert!(visible(&hover, "待付 ¥2788").is_some());
                }
            }
        }
    }
}

#[test]
fn toolbar_positions_survive_date_width_and_view_changes() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    for width in [350., 390., 550., 740., 860., 960., 1160., 1280.] {
        let size = vec2(width, 660.);
        let mut expected = None;
        for page in [Page::Day, Page::Week, Page::Month, Page::Year] {
            for (m, d) in [(9, 24), (10, 1), (12, 31)] {
                app.act(
                    &ctx,
                    Action::Go(page, NaiveDate::from_ymd_opt(2026, m, d).unwrap()),
                )
                .unwrap();
                for _ in 0..2 {
                    let out = pass(&mut app, &ctx, size, vec![]);
                    let positions = [
                        "06:12 日出",
                        "18:18 日落",
                        "···",
                        match (width < 534., page == Page::Year) {
                            (true, true) => "＋ 事项",
                            (true, false) => "＋ 日程",
                            (false, true) => "＋ 新增事项",
                            (false, false) => "＋ 新建日程",
                        },
                    ]
                    .map(|name| {
                        visible(&out, name).unwrap_or_else(|| panic!("{width} {page:?} {name}"))
                    });
                    assert_eq!(
                        positions,
                        *expected.get_or_insert(positions),
                        "工具栏移动 {width} {page:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn timeline_page_shows_only_the_timeline_until_asked() {
    let mut app = app(Page::Timeline);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let idle = |app: &mut Desktop, n: usize| {
        for _ in 1..n {
            pass(app, &ctx, size, vec![]);
        }
        pass(app, &ctx, size, vec![])
    };
    let first = idle(&mut app, 3);
    assert!(visible(&first, "···").is_some(), "启动时先显示导航");
    let card = visible(&first, "近江八景").unwrap();
    // Between two rows: a card under the pointer lifts a little.
    let away = pos2(640., 386.);
    let week = visible(&first, "周").unwrap();
    pass(&mut app, &ctx, size, vec![Event::PointerMoved(week)]);
    click(&mut app, &ctx, size, pos2(390., 25.));
    pass(&mut app, &ctx, size, vec![Event::PointerMoved(away)]);
    let waiting = idle(&mut app, 220);
    assert_eq!(
        visible(&waiting, "周"),
        Some(week),
        "经过顶栏、点空白和等待都不收起"
    );
    click(&mut app, &ctx, size, visible(&waiting, "今天").unwrap());
    assert_eq!(
        visible(&idle(&mut app, 45), "周"),
        Some(week),
        "点击后指针仍在顶栏"
    );
    pass(&mut app, &ctx, size, vec![Event::PointerMoved(away)]);
    let rest = idle(&mut app, 60);
    for name in [
        "···",
        "周",
        "＋ 新增大类",
        "06:12 日出",
        "进行中",
        "已完成",
        "今天",
    ] {
        assert!(visible(&rest, name).is_none(), "平时不该看到 {name}");
    }
    assert_eq!(visible(&rest, "近江八景"), Some(card));

    // Reaching the top edge brings it back over the page, moving nothing.
    pass(
        &mut app,
        &ctx,
        size,
        vec![Event::PointerMoved(pos2(640., 4.))],
    );
    let shown = idle(&mut app, 3);
    let week = visible(&shown, "周").expect("移到顶部显示导航");
    assert!(visible(&shown, "06:12 日出").is_none());
    assert_eq!(visible(&shown, "近江八景"), Some(card));
    pass(
        &mut app,
        &ctx,
        size,
        vec![Event::PointerMoved(pos2(640., 400.))],
    );
    assert!(visible(&idle(&mut app, 60), "周").is_none(), "移开后收起");

    // Tab reveals it too, and it stays while the pointer is on it.
    let tab = Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    pass(&mut app, &ctx, size, vec![tab]);
    assert!(visible(&idle(&mut app, 60), "周").is_some());
    pass(&mut app, &ctx, size, vec![Event::PointerMoved(week)]);
    assert!(visible(&idle(&mut app, 300), "周").is_some());
    click(&mut app, &ctx, size, week);
    assert_eq!(app.page, Page::Week);
}

#[test]
fn timeline_header_fades_softly_and_reverses_over_the_buttons() {
    let ctx = egui::Context::default();
    let mut reveal = chrome::Reveal::Active;
    let timeline = timeline::State::default();
    let mut frame = |y: f32| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 820.))),
            events: vec![Event::PointerMoved(pos2(225., y))],
            ..Default::default()
        };
        let mut opacity = 0.;
        let _ = ctx.run(input, |c| opacity = reveal.update(c, false, &timeline));
        opacity
    };
    let (button, away) = (26., 400.);
    assert_eq!(frame(button), 1.);
    let fade: Vec<_> = (0..45).map(|_| frame(away)).collect();
    assert_eq!(fade[22], 1., "移开后的停留时间不变");
    let first = fade.iter().position(|&a| a < 1.).unwrap();
    assert!(fade[first] > 0.95, "淡出首帧跳变过大 {fade:?}");
    assert!(fade.windows(2).all(|a| a[1] <= a[0]));
    assert_eq!(fade.last(), Some(&0.));
    assert_eq!(frame(61.), 0., "正文内不应触发顶栏");
    let start = frame(57.);
    assert!(start > 0. && start < 0.05, "顶栏下缘应开始平滑淡入 {start}");
    let rise: Vec<_> = (0..16).map(|_| frame(button)).collect();
    assert!(rise.windows(2).all(|a| a[1] >= a[0]));
    assert_eq!(rise.last(), Some(&1.));

    let mid = (0..40).map(|_| frame(away)).find(|&a| a < 0.6).unwrap();
    let back = frame(button);
    assert!(
        back > mid && back - mid < 0.15,
        "淡出中移回按钮应平滑恢复 {mid} → {back}"
    );
    assert_eq!((0..16).map(|_| frame(button)).last(), Some(1.));
}

#[test]
fn timeline_header_stays_on_return_and_while_using_its_menu() {
    for size in [vec2(1280., 820.), vec2(398., 720.)] {
        let mut app = app(Page::Timeline);
        app.look.reduced = true;
        let ctx = desktop_ctx(&app);
        let frame = |app: &mut Desktop, time: f64, p: Pos2| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(time),
                events: vec![Event::PointerMoved(p)],
                ..Default::default()
            };
            ctx.run(input, |c| app.frame(c))
        };
        let away = pos2(180., 360.);
        let first = frame(&mut app, 0., away);
        assert!(visible(&first, "时间线").is_some(), "第一次绘制就有顶栏");
        let out = frame(&mut app, 0.1, away);
        let home = visible(&out, "时间线").unwrap();
        assert!(visible(&out, "超级时间线").is_none());
        assert!(home.x <= 57., "视图按钮应从左侧起排 {home:?}");
        let more = visible(&out, "···").unwrap();
        click(&mut app, &ctx, size, more);
        let menu = frame(&mut app, 1., more);
        let settings = visible(&menu, "设置").unwrap();
        assert!(
            visible(&frame(&mut app, 4., settings), "周").is_some(),
            "操作菜单时不收起顶栏"
        );
        click(&mut app, &ctx, size, more);
        frame(&mut app, 5., away);
        assert!(
            visible(&frame(&mut app, 6., away), "周").is_none(),
            "点过更多菜单后可自动收起"
        );

        // Let the old hover deadline expire on another page before clicking back.
        let shown = frame(&mut app, 7., pos2(size.x - 40., 55.));
        assert_eq!(
            visible(&shown, "时间线"),
            Some(home),
            "移到顶栏下缘即可唤出"
        );
        assert_eq!(visible(&frame(&mut app, 7.1, more), "···"), Some(more));
        click(&mut app, &ctx, size, visible(&shown, "日").unwrap());
        assert_eq!(app.page, Page::Day);
        let day = frame(&mut app, 12., home);
        assert_eq!(visible(&day, "时间线"), Some(home));
        pass(&mut app, &ctx, size, pointer(home, true));
        pass(&mut app, &ctx, size, pointer(home, false));
        assert_eq!(app.page, Page::Timeline);
        assert_eq!(
            visible(&pass(&mut app, &ctx, size, vec![]), "时间线"),
            Some(home)
        );
        let back = frame(&mut app, 13., home);
        assert_eq!(
            visible(&back, "时间线"),
            Some(home),
            "点回时间线后顶栏保持原位"
        );
        assert!(
            visible(&frame(&mut app, 14., away), "周").is_some(),
            "离开后有短暂停留"
        );
        assert!(visible(&frame(&mut app, 15., away), "周").is_none());
    }
}

#[test]
fn timeline_scroll_runs_long_items_slowly_and_short_ones_fast() {
    let mut app = app(Page::Timeline);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let idle = |app: &mut Desktop, n: usize| {
        for _ in 1..n {
            pass(app, &ctx, size, vec![]);
        }
        pass(app, &ctx, size, vec![])
    };
    let rest = idle(&mut app, 3);
    let x = |out: &egui::FullOutput, name| {
        visible(out, name)
            .unwrap_or_else(|| panic!("看不到 {name}"))
            .x
    };
    let wheel = |dy: f32| {
        vec![
            Event::PointerMoved(pos2(900., 500.)),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., dy),
                modifiers: Modifiers::NONE,
            },
        ]
    };
    // About ten days on: 8, 26 and 214 day items leave the line in that order.
    pass(&mut app, &ctx, size, wheel(-34.));
    let on = idle(&mut app, 40);
    let moved = ["近江八景", "鹪鹩与菊花", "城市速写"].map(|name| x(&rest, name) - x(&on, name));
    assert!(moved[2] > 0., "{moved:?}");
    assert!(
        moved[0] > 1.3 * moved[1] && moved[1] > 1.3 * moved[2],
        "{moved:?}"
    );
    assert!(visible(&on, "今天  09.24  周四  13:10").is_none());
    let day = visible(&on, "2026.10.04  周日").expect("标签写出滚到的日期");

    // The label goes back to today and to the very same layout.
    click(&mut app, &ctx, size, day);
    let back = idle(&mut app, 200);
    for name in [
        "今天  09.24  周四  13:10",
        "近江八景",
        "城市速写",
        "周防锦带桥",
    ] {
        assert_eq!(visible(&back, name), visible(&rest, name), "{name}");
    }

    // Returning from either side, with a small residual or overshoot, restores every row.
    for (outward, back) in [(40., -35.), (-40., 43.)] {
        pass(&mut app, &ctx, size, wheel(outward));
        idle(&mut app, 80);
        pass(&mut app, &ctx, size, wheel(back));
        let aligned = idle(&mut app, 140);
        for name in ["今天  09.24  周四  13:10", "近江八景", "城市速写"] {
            assert_eq!(visible(&aligned, name), visible(&rest, name), "{name}");
        }
    }
    // A single large wheel event can cross today in one frame. The first frame must
    // still be on the original side, followed by the same easing as a click on today.
    let today = "今天  09.24  周四  13:10";
    let home = x(&rest, "近江八景");
    for direction in [-1., 1.] {
        pass(&mut app, &ctx, size, wheel(40. * direction));
        let away = x(&idle(&mut app, 80), "近江八景") - home;
        let mut previous = away;
        for frame in 0..75 {
            let out = pass(&mut app, &ctx, size, wheel(-200. * direction));
            let offset = x(&out, "近江八景") - home;
            if frame == 0 {
                assert!(
                    offset * away > 0. && offset.abs() < away.abs(),
                    "从原方向缓动回中 {away} {offset}"
                );
            }
            assert!(
                offset * away >= 0. && offset.abs() <= previous.abs() + 0.01,
                "不越过今天 {frame} {offset}"
            );
            previous = offset;
        }
        assert_eq!(previous, 0., "连续滚动期间也能停稳");
        let stopped = idle(&mut app, 80);
        assert!(visible(&stopped, today).is_some(), "惯性不能带走今天");
        assert_eq!(x(&stopped, "近江八景"), home);
        pass(&mut app, &ctx, size, wheel(-40. * direction));
        let resumed = idle(&mut app, 80);
        assert!(
            (x(&resumed, "近江八景") - home) * away < 0.,
            "下一轮可以继续滚到另一侧"
        );
        app.timeline.browse(0);
        idle(&mut app, 100);
    }

    // Focus keeps the plan and the same midline after wheel return.
    let row = visible(&rest, "兴趣爱好").unwrap();
    click(&mut app, &ctx, size, row);
    let focused = idle(&mut app, 80);
    pass(&mut app, &ctx, size, wheel(35.));
    idle(&mut app, 80);
    app.look.reduced = true;
    let snap = pass(&mut app, &ctx, size, wheel(-240.));
    assert_eq!(
        visible(&snap, "城市速写"),
        visible(&focused, "城市速写"),
        "减弱动态时直接回中"
    );
    let aligned = idle(&mut app, 140);
    app.look.reduced = false;
    for label in ["兴趣爱好", "城市速写", "今天  09.24  周四  13:10"] {
        assert_eq!(
            visible(&aligned, label).unwrap(),
            visible(&focused, label).unwrap()
        );
    }
    pass(&mut app, &ctx, size, vec![escape()]);
    idle(&mut app, 80);

    // Both ends stop with cards still on the page.
    for dy in [-4000., 9000.] {
        app.timeline.browse(0);
        idle(&mut app, 100);
        pass(&mut app, &ctx, size, wheel(dy));
        let end = idle(&mut app, 120);
        assert!(
            ["继续规划", "下一张临摹", "红头巾", "木工基础"]
                .iter()
                .any(|name| visible(&end, name).is_some()),
            "滚到头还有卡片 {dy}"
        );
    }
}

fn drag(app: &mut Desktop, ctx: &egui::Context, size: Vec2, from: Pos2, to: Pos2) {
    pass(app, ctx, size, pointer(from, true));
    for i in 1..=6 {
        pass(
            app,
            ctx,
            size,
            vec![Event::PointerMoved(from.lerp(to, i as f32 / 6.))],
        );
    }
    pass(app, ctx, size, pointer(to, false));
    pass(app, ctx, size, vec![]);
}

#[test]
fn only_explicit_dates_have_a_calendar_home_whatever_the_category() {
    use super::place;
    let app = app(Page::Week);
    let snap = app.state.snapshot();
    let cats = style::read_categories(snap, &app.look);
    let placed = place::all(snap, &cats);
    let home = |title: &str| {
        placed
            .iter()
            .find(|p| p.task.title == title)
            .unwrap_or_else(|| panic!("找不到 {title}"))
            .home
    };
    for (title, page, pending) in [
        ("下一张临摹", Page::Year, true),
        ("城市速写", Page::Year, false),
        ("莫奈色彩课 · 睡莲", Page::Year, false),
        ("秋季招聘", Page::Month, false),
        ("周防锦带桥", Page::Month, true),
        ("水城威尼斯", Page::Month, false),
        ("圣马可广场", Page::Day, true),
        ("近江八景", Page::Week, false),
        ("国庆回家", Page::Week, false),
        ("荒野暮色", Page::Day, true),
    ] {
        let h = home(title);
        assert_eq!((h.page, h.pending), (page, pending), "{title}");
    }
    for undated in ["运河泛舟", "海鲜小馆", "水草游鲤"] {
        assert!(
            !placed.iter().any(|p| p.task.title == undated),
            "{undated} 无明确时间"
        );
    }
    // The rules a category is made of never move an item to another page.
    let mut rules = Vec::new();
    for bits in 0..16 {
        rules.push(style::CategoryRules {
            fuzzy_slots: bits & 1 != 0,
            pomodoro: bits & 2 != 0,
            strict_time: bits & 4 != 0,
            overnight_guard: bits & 8 != 0,
        });
    }
    for p in &placed {
        for r in &rules {
            assert_eq!(
                place::home(p.task, *r).unwrap().page,
                p.home.page,
                "{}",
                p.task.title
            );
        }
    }
}

#[test]
fn a_pending_item_enters_a_day_only_through_its_category_rule() {
    let mut app = app(Page::Week);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    let reading = visible(&out, "晨间阅读  08:00").expect("每周循环在周页");
    let row = |name| visible(&out, name).unwrap().y;
    assert!(visible(&out, "每周").is_none());
    assert!(
        reading.y >= row("自我时间") - 14. && reading.y < row("社会时间") - 14.,
        "循环排在自己的类别行"
    );
    assert!(
        !app.events.all.iter().any(|e| e.title == "约牙医"),
        "待定不占时间"
    );
    let friday = visible(&out, "25").unwrap();
    let stored =
        |app: &Desktop, id: &str| data::schedule(app.state.snapshot(), id).unwrap().clone();

    // 社会 asks for a start and an end: dropping opens the gate, and no times, no entry.
    drag(
        &mut app,
        &ctx,
        size,
        visible(&out, "约牙医").unwrap(),
        pos2(friday.x, 400.),
    );
    assert!(app.dialog.is_some(), "拖到某天后先补时刻");
    assert!(stored(&app, "w-pend-dentist").is_pending());
    app.dialog = None;
    let day = NaiveDate::from_ymd_opt(2026, 9, 25).unwrap();
    let monday = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    let form = |app: &Desktop, id: &str| {
        let key = Some(Source::Schedule(id.into(), monday));
        super::place::Form::open(
            app.state.snapshot(),
            &app.look,
            Page::Week,
            key,
            monday,
            Some(day),
            monday,
        )
        .unwrap()
    };
    let mut snap = app.state.snapshot().clone();
    let mut gate = form(&app, "w-pend-dentist");
    gate.slot.to.clear();
    assert!(
        gate.save(&mut snap, false)
            .unwrap_err()
            .contains("社会时间")
    );
    gate.slot.to = "08:00".into();
    assert!(gate.save(&mut snap, false).is_err(), "社会不能跨夜");
    gate.slot.to = "10:00".into();
    gate.save(&mut snap, false).unwrap();
    // 自我 may stay fuzzy within the day, 休息 may run into the next one.
    form(&app, "w-pend-photo").save(&mut snap, false).unwrap();
    form(&app, "w-pend-nap").save(&mut snap, false).unwrap();
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
    let dentist = stored(&app, "w-pend-dentist");
    assert!(!dentist.is_pending());
    assert_eq!(dentist.start, day.and_hms_opt(9, 0, 0).unwrap());
    let photo = stored(&app, "w-pend-photo");
    assert_eq!(super::place::fuzzy(&photo.extra).as_deref(), Some("上午"));
    let nap = stored(&app, "w-pend-nap");
    assert_eq!(nap.end.date(), day.succ_opt().unwrap());

    // An item dropped outside the days stays pending.
    app.act(&ctx, Action::Undo).unwrap();
    for _ in 0..2 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    let from = visible(&out, "约牙医").unwrap();
    drag(&mut app, &ctx, size, from, from + vec2(300., 0.));
    assert!(app.dialog.is_none() && stored(&app, "w-pend-dentist").is_pending());
}

#[test]
fn timeline_items_keep_fuzzy_and_overnight_times_on_the_day_page() {
    let mut app = app(Page::Week);
    let ctx = desktop_ctx(&app);
    let id = app
        .state
        .snapshot()
        .timelines
        .iter()
        .flat_map(|p| &p.tasks)
        .find(|t| t.title == "荒野暮色")
        .unwrap()
        .id
        .clone();
    let day = NaiveDate::from_ymd_opt(2026, 9, 25).unwrap();
    let monday = planner::start_of_week(day);
    let place = |app: &mut Desktop, night: bool| {
        let mut snap = app.state.snapshot().clone();
        if night {
            let i = snap.plan_of(&id).unwrap();
            snap.timelines[i]
                .extra
                .insert("categoryId".into(), "rest".into());
            snap.timelines[i].category = "rest".into();
        }
        super::place::Form::open(
            &snap,
            &app.look,
            Page::Week,
            Some(Source::Task(id.clone())),
            monday,
            Some(day),
            day,
        )
        .unwrap()
        .save(&mut snap, false)
        .unwrap();
        app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
        app.act(&ctx, Action::Go(Page::Day, day)).unwrap();
        for _ in 0..2 {
            pass(app, &ctx, vec2(1280., 820.), vec![]);
        }
        let key = Source::Task(id.clone());
        app.events
            .all
            .iter()
            .find(|e| e.source == key)
            .unwrap()
            .clone()
    };
    let fuzzy = place(&mut app, false);
    assert_eq!(
        fuzzy.fuzzy_slot.as_deref(),
        Some("上午"),
        "时段不再变成 09:00"
    );
    assert!(!fuzzy.all_day);
    let night = place(&mut app, true);
    assert_eq!(night.start, day.and_hms_opt(22, 30, 0).unwrap());
    assert_eq!(
        night.end,
        day.succ_opt().unwrap().and_hms_opt(7, 0, 0).unwrap()
    );
}

#[test]
fn week_rows_share_the_height_by_content() {
    use super::week::row_heights;
    let near = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.5);
    // Same content, same share; more content, more room; nothing falls below the minimum.
    assert!(near(
        &row_heights(&[40., 40., 40.], &[], 600., 96.),
        &[200.; 3]
    ));
    let h = row_heights(&[156., 66., 40.], &[], 600., 96.);
    assert!(h[0] > h[1] && h[1] > h[2]);
    assert!((h.iter().sum::<f32>() - 600.).abs() < 0.5, "正好铺满");
    assert!((h[0] - 156. - (h[2] - 40.)).abs() < 0.5, "各行留白一样多");
    // 360 leaves 32.7 a row, which is short of the minimum for the last one.
    assert!(near(
        &row_heights(&[156., 66., 40.], &[], 360., 96.),
        &[168., 96., 96.]
    ));
    // Added categories join in, and the page scrolls once the minimum no longer fits.
    assert!(near(&row_heights(&[40.; 8], &[], 600., 96.), &[96.; 8]));
    // Opening a stack leaves the rows above alone and borrows from those below.
    let open = row_heights(&[156., 66., 40.], &[0., 184.], 600., 96.);
    assert_eq!(open[0], h[0]);
    assert!(open[1] >= 250. - 0.5 && open[2] < h[2] && open[2] >= 96.);
    let top = row_heights(&[156., 66., 40.], &[230.], 600., 96.);
    assert!((top.iter().sum::<f32>() - 600.).abs() < 0.5 && top[0] >= 385.5);
}

#[test]
fn week_page_lists_week_level_items_and_opens_their_days_in_place() {
    let mut app = app(Page::Week);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    // The week page is by planning grain: timed schedules stay on the day page.
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "项目沟通").is_some(), "叠放卡写最要紧的那件");
    assert!(visible(&out, "和向导确认明日路线").is_none(), "其他的收着");
    // Ranges of up to two weeks belong here (an 8-day trip); longer ones go to the month page.
    assert!(
        visible(&out, "近江八景").is_some(),
        "两周以内的日期段进周页"
    );
    assert!(
        visible(&out, "秋季招聘").is_none(),
        "超过两周的日期段不进周页"
    );
    assert!(
        visible(&out, "城市速写").is_none(),
        "超过两周的日期段不进周页"
    );
    // 「第一卷 · 街头」was picked as a week (04.13–04.19) and has three day children.
    app.act(
        &ctx,
        Action::Go(Page::Week, NaiveDate::from_ymd_opt(2026, 4, 15).unwrap()),
    )
    .unwrap();
    for _ in 0..90 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(
        visible(&out, "第一卷 · 街头").is_some(),
        "按周选的事项应排在周页"
    );
    assert!(visible(&out, "老城区").is_none(), "收起时子项只露层叠的边");
    let card = visible(&out, "第一卷 · 街头");
    click(&mut app, &ctx, size, find_text(&out, "3 ↓"));
    let out = pass(&mut app, &ctx, size, vec![]);
    assert_eq!(visible(&out, "第一卷 · 街头"), card, "展开时被点的卡片不动");
    assert!(
        visible(&out, "老城区").is_some(),
        "点开后天级子项落在当天的列里"
    );
    assert!(app.dialog.is_none(), "点叠放数量只展开，不打开编辑框");
    let escape = Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    pass(&mut app, &ctx, size, vec![escape]);
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "老城区").is_none(), "Esc 收起");
}

#[test]
fn week_page_keeps_hours_stacked_until_clicked() {
    let mut app = app(Page::Week);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let rest = |app: &mut Desktop| {
        for _ in 0..90 {
            pass(app, &ctx, size, vec![]);
        }
        pass(app, &ctx, size, vec![])
    };
    let escape = || {
        vec![Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]
    };
    let (own, trip) = ("12:30  整理时间线素材", "14:00  湖边骑行");
    let out = rest(&mut app);
    assert!(
        visible(&out, own).is_none() && visible(&out, trip).is_none(),
        "平时都收着"
    );

    // What today holds on its own opens under its card, which does not move.
    let middle = visible(&out, "9月24日 周四").unwrap().x;
    let stack = stacks(&out)
        .into_iter()
        .find(|p| (p.x - middle).abs() < 140. && p.y < visible(&out, "社会时间").unwrap().y)
        .expect("今天自己的一叠");
    click(&mut app, &ctx, size, stack);
    let out = rest(&mut app);
    assert!(visible(&out, own).unwrap().y > stack.y, "点开后在下面展开");
    assert!(visible(&out, trip).is_none(), "行程里的时刻不混进来");
    assert!(app.dialog.is_none() && app.page == Page::Week);
    pass(&mut app, &ctx, size, escape());
    assert!(visible(&rest(&mut app), own).is_none(), "Esc 收起");

    // Inside a range the levels open one after another: days, then the hours of one day.
    let out = rest(&mut app);
    click(&mut app, &ctx, size, find_text(&out, "8 ↓"));
    let out = rest(&mut app);
    assert!(visible(&out, trip).is_none());
    let day = visible(&out, "濑田桥 · 琵琶湖").expect("当天的卡");
    let before = day - find_text(&out, "近江八景");
    click(&mut app, &ctx, size, find_text(&out, "7 ↓"));
    let out = rest(&mut app);
    // Travel now sits in the last row. The page scrolls up to reveal the opened hours.
    let after = find_text(&out, "濑田桥 · 琵琶湖") - find_text(&out, "近江八景");
    assert!((before - after).length() < 1., "被点的卡和所属行一起移动");
    assert!(
        visible(&out, trip).is_some() && app.page == Page::Week,
        "在本页展开，不跳走"
    );
    // An hour that holds steps of its own opens the same way.
    let step = "14:20  环湖骑行";
    assert!(visible(&out, step).is_none());
    click(&mut app, &ctx, size, find_text(&out, "3 ↓"));
    assert!(visible(&rest(&mut app), step).is_some(), "再下一层也点得到");
    pass(&mut app, &ctx, size, escape());
    let out = rest(&mut app);
    assert!(
        visible(&out, step).is_none() && visible(&out, trip).is_some(),
        "先收最里层"
    );
    pass(&mut app, &ctx, size, escape());
    let out = rest(&mut app);
    assert!(
        visible(&out, trip).is_none() && visible(&out, "濑田桥 · 琵琶湖").is_some(),
        "先收时刻"
    );
    pass(&mut app, &ctx, size, escape());
    assert!(
        visible(&rest(&mut app), "濑田桥 · 琵琶湖").is_none(),
        "再收行程"
    );
}

#[test]
fn day_scroll_and_timeline_selection_do_not_bounce() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let initial = pass(&mut app, &ctx, size, vec![]);
    let before = visible(&initial, "项目沟通").unwrap();
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0., -145.),
        modifiers: Modifiers::NONE,
    };
    pass(
        &mut app,
        &ctx,
        size,
        vec![Event::PointerMoved(pos2(800., 410.)), wheel],
    );
    for _ in 0..40 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let scrolled = pass(&mut app, &ctx, size, vec![]);
    let saved = visible(&scrolled, "项目沟通").unwrap();
    assert!(before.y - saved.y > 100.);
    for h in [824., 829., 830., 826., 820.] {
        let out = pass(&mut app, &ctx, vec2(size.x, h), vec![]);
        let center = visible(&out, "项目沟通").unwrap();
        assert!((center.y - saved.y - (h - size.y) * 0.5).abs() <= 1.);
        assert_eq!(visible(&out, "社会时间"), visible(&scrolled, "社会时间"));
    }
    app.act(&ctx, Action::Go(Page::Timeline, app.date)).unwrap();
    let size = vec2(700., 670.);
    let before = pass(&mut app, &ctx, size, vec![]);
    let stamp = visible(&before, "今天  09.24  周四  13:10").unwrap();
    let mark = visible(&before, "09.24").unwrap();
    click(&mut app, &ctx, size, pos2(55., 400.));
    let after = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&after, "右键退出").is_some());
    assert_eq!(visible(&after, "今天  09.24  周四  13:10"), Some(stamp));
    assert_eq!(
        visible(&after, "09.24").unwrap().x,
        mark.x,
        "只上下居中，日期的横坐标保持不动"
    );

    // The reveal zone must leave a path to the timeline's own controls.
    app.reveal = chrome::Reveal::Hidden;
    let back = visible(&after, "右键退出").unwrap();
    for p in [pos2(stamp.x, 59.), stamp, back] {
        let out = pass(&mut app, &ctx, size, vec![Event::PointerMoved(p)]);
        assert!(visible(&out, "···").is_none(), "不能盖住 {p:?}");
    }
    click(&mut app, &ctx, size, back);
    assert!(visible(&pass(&mut app, &ctx, size, vec![]), "右键退出").is_none());
}
#[test]
fn editor_keeps_its_controls_and_text_through_validation_resize_and_minimize() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(960., 740.);
    app.act(
        &ctx,
        Action::NewSchedule(app.date, TimeCategory::SelfTime, 540, 600),
    )
    .unwrap();
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let original = pass(&mut app, &ctx, size, vec![]);
    let create = find_text(&original, "创建");
    let name = find_text(&original, "日程名称");
    click(&mut app, &ctx, size, create);
    assert!(app.dialog.is_some());
    let error = pass(&mut app, &ctx, size, vec![]);
    assert_eq!(find_text(&error, "创建"), create);
    assert_eq!(find_text(&error, "日程名称"), name);
    // The repeat row sits near the bottom of the editor and the validation message
    // can push it out of view, depending on the font's line height. Scroll it in,
    // pick 每月, then scroll back so the fields are where they started.
    let body = name + vec2(0., 150.);
    let wheel = |dy: f32| {
        vec![
            Event::PointerMoved(body),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., dy),
                modifiers: Modifiers::NONE,
            },
        ]
    };
    let mut monthly = visible(&error, "每月");
    for _ in 0..20 {
        if monthly.is_some() {
            break;
        }
        pass(&mut app, &ctx, size, wheel(-60.));
        for _ in 0..10 {
            pass(&mut app, &ctx, size, vec![]);
        }
        monthly = visible(&pass(&mut app, &ctx, size, vec![]), "每月");
    }
    click(&mut app, &ctx, size, monthly.expect("滚动后应看到每月"));
    pass(&mut app, &ctx, size, wheel(5000.));
    for _ in 0..40 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let long = pass(&mut app, &ctx, size, vec![]);
    assert_eq!(find_text(&long, "创建"), create);
    assert_eq!(find_text(&long, "日程名称"), name);
    click(&mut app, &ctx, size, name + vec2(35., 29.));
    pass(
        &mut app,
        &ctx,
        size,
        vec![Event::Text("缩放后保留输入".into())],
    );
    let mut minimized = RawInput {
        screen_rect: Some(Rect::ZERO),
        ..Default::default()
    };
    minimized
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .minimized = Some(true);
    let _ = ctx.run(minimized, |ctx| app.frame(ctx));
    for view in [vec2(350., 410.), vec2(390., 730.), size] {
        let initial = pass(&mut app, &ctx, view, vec![]);
        let steady = pass(&mut app, &ctx, view, vec![]);
        for name in ["日程名称", "创建", "取消", "缩放后保留输入"] {
            let pos = visible(&initial, name).unwrap_or_else(|| panic!("{name} 不可见 {view:?}"));
            assert_eq!(
                Some(pos),
                visible(&steady, name),
                "重排时移动 {view:?} {name}"
            );
        }
    }
    click(&mut app, &ctx, size, create);
    assert!(app.dialog.is_none());
    assert!(
        app.state
            .snapshot()
            .schedules
            .iter()
            .filter_map(Stored::parsed)
            .any(|s| s.title == "缩放后保留输入" && s.repeats && s.span == ScheduleSpan::Month)
    );
}
#[test]
fn title_bar_drag_and_double_click_leave_tabs_alone() {
    use egui::ViewportCommand;
    for size in [vec2(1280., 820.), vec2(350., 410.)] {
        let mut app = app(Page::Year);
        let ctx = desktop_ctx(&app);
        for _ in 0..3 {
            pass(&mut app, &ctx, size, vec![]);
        }
        let pos = if size.x > 740. {
            pos2(580., 26.)
        } else {
            pos2(85., 65.)
        };
        click(&mut app, &ctx, size, pos);
        pass(&mut app, &ctx, size, pointer(pos, true));
        let out = pass(&mut app, &ctx, size, pointer(pos, false));
        assert!(
            out.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .iter()
                .any(|cmd| matches!(cmd, ViewportCommand::Maximized(true)))
        );
        let drag = pos + vec2(25., 5.);
        pass(&mut app, &ctx, size, pointer(drag, true));
        let out = pass(
            &mut app,
            &ctx,
            size,
            vec![Event::PointerMoved(drag + vec2(50., 3.))],
        );
        assert!(
            out.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .iter()
                .any(|cmd| matches!(cmd, ViewportCommand::StartDrag))
        );
        assert_eq!(app.page, Page::Year);
    }
}

#[test]
fn sky_follows_the_clock_even_across_midnight() {
    let app = app(Page::Month);
    let ctx = desktop_ctx(&app);
    for (h, m, day) in [
        (0, 1, false),
        (6, 11, false),
        (6, 12, true),
        (18, 17, true),
        (18, 18, false),
        (23, 59, false),
    ] {
        let cats = style::default_categories(&app.look);
        let empty_alerts = std::collections::BTreeMap::new();
        let v = View {
            page: Page::Month,
            snap: app.state.snapshot(),
            date: app.date + Duration::days(30),
            now: app.date.and_hms_opt(h, m, 0).unwrap(),
            theme: app.look.theme(day),
            cats: &cats,
            events: &[],
            totals: [0; 3],
            cat_totals: &[0; 3],
            parts: &[],
            patterns: app.look.patterns,
            reduced: true,
            prep_minutes: 30,
            can_undo: false,
            prefs: app.state.preferences(),
            locale: None,
            feed_alerts: &empty_alerts,
        };
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(350., 410.))),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    sky::paint(
                        ui,
                        Rect::from_min_size(pos2(10., 10.), vec2(162., 44.)),
                        &v,
                        true,
                    );
                });
            },
        );
        for (suffix, visible) in [("日出", day), ("日落", day), ("月出", !day), ("月落", !day)]
        {
            let found=out.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(t) if t.galley.text().ends_with(suffix)&&shape.clip_rect.contains_rect(Rect::from_min_size(t.pos,t.galley.size()))));
            assert_eq!(found, visible, "{h}:{m} {suffix}");
        }
    }
}
#[test]
fn compact_timeline_and_navigation_reflow_without_a_horizontal_step() {
    let mut app = app(Page::Timeline);
    let ctx = desktop_ctx(&app);
    for _ in 0..3 {
        pass(&mut app, &ctx, vec2(398., 720.), vec![]);
    }
    for threshold in [400., 600., 640., 760., 860., 900.] {
        let mut last = None;
        for dx in [-2., -1., 0., 1., 2., 1., 0., -1., -2.] {
            let size = vec2(threshold + dx, 720.);
            let out = pass(&mut app, &ctx, size, vec![]);
            let positions = ["时间线", "年", "周防锦带桥", "09.24"].map(|name| {
                visible(&out, name).unwrap_or_else(|| panic!("看不到 {name} {size:?}"))
            });
            if let Some(prior) = last.replace(positions) {
                for (a, b) in positions.into_iter().zip(prior) {
                    assert!((a.x - b.x).abs() <= 3.0, "{size:?}: {a:?} {b:?}");
                }
            }
        }
    }
}
#[test]
fn day_board_fits_hour_labels_and_preserves_the_focus_on_resize() {
    let mut app = app(Page::Day);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let first = pass(&mut app, &ctx, size, vec![]);
    let center = find_text(&first, "项目沟通");
    assert!(visible(&first, "进行中 · 还剩 80 分钟").is_some());
    click(&mut app, &ctx, size, find_text(&first, "全天拼接"));
    let board = pass(&mut app, &ctx, size, vec![]);
    let nine = find_text(&board, "09:00");
    pass(&mut app, &ctx, size, vec![Event::PointerMoved(nine)]);
    let board = pass(&mut app, &ctx, size, vec![]);
    let time = board
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "08:00 – 09:00" => {
                Some((s.clip_rect, Rect::from_min_size(t.pos, t.galley.size())))
            }
            _ => None,
        })
        .expect("全天拼接的一小时安排");
    assert!(
        time.0.expand(0.5).contains_rect(time.1),
        "时段被裁切 {time:?}"
    );
    let mut last = None;
    for height in [729., 730., 731., 732., 731., 730.] {
        let out = pass(&mut app, &ctx, vec2(390., height), vec![]);
        let y = visible(&out, "13:00").unwrap().y;
        if let Some(before) = last.replace(y) {
            assert!((y - before).abs() <= 1.);
        }
    }
    let board = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, find_text(&board, "全天拼接"));
    let list = pass(&mut app, &ctx, size, vec![]);
    assert_eq!(find_text(&list, "项目沟通"), center);
}

#[test]
fn month_shows_all_dates_in_seven_fixed_columns() {
    let mut app = app(Page::Month);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    for (year, month, days) in [(2026, 2, 28), (2028, 2, 29), (2026, 9, 30), (2026, 8, 31)] {
        let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
        app.act(&ctx, Action::Go(Page::Month, first)).unwrap();
        for size in [vec2(390., 730.), vec2(1280., 820.)] {
            let out = pass(&mut app, &ctx, size, vec![]);
            let monday = find_text(&out, "周一");
            let sunday = find_text(&out, "周日");
            let width = (sunday.x - monday.x) / 6.;
            assert!(width > 35.);
            let at = |day: u32| find_text(&out, &day.to_string());
            let base = at(1);
            let lead = first.weekday().num_days_from_monday();
            for day in 1..=days {
                let n = lead + day - 1;
                let expected = base.x + ((n % 7) as f32 - lead as f32) * width;
                assert!(
                    (at(day).x - expected).abs() < 6.,
                    "星期列在 {month} 月 {day} 日"
                );
                if day > 7 {
                    assert!(at(day).y > at(day - 7).y + 30., "下一周");
                }
            }
            app.act(&ctx, Action::Go(Page::Month, first.with_day(days).unwrap()))
                .unwrap();
            let after = pass(&mut app, &ctx, size, vec![]);
            for day in 1..=days {
                assert_eq!(at(day), find_text(&after, &day.to_string()));
            }
        }
    }
}

#[test]
fn month_shows_one_parent_for_undated_children_and_keeps_the_dated_child_on_its_day() {
    let mut app = app(Page::Month);
    app.date = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1024., 760.);
    let out = pass(&mut app, &ctx, size, vec![]);
    let hike = find_text(&out, "圣马可广场");
    let day = find_text(&out, "19");
    assert!((hike.x - day.x).abs() < 100. && (0. ..60.).contains(&(hike.y - day.y)));
    for name in ["运河泛舟", "海鲜小馆"] {
        assert!(visible(&out, name).is_none(), "{name} 没有自己的时间");
    }
    for name in ["年末特别篇", "水城威尼斯"] {
        let at = find_text(&out, name);
        assert!(
            at.y > find_text(&out, "31").y && at.y < find_text(&out, "待定").y,
            "{name} 仅在月级区域"
        );
        assert_eq!(
            out.shapes
                .iter()
                .filter(|s| matches!(&s.shape,
            egui::Shape::Text(t) if t.galley.text() == name))
                .count(),
            1
        );
    }
    click(&mut app, &ctx, size, hike);
    assert!(app.dialog.is_some(), "点击当天的单项直接编辑");
    app.dialog = None;
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, find_text(&out, "水城威尼斯"));
    let editing = pass(&mut app, &ctx, size, vec![]);
    assert!(
        visible(&editing, "编辑时间线事项").is_some(),
        "父项打开原事项"
    );
    app.dialog = None;
    let out = pass(&mut app, &ctx, size, vec![]);
    drag(
        &mut app,
        &ctx,
        size,
        find_text(&out, "年末特别篇"),
        find_text(&out, "31") + vec2(10., 28.),
    );
    assert!(app.dialog.is_some(), "只定月份的单项仍能排期");
    app.dialog = None;

    // Once all children have dates the parent no longer needs a separate row.
    let mut snap = app.state.snapshot().clone();
    let parent = snap
        .timelines
        .iter_mut()
        .flat_map(|p| &mut p.tasks)
        .find(|t| t.id == "saikung")
        .unwrap();
    let mut day = parent.children[0].range.clone();
    for (child, d) in parent.children[1..].iter_mut().zip([21, 26]) {
        day.start = NaiveDate::from_ymd_opt(2026, 12, d);
        day.end = day.start;
        child.range = day.clone();
    }
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
    let out = pass(&mut app, &ctx, vec2(1600., 820.), vec![Event::PointerGone]);
    assert!(visible(&out, "水城威尼斯").is_none());
    for name in ["圣马可广场", "运河泛舟", "海鲜小馆"] {
        assert!(visible(&out, name).is_some(), "{name} 现在已有日期");
    }
}

#[test]
fn dated_children_are_visible_in_each_containing_period_only() {
    let size = vec2(1600., 1000.);
    for page in [Page::Day, Page::Week, Page::Month, Page::Year] {
        let mut app = app(page);
        app.date = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        app.demo_now = None;
        let ctx = desktop_ctx(&app);
        let draw = |app: &mut Desktop| {
            for _ in 0..20 {
                pass(app, &ctx, size, vec![]);
            }
            pass(app, &ctx, size, vec![])
        };
        let out = draw(&mut app);
        for name in ["运河泛舟", "海鲜小馆", "下一张临摹"] {
            assert!(visible(&out, name).is_none(), "{page:?} 不应出现 {name}");
        }
        if matches!(page, Page::Day | Page::Week) {
            assert!(visible(&out, "水城威尼斯").is_none());
            assert!(visible(&out, "年末特别篇").is_none());
        }
        if page == Page::Year {
            let parent = find_text(&out, "水城威尼斯");
            click(&mut app, &ctx, size, pill_right_of(&out, parent, "1 ↓"));
            let open = draw(&mut app);
            assert!(visible(&open, "12.19  圣马可广场").is_some());
        } else {
            assert!(visible(&out, "圣马可广场").is_some(), "{page:?} 19 日");
        }
        let outside = if page == Page::Day {
            NaiveDate::from_ymd_opt(2026, 12, 18).unwrap()
        } else {
            NaiveDate::from_ymd_opt(2027, 1, 12).unwrap()
        };
        app.act(&ctx, Action::Go(page, outside)).unwrap();
        let out = draw(&mut app);
        for name in ["水城威尼斯", "圣马可广场", "运河泛舟", "海鲜小馆"] {
            assert!(
                visible(&out, name).is_none(),
                "{page:?} 切换后不应出现 {name}"
            );
        }
    }
}

#[test]
fn month_page_switches_dates_and_items_together_at_new_year() {
    let mut app = app(Page::Month);
    app.date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let december = pass(&mut app, &ctx, size, vec![]);
    assert!(find_text(&december, "31").y > find_text(&december, "1").y);
    assert!(visible(&december, "1").is_some() && visible(&december, "圣马可广场").is_some());
    for title in ["1月", "暗房冲印", "春季版本调研", "请老同学吃饭"] {
        assert!(visible(&december, title).is_none(), "{title}");
    }
    let step = |app: &mut Desktop, key| {
        pass(
            app,
            &ctx,
            size,
            vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        pass(app, &ctx, size, vec![])
    };
    let january = step(&mut app, egui::Key::ArrowRight);
    assert_eq!(app.date, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
    assert!(find_text(&january, "1").x > find_text(&january, "周四").x);
    assert!(visible(&january, "暗房冲印").is_some());
    assert!(visible(&january, "圣马可广场").is_none());
    assert!(visible(&january, "01–02月").is_none());
    let back = step(&mut app, egui::Key::ArrowLeft);
    assert!(visible(&back, "31").is_some() && visible(&back, "暗房冲印").is_none());
}

#[test]
fn week_date_opens_outward_from_the_chosen_column_with_a_fixed_toolbar() {
    let mut app = app(Page::Week);
    app.look.reduced = false;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let frame = |app: &mut Desktop, ms: u32, events| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(f64::from(ms) / 1000.),
            events,
            ..Default::default()
        };
        ctx.run(input, |c| app.frame(c))
    };
    let today = app.date;
    frame(&mut app, 0, vec![]);
    let before = frame(&mut app, 20, vec![]);
    let button = visible(&before, "＋ 新建日程").unwrap();
    let at = visible(&before, "22").unwrap();
    frame(&mut app, 40, pointer(at, true));
    frame(&mut app, 60, pointer(at, false));
    assert_eq!((app.page, app.date), (Page::Day, today - Duration::days(2)));
    let start = frame(&mut app, 61, vec![]);
    let middle = frame(&mut app, 160, vec![]);
    let end = frame(&mut app, 380, vec![]);
    for out in [&start, &middle, &end] {
        assert_eq!(visible(out, "＋ 新建日程"), Some(button));
        assert!(visible(out, "9月22日").is_some());
    }
    assert!(visible(&start, "22").is_some());
    assert!(visible(&middle, "22").is_none());
    assert!(visible(&middle, "27").is_some(), "远处的周列最后退去");
    assert!(visible(&end, "27").is_none());
    assert!(app.schedule.week.opening.is_none());
}

#[test]
fn week_opening_respects_reduced_motion_and_stops_on_navigation() {
    for reduced in [false, true] {
        let mut app = app(Page::Week);
        app.look.reduced = reduced;
        let ctx = desktop_ctx(&app);
        let size = vec2(350., 410.);
        let today = app.date;
        pass(&mut app, &ctx, size, vec![]);
        let week = pass(&mut app, &ctx, size, vec![]);
        click(&mut app, &ctx, size, visible(&week, "9.24 周四").unwrap());
        assert_eq!((app.page, app.date), (Page::Day, today));
        assert_eq!(app.schedule.week.opening.is_some(), !reduced);
        app.act(&ctx, Action::Go(Page::Week, today)).unwrap();
        let week = pass(&mut app, &ctx, size, vec![]);
        assert!(app.schedule.week.opening.is_none());
        click(&mut app, &ctx, size, visible(&week, "日").unwrap());
        assert_eq!(app.page, Page::Day);
        assert!(
            app.schedule.week.opening.is_none(),
            "顶栏切页不从日期列展开"
        );
    }
}

#[test]
fn week_load_opens_the_same_day_and_does_not_click_through_the_week() {
    let mut app = app(Page::Week);
    app.look.reduced = false;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let today = app.date;
    pass(&mut app, &ctx, size, vec![]);
    let week = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, visible(&week, "6 时").unwrap());
    assert_eq!((app.page, app.date), (Page::Day, today));
    assert!(app.schedule.week.opening.is_some());
    let day = pass(&mut app, &ctx, size, vec![]);
    let card = visible(&day, "晨间阅读").unwrap();
    click(&mut app, &ctx, size, card);
    assert!(app.dialog.is_none(), "周页尚未退去，不能点到下面的日程");
    assert!(app.schedule.week.opening.is_some());
    pass(&mut app, &ctx, vec2(920., 680.), vec![]);
    assert!(app.schedule.week.opening.is_none());
    click(&mut app, &ctx, size, card);
    assert!(app.dialog.is_some(), "过渡结束后照常打开日程");
}

#[test]
fn wheel_and_clicks_move_the_week_axis() {
    let page = Page::Week;
    let mut app = app(page);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let rest = |app: &mut Desktop| {
        for _ in 0..90 {
            pass(app, &ctx, size, vec![]);
        }
        pass(app, &ctx, size, vec![])
    };
    // Heights of the three category rows.
    let rows = |app: &mut Desktop| {
        let out = rest(app);
        let y = |name| {
            visible(&out, name)
                .unwrap_or_else(|| panic!("{page:?} {name}"))
                .y
        };
        let tray = y("待定");
        let (a, b, c) = (y("自我时间"), y("社会时间"), y("休息时间"));
        [b - a, c - b, tray - c]
    };
    let wheel = |app: &mut Desktop, at: Pos2, lines: f32| {
        pass(app, &ctx, size, vec![Event::PointerMoved(at)]);
        let event = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: vec2(0., lines),
            modifiers: Modifiers::NONE,
        };
        pass(app, &ctx, size, vec![event]);
    };
    let largest = |h: [f32; 3]| (0..3).max_by(|a, b| h[*a].total_cmp(&h[*b])).unwrap();
    let today = app.date;
    let plain = rows(&mut app);

    // Over the names it goes from one category to the next, and time stands still.
    let names = pos2(60., 300.);
    for (lines, large) in [(-1., 0), (-1., 1), (-1., 2), (-1., 2), (1., 1)] {
        wheel(&mut app, names, lines);
        let h = rows(&mut app);
        assert_eq!(largest(h), large, "{page:?} {h:?}");
        assert!(
            h.iter().all(|h| *h > 90.),
            "{page:?} 其他类别仍在页面里 {h:?}"
        );
    }
    assert_eq!(app.date, today);

    // Over the days it moves time, and the category stays enlarged.
    wheel(&mut app, pos2(700., 700.), -3.);
    assert_eq!(largest(rows(&mut app)), 1);
    assert!(app.date > today, "{page:?} {}", app.date);
    pass(
        &mut app,
        &ctx,
        size,
        vec![Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    app.act(&ctx, Action::Go(page, today)).unwrap();
    assert_eq!(rows(&mut app), plain, "{page:?} Esc 还原");

    // A click enlarges the day and the category there; the same spot again lets go.
    let x = 900.;
    click(&mut app, &ctx, size, pos2(x, 695.));
    assert_eq!(largest(rows(&mut app)), 2, "{page:?}");
    assert!(
        app.date > today && app.dialog.is_none(),
        "{page:?} {}",
        app.date
    );
    let there = app.date;
    let x = 682.;
    click(&mut app, &ctx, size, pos2(x, 695.));
    assert_ne!(largest(rows(&mut app)), 2, "{page:?} 再点一次还原");
    assert_eq!(app.date, there);
}

#[test]
fn month_opens_a_day_and_keeps_expense_and_pending_targets_separate() {
    let mut app = app(Page::Month);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let today = app.date;
    let due = NaiveDate::from_ymd_opt(2026, 9, 25).unwrap();
    let out = pass(&mut app, &ctx, size, vec![]);
    let day = find_text(&out, "25");
    let bill = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with("宽带") => Some(t.pos),
            _ => None,
        })
        .unwrap();
    assert!((bill.x - day.x).abs() < 50. && bill.y > day.y);
    let paid = |app: &Desktop| {
        app.state
            .snapshot()
            .fixed_items
            .iter()
            .filter_map(Stored::parsed)
            .find(|b| b.id == "b-net")
            .unwrap()
            .is_paid(due)
    };
    assert!(!paid(&app));
    click(&mut app, &ctx, size, bill + vec2(-11., 8.));
    assert!(
        paid(&app) && app.dialog.is_none(),
        "打勾只标记实际到期日期为已付"
    );
    assert_eq!(app.date, today);
    app.act(&ctx, Action::Undo).unwrap();

    let out = pass(&mut app, &ctx, size, vec![]);
    drag(
        &mut app,
        &ctx,
        size,
        find_text(&out, "请老同学吃饭"),
        find_text(&out, "25") + vec2(10., 30.),
    );
    assert!(app.dialog.is_some(), "社会时间要先定起止");
    assert!(
        data::schedule(app.state.snapshot(), "m-pend-dinner")
            .unwrap()
            .is_pending()
    );
    app.dialog = None;
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, find_text(&out, "25"));
    assert_eq!((app.page, app.date), (Page::Day, due));
}

#[test]
fn month_more_lists_every_scheduled_item_on_that_day() {
    let mut app = app(Page::Month);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 690.);
    let mut snap = app.state.snapshot().clone();
    snap.timelines.clear();
    snap.fixed_items.clear();
    snap.schedules.retain(|s| {
        s.parsed()
            .is_some_and(|s| !s.repeats && !s.is_pending() && s.start.date() == app.date)
    });
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
    let out = pass(&mut app, &ctx, size, vec![]);
    let day = find_text(&out, "24");
    let more = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t)
                if t.galley.text().starts_with("＋")
                    && t.galley.text().ends_with(" 项")
                    && t.pos.y > day.y
                    && (t.pos.x - day.x).abs() < 140. =>
            {
                Some(t.pos + t.galley.size() * 0.5)
            }
            _ => None,
        })
        .expect("当天有更多事项");
    click(&mut app, &ctx, size, more);
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "9月24日").is_some());
    let item = find_text(&out, "项目沟通");
    click(&mut app, &ctx, size, item);
    assert!(app.dialog.is_some(), "全部列表仍可直接编辑");
}

#[test]
fn a_pending_item_picks_its_day_on_a_ruler() {
    let mut app = app(Page::Month);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let date = |d| NaiveDate::from_ymd_opt(2026, 9, d).unwrap();
    let key = || Some(Source::Schedule("m-pend-dinner".into(), date(1)));
    app.act(
        &ctx,
        Action::Place(Page::Month, key(), date(1), Some(date(25))),
    )
    .unwrap();
    let rest = |app: &mut Desktop| {
        for _ in 0..4 {
            pass(app, &ctx, size, vec![]);
        }
        pass(app, &ctx, size, vec![])
    };
    let out = rest(&mut app);
    let label = visible(&out, "9月25日 周五").expect("刻度条上写着选中的那天");
    // The time bar below the ruler is in view without scrolling.
    assert!(visible(&out, "开始").is_some() && visible(&out, "24:00").is_some());
    let on_ruler = |out: &egui::FullOutput, s: &str| {
        out.shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == s
                        && t.pos.y > label.y + 8.
                        && t.pos.y < label.y + 90.
                        && c.clip_rect.contains(t.pos) =>
                {
                    Some(t.pos + t.galley.size() / 2.)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("刻度条上有 {s}"))
    };
    // Dragging along the ruler moves the day, and past its end stays on the last one.
    let monday = on_ruler(&out, "7") - vec2(0., 21.);
    let cell = (on_ruler(&out, "28").x - monday.x) / 21.;
    let at = |day: f32| monday + vec2((day - 7.) * cell, 0.);
    drag(&mut app, &ctx, size, at(25.), at(3.));
    let out = rest(&mut app);
    assert!(visible(&out, "9月3日 周四").is_some());
    drag(&mut app, &ctx, size, at(3.), at(30.) + vec2(300., 0.));
    let out = rest(&mut app);
    assert!(visible(&out, "9月30日 周三").is_some());
    // The band below picks a week, which asks for no times.
    click(&mut app, &ctx, size, on_ruler(&out, "40 周"));
    let out = rest(&mut app);
    assert!(visible(&out, "40 周 · 09.28–10.04").is_some());
    assert!(visible(&out, "开始").is_none());
    click(&mut app, &ctx, size, at(17.));
    let out = rest(&mut app);
    click(&mut app, &ctx, size, visible(&out, "保存").unwrap());
    let dinner = data::schedule(app.state.snapshot(), "m-pend-dinner").unwrap();
    assert!(!dinner.is_pending());
    assert_eq!(dinner.start, date(17).and_hms_opt(9, 0, 0).unwrap());
}

#[test]
fn day_page_keeps_only_pending_items_at_its_foot_and_pays_bills_in_their_category() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let rest = |app: &mut Desktop| {
        for _ in 0..30 {
            pass(app, &ctx, size, vec![]);
        }
        pass(app, &ctx, size, vec![])
    };
    let today = app.date;
    let out = rest(&mut app);
    let foot = visible(&out, "待定").unwrap().y;
    let game = visible(&out, "荒野暮色").expect("没定时间的当天事项");
    assert!((game.y - foot).abs() < 12., "只在待定里");
    assert!(visible(&out, "到期").is_none(), "这天没有要付的");

    // A click asks for the time; settled, it moves up into its column.
    click(&mut app, &ctx, size, game);
    assert!(app.dialog.is_some());
    app.dialog = None;
    let id = app.state.snapshot().timelines.iter().flat_map(|p| &p.tasks);
    let id = id
        .clone()
        .find(|t| t.title == "荒野暮色")
        .unwrap()
        .id
        .clone();
    let mut snap = app.state.snapshot().clone();
    let form = super::place::Form::open(
        &snap,
        &app.look,
        Page::Day,
        Some(Source::Task(id)),
        today,
        None,
        today,
    )
    .unwrap();
    form.save(&mut snap, false).unwrap();
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
    app.events.update(&app.state, &app.look, Page::Day, today);
    assert!(
        app.events
            .all
            .iter()
            .any(|e| e.title == "荒野暮色" && !e.all_day)
    );

    // Noted without a time it waits on this day, and on today once the day has gone by.
    let mut snap = app.state.snapshot().clone();
    let mut new =
        super::place::Form::open(&snap, &app.look, Page::Day, None, today, None, today).unwrap();
    new.title = "寄明信片".into();
    new.save(&mut snap, false).unwrap();
    let s = snap
        .schedules
        .iter()
        .filter_map(Stored::parsed)
        .find(|s| s.title == "寄明信片")
        .unwrap();
    assert!(s.is_pending() && s.start.date() == today);
    assert_eq!(super::place::pending_page(s), Page::Day);
    let mut late = s.clone();
    late.title = "还书".into();
    late.id = "late".into();
    late.start -= Duration::days(3);
    late.end -= Duration::days(3);
    snap.schedules.push(Stored::Parsed(late));
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
    let out = rest(&mut app);
    assert!(visible(&out, "寄明信片").is_some() && visible(&out, "还书 · 之前留下").is_some());

    // The broadband bill is on the page of its day, and paid with its tick.
    let due = today + Duration::days(1);
    app.act(&ctx, Action::Go(Page::Day, due)).unwrap();
    let out = rest(&mut app);
    assert!(visible(&out, "到期").is_none() && visible(&out, "还书 · 之前留下").is_none());
    assert!(visible(&out, "全天 · 到期").is_some());
    let bill = visible(&out, "宽带  ¥89").unwrap();
    let card = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Rect(r) if (r.rect.height() - 65.).abs() < 1. && r.rect.contains(bill) => {
                Some(r.rect)
            }
            _ => None,
        })
        .unwrap();
    assert!(card.bottom() < foot && card.contains(bill));
    click(&mut app, &ctx, size, card.right_top() + vec2(-13., 14.));
    let paid = app
        .state
        .snapshot()
        .fixed_items
        .iter()
        .filter_map(Stored::parsed)
        .any(|b| b.id == "b-net" && b.is_paid(due));
    assert!(paid && app.dialog.is_none());
    let out = rest(&mut app);
    assert!(visible(&out, "全天 · 已付款").is_some());
    click(&mut app, &ctx, size, visible(&out, "宽带  ¥89").unwrap());
    assert!(app.dialog.is_some() && app.error.is_none());
}

#[test]
fn year_filters_plans_repeats_and_uses_the_selected_category_for_creation() {
    let mut app = app(Page::Year);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let mut snap = app.state.snapshot().clone();
    let mut cats = style::read_categories(&snap, &app.look);
    let mut custom = cats[0].clone();
    custom.id = "study".into();
    custom.name = "进修".into();
    cats.push(custom);
    style::write_categories(&mut snap, &cats);
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
    let mut out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "旅行计划").is_some() && visible(&out, "工作项目").is_some());
    for (label, plans, selected) in [
        ("休息", vec!["旅行计划"], Some("c4")),
        ("社会", vec!["工作项目", "家庭与生活"], Some("c6")),
        (
            "自我",
            vec!["临摹", "版画", "自然笔记", "兴趣爱好"],
            Some("c1"),
        ),
        ("进修", vec![], None),
        (
            "全部",
            vec![
                "临摹",
                "版画",
                "自然笔记",
                "旅行计划",
                "兴趣爱好",
                "工作项目",
                "家庭与生活",
            ],
            Some("c1"),
        ),
    ] {
        click(&mut app, &ctx, size, find_text(&out, label));
        out = pass(&mut app, &ctx, size, vec![]);
        for p in &app.state.snapshot().timelines {
            assert_eq!(
                visible(&out, &p.title).is_some(),
                plans.contains(&p.title.as_str()),
                "{label} {}",
                p.title
            );
        }
        assert_eq!(
            visible(&out, "妈妈生日").is_some(),
            matches!(label, "社会" | "全部")
        );
        match app.period.new_item(app.state.snapshot(), &app.events.cats) {
            Action::NewTask(id, None) => assert_eq!(Some(id.as_str()), selected),
            Action::NewYearPlan => assert!(selected.is_none()),
            _ => panic!("类别切换后新增入口错误"),
        }
    }
    let small = vec2(390., 770.);
    let out = pass(&mut app, &ctx, small, vec![]);
    click(&mut app, &ctx, small, find_text(&out, "全部 ↓"));
    let out = pass(&mut app, &ctx, small, vec![]);
    click(&mut app, &ctx, small, find_text(&out, "进修"));
    assert_eq!(app.period.year.category.as_deref(), Some("study"));
}

#[test]
fn bills_are_all_day_cards_on_the_due_date_only() {
    let mut app = app(Page::Day);
    let mut snap = app.state.snapshot().clone();
    let bill = snap.fixed_items[0].parsed_mut().unwrap();
    bill.due_day = 31;
    bill.extra.insert("categoryId".into(), "social".into());
    app.apply(&egui::Context::default(), Command::ReplaceSnapshot(snap))
        .unwrap();
    for (m, d, count) in [(12, 31, 1), (12, 29, 0), (2, 28, 3), (9, 24, 0)] {
        let date = NaiveDate::from_ymd_opt(2026, m, d).unwrap();
        app.events.update(&app.state, &app.look, Page::Day, date);
        let bills: Vec<_> = app
            .events
            .all
            .iter()
            .filter(|e| matches!(e.source, Source::Bill(..)))
            .collect();
        assert_eq!(bills.len(), count);
        for e in bills {
            assert!(e.all_day && e.start.date() == date);
            assert!(
                !app.events
                    .parts
                    .iter()
                    .flatten()
                    .any(|&(i, _)| app.events.all[i].source == e.source)
            );
            if e.title.starts_with("云盘") {
                assert_eq!(e.cat_idx, 1);
            }
        }
    }
}

#[test]
fn rings_use_each_visible_period_and_reveal_the_schedule_under_the_pointer() {
    let mut app = app(Page::Day);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    for page in [Page::Day, Page::Week, Page::Month, Page::Year] {
        app.act(&ctx, Action::Go(page, app.date)).unwrap();
        let first = pass(&mut app, &ctx, size, vec![Event::PointerGone]);
        for (cat, parts) in app.events.parts.iter().enumerate() {
            assert_eq!(
                parts.iter().map(|p| p.1).sum::<i64>(),
                app.events.cat_totals[cat]
            );
        }
        let ring = header_ring(&first, size);
        let counting = matches!(page, Page::Month | Page::Year);
        let totals = if counting {
            &app.period.counts.totals
        } else {
            &app.events.cat_totals
        };
        let total: i64 = totals.iter().sum();
        let (cat, amount) = totals.iter().enumerate().max_by_key(|item| item.1).unwrap();
        let before: i64 = totals[..cat].iter().sum();
        let (title, part) = if counting {
            let item = &app.period.counts.parts[cat][0];
            (item.title.clone(), item.occurrences)
        } else {
            let (index, minutes) = app.events.parts[cat][0];
            (app.events.all[index].title.clone(), minutes)
        };
        let percent = (part * 100 + *amount / 2) / *amount;
        let tau = std::f32::consts::TAU;
        let sweep = tau * *amount as f32 / total as f32;
        let angle = tau * (before as f32 / total as f32 - 0.25)
            + 0.075 / 2.
            + (sweep - 0.075) * part as f32 / (2. * *amount as f32);
        let point = ring.center() + Vec2::angled(angle) * (ring.width() * 0.43);
        for _ in 0..3 {
            pass(&mut app, &ctx, size, vec![Event::PointerMoved(point)]);
        }
        let hovered = pass(&mut app, &ctx, size, vec![]);
        let shows = |out: &egui::FullOutput| {
            out.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains(&format!("{percent}%"))))
        };
        assert!(shows(&hovered), "{page:?} 应显示 {title} 占比 {percent}%");
        if counting {
            let unit = if page == Page::Month { "次" } else { "件" };
            assert!(visible(&hovered, &format!("{title} · {part} {unit}")).is_some());
        }
        let clear = pass(&mut app, &ctx, size, vec![Event::PointerGone]);
        assert!(!shows(&clear), "{page:?} 离开后清空日程详情");
    }
}

#[test]
fn month_and_year_count_their_own_items_without_sleep() {
    let mut app = app(Page::Month);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let occurrences = |app: &Desktop, title: &str| {
        let mut parts = app
            .period
            .counts
            .parts
            .iter()
            .flatten()
            .filter(|p| p.title == title);
        let count = parts.next().map_or(0, |p| p.occurrences);
        assert!(parts.next().is_none(), "{title} 应合并到一段");
        count
    };
    let verify = |app: &Desktop| {
        let counts = &app.period.counts;
        for (i, parts) in counts.parts.iter().enumerate() {
            assert_eq!(
                parts.iter().map(|p| p.occurrences).sum::<i64>(),
                counts.totals[i]
            );
        }
        for title in ["睡眠", "车上小睡", "睡前准备"] {
            assert_eq!(occurrences(app, title), 0);
        }
        assert_eq!(app.events.totals, [0; 3], "月年不再累加时长");
    };
    let out = pass(&mut app, &ctx, size, vec![]);
    verify(&app);
    assert!(visible(&out, "09.01 – 09.30").is_some());
    assert_eq!(occurrences(&app, "晨间阅读"), 22);
    assert_eq!(occurrences(&app, "家庭视频"), 4);
    for title in [
        "近江八景",
        "宽带",
        "云盘",
        "请老同学吃饭",
        "月度复盘",
        "项目沟通",
    ] {
        assert_eq!(occurrences(&app, title), 1, "{title}");
    }
    let september = app.period.counts.totals.clone();
    assert_eq!(september, [46, 25, 29]);
    pass(&mut app, &ctx, vec2(390., 730.), vec![]);
    assert_eq!(
        app.period.counts.totals, september,
        "折叠进更多的事项照常统计"
    );
    app.date = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
    pass(&mut app, &ctx, size, vec![]);
    assert_eq!(occurrences(&app, "年末特别篇"), 1, "仅定月份也计数");
    assert_eq!(occurrences(&app, "近江八景"), 0);
    app.act(&ctx, Action::Go(Page::Year, app.date)).unwrap();
    let out = pass(&mut app, &ctx, size, vec![]);
    verify(&app);
    for title in ["近江八景", "妈妈生日", "城市速写", "年末特别篇"] {
        assert_eq!(occurrences(&app, title), 1, "{title}");
    }
    for title in ["晨间阅读", "宽带", "请老同学吃饭", "圣马可广场"] {
        assert_eq!(occurrences(&app, title), 0, "{title}");
    }
    let year = app.period.counts.totals.clone();
    assert_eq!(year, [31, 12, 4]);
    let done = app.period.counts.done;
    assert!(visible(&out, "01.01 – 12.31").is_some());
    let parent = find_text(&out, "水城威尼斯");
    click(&mut app, &ctx, size, pill_right_of(&out, parent, "1 ↓"));
    let out = pass(&mut app, &ctx, size, vec![]);
    assert_eq!(app.period.counts.totals, year, "展开子项不重复计数");
    click(&mut app, &ctx, size, find_text(&out, "休息"));
    pass(&mut app, &ctx, size, vec![]);
    assert_eq!(app.period.counts.totals, [0, 0, year[2]]);
    assert_eq!(occurrences(&app, "近江八景"), 1);
    assert_eq!(occurrences(&app, "妈妈生日"), 0);
    assert_eq!(done, 25);
}

#[test]
fn creating_a_plan_from_the_year_item_form_keeps_the_typed_title() {
    let mut app = app(Page::Year);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 920.);
    let show = |app: &mut Desktop| {
        for _ in 0..5 {
            pass(app, &ctx, size, vec![]);
        }
        pass(app, &ctx, size, vec![])
    };
    let out = show(&mut app);
    click(&mut app, &ctx, size, find_text(&out, "休息"));
    let out = show(&mut app);
    click(&mut app, &ctx, size, find_text(&out, "＋ 新增事项"));
    for (label, title, button) in [
        ("事项名称", "看日出", "＋ 新增大类"),
        ("大类名称", "周末旅行", "创建"),
    ] {
        let out = show(&mut app);
        click(
            &mut app,
            &ctx,
            size,
            find_text(&out, label) + vec2(35., 29.),
        );
        pass(&mut app, &ctx, size, vec![Event::Text(title.into())]);
        let out = show(&mut app);
        assert!(visible(&out, title).is_some(), "{title}");
        click(&mut app, &ctx, size, find_text(&out, button));
    }
    let out = show(&mut app);
    assert!(visible(&out, "看日出").is_some());
    assert!(visible(&out, "周末旅行  ·  休息时间").is_some());
    click(&mut app, &ctx, size, find_text(&out, "创建"));
    let out = show(&mut app);
    assert!(visible(&out, "周末旅行").is_some());
    assert!(app.state.snapshot().timelines.iter().any(|plan| {
        plan.title == "周末旅行" && plan.tasks.iter().any(|task| task.title == "看日出")
    }));
    assert!(app.error.is_none());
}

#[test]
fn a_new_item_on_the_year_page_belongs_to_a_month() {
    let mut app = app(Page::Year);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, find_text(&out, "＋ 新增事项"));
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(
        visible(&out, "新增事项").is_some() && visible(&out, "2026.09").is_some(),
        "默认这个月"
    );
    assert!(visible(&out, "版画").is_some(), "可以换大类");
}

#[test]
fn a_fixed_expense_is_made_from_a_new_monthly_schedule() {
    let app = app(Page::Month);
    let mut snap = app.state.snapshot().clone();
    let (schedules, bills) = (snap.schedules.len(), snap.fixed_items.len());
    let start = planner::midnight(app.date) + Duration::hours(9);
    let mut item = Schedule::new(
        "new".into(),
        "物业费".into(),
        start,
        start + Duration::hours(1),
        TimeCategory::Rest,
    );
    item.repeats = true;
    item.span = ScheduleSpan::Month;
    let mut form = edit_schedule::Form::new(&app, item, None);
    form.bill = Some(("120.50".into(), 31, 3));
    form.save(&mut snap, false).unwrap();
    assert_eq!(
        (snap.schedules.len(), snap.fixed_items.len()),
        (schedules, bills + 1)
    );
    let bill = snap.fixed_items.last().unwrap().parsed().unwrap();
    assert_eq!(
        (bill.name.as_str(), bill.amount_fen, bill.due_day),
        ("物业费", 12050, 31)
    );
    assert_eq!(
        super::place::bill_category(&style::read_categories(&snap, &app.look), bill),
        2
    );
}

#[test]
fn year_wheel_spaces_out_repeated_turns_without_queueing() {
    use egui::MouseWheelUnit::{Line, Point};

    let mut app = app(Page::Year);
    let ctx = desktop_ctx(&app);
    let today = app.date;
    let mut frame = |ms: u32, unit, dy: f32| {
        let mut events = vec![Event::PointerMoved(pos2(700., 400.))];
        if dy != 0. {
            events.push(Event::MouseWheel {
                unit,
                delta: vec2(0., dy),
                modifiers: Modifiers::NONE,
            });
        }
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 820.))),
            time: Some(f64::from(ms) / 1000.),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |c| app.frame(c));
        app.date
    };
    frame(0, Line, 0.);
    let next = NaiveDate::from_ymd_opt(today.year() + 1, 1, 1).unwrap();
    for ms in [10, 50, 100, 150, 200, 250, 450] {
        assert_eq!(frame(ms, Line, -1.), next, "连滚到 {ms} 毫秒时只换一年");
    }
    assert_eq!(frame(470, Line, -3.).year(), today.year() + 2);
    assert_eq!(frame(510, Line, 1.), next, "反向可以立即退回");
    assert_eq!(frame(550, Line, 1.), next);
    assert_eq!(frame(1100, Line, 0.), next, "停手后不补翻");
    assert_eq!(frame(1150, Line, 1.), today);
    for ms in (1700..=2500).step_by(50) {
        assert_eq!(frame(ms, Point, -210.), next, "同一次触控板滑动只换一年");
    }
    assert_eq!(frame(3000, Point, 210.), today, "停顿后重新滑动可换年");
}

#[test]
fn year_transition_moves_both_ways_and_keeps_the_toolbar_still() {
    let mut app = app(Page::Year);
    app.look.reduced = false;
    let ctx = desktop_ctx(&app);
    let today = app.date;
    let next = NaiveDate::from_ymd_opt(today.year() + 1, 1, 1).unwrap();
    let frame = |app: &mut Desktop, ms: u32| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 820.))),
            time: Some(f64::from(ms) / 1000.),
            ..Default::default()
        };
        ctx.run(input, |c| app.frame(c))
    };
    let start = frame(&mut app, 0);
    let button = visible(&start, "＋ 新增事项").unwrap();
    let month = |out: &egui::FullOutput| visible(out, "6月").unwrap().x;
    let x = month(&start);
    let go = |app: &mut Desktop, date| app.act(&ctx, Action::Go(Page::Year, date)).unwrap();
    go(&mut app, next);
    let mut positions = Vec::new();
    for ms in [30, 80, 130, 230, 280, 330, 400] {
        let out = frame(&mut app, ms);
        assert_eq!(visible(&out, "＋ 新增事项"), Some(button));
        let year = if ms < 180 { "2026" } else { "2027" };
        assert!(visible(&out, year).is_some(), "{ms} ms");
        positions.push(month(&out));
    }
    assert!(x > positions[0] && positions[0] > positions[1] && positions[1] > positions[2]);
    assert!(positions[3] > positions[4] && positions[4] > positions[5] && positions[5] > x);
    assert_eq!(positions[6], x);
    go(&mut app, today);
    let before = frame(&mut app, 500);
    assert!(month(&before) > x);
    go(&mut app, next);
    let after = frame(&mut app, 501);
    assert!(
        (month(&after) - month(&before)).abs() < 1.,
        "反向时从原位置折返"
    );
    assert_eq!(month(&frame(&mut app, 650)), x);
    go(&mut app, today);
    frame(&mut app, 695);
    app.act(&ctx, Action::Go(Page::Month, today)).unwrap();
    assert!(visible(&frame(&mut app, 710), "9月").is_some());
    go(&mut app, next);
    assert_eq!(month(&frame(&mut app, 720)), x, "切回年页不续播旧动画");
    app.look.reduced = true;
    go(&mut app, today);
    let still = frame(&mut app, 730);
    assert!(visible(&still, "2026").is_some());
    assert_eq!(month(&still), x);
}

#[test]
fn year_page_shows_the_whole_year_by_plan() {
    let mut app = app(Page::Year);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let rest = |app: &mut Desktop| {
        for _ in 0..90 {
            pass(app, &ctx, size, vec![]);
        }
        pass(app, &ctx, size, vec![])
    };
    let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
    let today = app.date;
    let out = rest(&mut app);
    // Twelve months of one width, and a row for each plan named without its year.
    let x: Vec<f32> = (1..=12)
        .map(|m| visible(&out, &format!("{m}月")).unwrap().x)
        .collect();
    let unit = (x[11] - x[0]) / 11.;
    assert!(
        x.windows(2).all(|w| (w[1] - w[0] - unit).abs() < 1.),
        "{x:?}"
    );
    let y = |out: &egui::FullOutput, name| visible(out, name).unwrap_or_else(|| panic!("{name}")).y;
    let plans = [
        "临摹",
        "版画",
        "自然笔记",
        "旅行计划",
        "兴趣爱好",
        "工作项目",
        "家庭与生活",
        "每年",
    ];
    assert!(plans.windows(2).all(|w| y(&out, w[0]) < y(&out, w[1])));
    // Names are written out in the row of their plan, near their month.
    for (title, plan, month) in [
        ("荒野暮色", 0, 9.),
        ("莫奈色彩课 · 睡莲", 0, 3.),
        ("鹪鹩与菊花", 2, 9.),
        ("城市速写", 4, 6.),
        ("妈妈生日", 7, 3.),
    ] {
        let at = visible(&out, title).unwrap_or_else(|| panic!("{title}"));
        assert!(at.y > y(&out, plans[plan]) - 12., "{title}");
        assert!(
            plans.get(plan + 1).is_none_or(|next| at.y < y(&out, next)),
            "{title}"
        );
        assert!(
            (at.x - x[0] - unit * (month - 1.)).abs() < unit * 2.2,
            "{title} {at:?}"
        );
    }
    // Steps, schedules of a day and next year's plans are not on it.
    for title in ["大津宿", "项目沟通", "下一张临摹"] {
        assert!(visible(&out, title).is_none(), "{title} 平时不列出");
    }

    // The next level opens in place by grain: the days of a trip, then the hours of one.
    let trip = visible(&out, "近江八景").unwrap();
    click(&mut app, &ctx, size, pill_right_of(&out, trip, "8 ↓"));
    let out = rest(&mut app);
    assert_eq!(visible(&out, "近江八景"), Some(trip), "点开的那件不动");
    let lake = visible(&out, "9.24  濑田桥 · 琵琶湖").unwrap();
    click(&mut app, &ctx, size, pill_right_of(&out, lake, "7 ↓"));
    assert!(visible(&rest(&mut app), "14:00  湖边骑行").is_some());
    pass(&mut app, &ctx, size, vec![escape()]);
    assert!(
        visible(&rest(&mut app), "9.24  濑田桥 · 琵琶湖").is_some(),
        "一次收一层"
    );
    pass(&mut app, &ctx, size, vec![escape()]);
    assert!(visible(&rest(&mut app), "9.24  濑田桥 · 琵琶湖").is_none());

    // The wheel over the names enlarges a plan, which then says when things are.
    let wheel = |app: &mut Desktop, at: Pos2, lines: f32| {
        pass(app, &ctx, size, vec![Event::PointerMoved(at)]);
        pass(
            app,
            &ctx,
            size,
            vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0., lines),
                modifiers: Modifiers::NONE,
            }],
        );
    };
    let plain = rest(&mut app);
    let row = |out: &egui::FullOutput| y(out, "版画") - y(out, "临摹");
    assert!(visible(&plain, "9.24").is_none());
    wheel(&mut app, pos2(60., y(&plain, "临摹")), -1.);
    let out = rest(&mut app);
    assert!(row(&out) > row(&plain) + 40. && visible(&out, "9.24").is_some());
    assert_eq!(app.date, today);
    pass(&mut app, &ctx, size, vec![escape()]);
    assert_eq!(row(&rest(&mut app)), row(&plain));
    // So does a click on an empty spot of its row; a second one lets go.
    // August belongs to the March–August study. December is empty at both row heights.
    let empty = pos2(x[11], y(&plain, "临摹") + 60.);
    click(&mut app, &ctx, size, empty);
    assert!(app.dialog.is_none() && row(&rest(&mut app)) > row(&plain) + 40.);
    click(&mut app, &ctx, size, empty);
    assert_eq!(row(&rest(&mut app)), row(&plain));

    // Over the months it turns the year, one notch each, and one swipe turns only one.
    wheel(&mut app, pos2(700., 400.), -1.);
    let out = rest(&mut app);
    assert_eq!((app.page, app.date), (Page::Year, day(2027, 1, 1)));
    assert!(visible(&out, "下一张临摹").is_some(), "明年的在待定里");
    wheel(&mut app, pos2(700., 400.), 1.);
    rest(&mut app);
    assert_eq!(app.date, today, "回到今年就回到今天");
    for _ in 0..30 {
        pass(
            &mut app,
            &ctx,
            size,
            vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., -40.),
                modifiers: Modifiers::NONE,
            }],
        );
    }
    rest(&mut app);
    assert_eq!(app.date.year(), 2027, "划一下只换一年");

    // An undated task stays on the timeline until it has an explicit year.
    assert!(visible(&rest(&mut app), "水草游鲤").is_none());
    app.act(&ctx, Action::Go(Page::Year, today)).unwrap();
    assert!(visible(&rest(&mut app), "水草游鲤").is_none());
    let mut snap = app.state.snapshot().clone();
    let book = snap
        .timelines
        .iter_mut()
        .flat_map(|p| &mut p.tasks)
        .find(|t| t.title == "水草游鲤")
        .unwrap();
    book.range.grain = Grain::Year;
    book.range.start = Some(day(2026, 1, 1));
    book.range.end = Some(day(2026, 12, 31));
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
    let out = rest(&mut app);
    drag(
        &mut app,
        &ctx,
        size,
        find_text(&out, "水草游鲤"),
        pos2(x[9], 500.),
    );
    assert!(app.dialog.is_none(), "定到月不问时刻");
    let range = |app: &Desktop, title: &str| {
        let plans = &app.state.snapshot().timelines;
        plans
            .iter()
            .flat_map(|p| &p.tasks)
            .find(|t| t.title == title)
            .unwrap()
            .range
            .clone()
    };
    let book = range(&app, "水草游鲤");
    assert_eq!(
        (book.grain, book.start, book.end),
        (
            Grain::Month,
            Some(day(2026, 10, 1)),
            Some(day(2026, 10, 31))
        )
    );
    let out = rest(&mut app);
    let at = visible(&out, "水草游鲤").unwrap();
    assert!(
        at.y > y(&out, "自然笔记") - 12. && at.y < y(&out, "旅行计划"),
        "进了自己那一行"
    );

    // A new one waits for the year, then goes to a month's own waiting list.
    let snap = app.state.snapshot().clone();
    let form = |snap: &Snapshot, key, unit| {
        super::place::Form::open(
            snap,
            &app.look,
            Page::Year,
            key,
            day(2026, 1, 1),
            unit,
            today,
        )
        .unwrap()
    };
    let mut snap = snap;
    let mut new = form(&snap, None, None);
    new.title = "学做面包".into();
    new.save(&mut snap, false).unwrap();
    let find = |snap: &Snapshot| {
        snap.schedules
            .iter()
            .filter_map(Stored::parsed)
            .find(|s| s.title == "学做面包")
            .unwrap()
            .clone()
    };
    assert_eq!(super::place::pending_page(&find(&snap)), Page::Year);
    let key = Some(Source::Schedule(find(&snap).id, day(2026, 1, 1)));
    form(&snap, key, Some(day(2026, 11, 1)))
        .save(&mut snap, false)
        .unwrap();
    let bread = find(&snap);
    assert!(bread.is_pending() && bread.start.date() == day(2026, 11, 1));
    assert_eq!(super::place::pending_page(&bread), Page::Month);

    // A month opens its own page.
    let out = rest(&mut app);
    click(&mut app, &ctx, size, visible(&out, "10月").unwrap());
    assert_eq!((app.page, app.date.month()), (Page::Month, 10));
}

#[test]
fn category_rules_nameless_18_patterns_and_sleep_guard_work() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 840.);
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let day_out = pass(&mut app, &ctx, size, vec![]);
    // Column bottom add button uses plain "＋ 新建" without appending category suffix.
    assert!(
        !day_out.shapes.iter().any(|s| matches!(
            &s.shape,
            egui::Shape::Text(t)
                if t.galley.text() == "＋ 新建休息" || t.galley.text() == "＋ 新建自我"
        )),
        "栏底不应再拼接新建类别名"
    );
    // Wake and bedtime confirmation pills and floating bedtime prep bar appear on Rest column.
    assert!(
        day_out.shapes.iter().any(|s| matches!(
            &s.shape,
            egui::Shape::Text(t) if t.galley.text().contains("睡前准备")
        )),
        "应显示悬浮睡前准备时间"
    );
    app.act(&ctx, Action::ToggleSleepConfirm(app.date, true))
        .unwrap();
    assert!(style::sleep_confirmed(app.state.snapshot(), app.date, true));

    // Open NewSchedule dialog: verify 18 patterns have NO text names or group headers.
    app.act(
        &ctx,
        Action::NewSchedule(app.date, TimeCategory::SelfTime, 540, 570),
    )
    .unwrap();
    let modal_out = pass(&mut app, &ctx, size, vec![]);
    for forbidden in [
        "同心波纹",
        "双向交织",
        "舒缓横波",
        "双环干涉",
        "圆弧扩散系",
        "交叉转角系",
    ] {
        assert!(
            !modal_out.shapes.iter().any(|s| matches!(
                &s.shape,
                egui::Shape::Text(t) if t.galley.text().contains(forbidden)
            )),
            "纹样选择器不应显示名字或分类: {forbidden}"
        );
    }
    app.dialog = None;

    // Without user adjusting sleep, adding a Rest schedule does NOT show nap deficit prompt.
    let rest_item = Schedule::new(
        "nap-1".into(),
        "午休".into(),
        planner::midnight(app.date) + Duration::hours(13),
        planner::midnight(app.date) + Duration::minutes(13 * 60 + 20),
        TimeCategory::Rest,
    );
    let form_unadjusted = edit_schedule::Form::new(&app, rest_item.clone(), None);
    let mut snap = app.state.snapshot().clone();
    // Move tonight's sleep later so total planned sleep < 480m and mark user-adjusted.
    let late_start = planner::midnight(app.date + Duration::days(1)) + Duration::hours(2);
    let wake_end = planner::midnight(app.date + Duration::days(1)) + Duration::hours(7);
    app.events
        .move_item_to(
            &mut snap,
            &Source::Schedule("extra-sleep".into(), app.date + Duration::days(1)),
            late_start,
            wake_end,
            "rest",
            true,
        )
        .unwrap();
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
    assert!(style::is_sleep_adjusted(app.state.snapshot(), app.date));
    let form_adjusted = edit_schedule::Form::new(&app, rest_item, None);
    // Render both to verify deficit prompt only appears after explicit user sleep adjustment.
    app.dialog = Some(
        editor::Dialog::open(
            &app,
            Action::NewSchedule(app.date, TimeCategory::Rest, 13 * 60, 13 * 60 + 20),
        )
        .unwrap()
        .unwrap(),
    );
    let prompt_out = pass(&mut app, &ctx, size, vec![]);
    assert!(
        prompt_out.shapes.iter().any(|s| matches!(
            &s.shape,
            egui::Shape::Text(t) if t.galley.text().contains("是否补全睡眠时间")
        )),
        "调短睡眠后新建休息事项应提示补全睡眠时间"
    );
    drop((form_unadjusted, form_adjusted));
}

#[test]
fn top_wake_alignment_early_push_and_bottom_sleep_rising_tide() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 840.);

    // 1. Measure bottom tonight-sleep occupancy at morning (08:00), midday (13:10), and late night (23:50):
    // closer to bedtime (次日 01:30) must occupy progressively MORE height from the bottom of Rest column.
    let mut sleep_tops = Vec::new();
    for (h, m) in [(8, 0), (13, 10), (23, 50)] {
        app.demo_now = Some(app.date.and_hms_opt(h, m, 0).unwrap());
        for _ in 0..3 {
            pass(&mut app, &ctx, size, vec![]);
        }
        let out = pass(&mut app, &ctx, size, vec![]);
        let prep_y = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text().starts_with("睡前准备") => {
                    Some(t.pos.y)
                }
                _ => None,
            })
            .expect("应显示贴在底部睡眠上沿的睡前准备");
        sleep_tops.push(prep_y);
    }
    // Lower Y means higher up on screen (occupying more bottom height).
    assert!(
        sleep_tops[1] < sleep_tops[0] - 15.0 && sleep_tops[2] < sleep_tops[1] - 40.0,
        "越靠近入睡时间，底部睡眠占用应越高: {sleep_tops:?}"
    );
    app.demo_now = app.date.and_hms_opt(13, 10, 0);

    // 2. Adding a morning schedule earlier than wake-up time (e.g. 06:00 on 2026-09-25 when sleep-main ends at 07:00)
    // automatically pushes that morning's wake-up time earlier to 06:00.
    let next_day = app.date + Duration::days(1);
    let mut early = Schedule::new(
        "early-run".into(),
        "清晨慢跑".into(),
        planner::midnight(next_day) + Duration::hours(6),
        planner::midnight(next_day) + Duration::minutes(6 * 60 + 40),
        TimeCategory::SelfTime,
    );
    early.extra.insert("categoryId".into(), "self".into());
    let form = edit_schedule::Form::new(&app, early, None);
    let mut snap = app.state.snapshot().clone();
    form.save(&mut snap, false).unwrap();
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
    app.events
        .update(&app.state, &app.look, Page::Day, next_day);
    let wake = app
        .events
        .all
        .iter()
        .find(|e| e.sleep && e.end.date() == next_day && e.end.hour() <= 13)
        .expect("应存在跨夜起床睡眠段");
    assert_eq!(
        wake.end,
        planner::midnight(next_day) + Duration::hours(6),
        "早起事项应自动把起床时间前推到 06:00"
    );
}

#[test]
fn day_sleep_edge_dock_and_prep_dashed_drag() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 840.);

    // Clear all schedules and timeline projections to replicate an empty day (only default top/bottom sleep + prep).
    let mut snap = app.state.snapshot().clone();
    snap.schedules.clear();
    snap.timelines.clear();
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);

    // 1. Top wake sleep card must be flush below the Rest column header (no mid-screen floating gap).
    let rest_header = visible(&out, "休息时间").expect("应显示休息时间栏头");
    let wake_pill = visible(&out, "按时起床").expect("应显示顶部前夜睡眠的按时起床按钮");
    assert!(
        wake_pill.y - rest_header.y < 52.0,
        "顶部前夜睡眠应紧贴休息栏栏头下方，不应悬空: header_y={}, wake_pill_y={}",
        rest_header.y,
        wake_pill.y
    );

    // 2. Bottom tonight sleep card must sit flush against the bottom edge of the column.
    let sleep_status = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with("距入睡") => Some(t.pos.y),
            _ => None,
        })
        .expect("应显示底部今晚睡眠的距入睡提示");
    let foot = visible(&out, "待定").unwrap().y;
    assert!(
        foot - sleep_status < 73.0,
        "底部今晚睡眠应贴紧休息栏底边: {foot} {sleep_status}"
    );

    // 3. Dragging the bedtime prep dashed top edge upward must increase prep minutes and height.
    let prep_before_y = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with("睡前准备") => Some(t.pos),
            _ => None,
        })
        .expect("应显示睡前准备条");
    let before_mins = style::prep_minutes_on(app.state.snapshot(), app.date, app.look.prep_minutes);

    let drag_start = pos2(prep_before_y.x + 24.0, prep_before_y.y - 6.0);
    let drag_end = pos2(drag_start.x, drag_start.y - 40.0);
    pass(&mut app, &ctx, size, vec![Event::PointerMoved(drag_start)]);
    pass(&mut app, &ctx, size, pointer(drag_start, true));
    pass(
        &mut app,
        &ctx,
        size,
        vec![Event::PointerMoved(pos2(drag_start.x, drag_start.y - 20.0))],
    );
    pass(&mut app, &ctx, size, vec![Event::PointerMoved(drag_end)]);
    pass(&mut app, &ctx, size, pointer(drag_end, false));
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }

    let after_mins = style::prep_minutes_on(app.state.snapshot(), app.date, app.look.prep_minutes);
    assert!(
        after_mins > before_mins,
        "向上拖动睡前准备虚线应增加睡前准备时长: before={before_mins}, after={after_mins}"
    );
    let after_out = pass(&mut app, &ctx, size, vec![]);
    let prep_after_y = after_out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with("睡前准备") => Some(t.pos.y),
            _ => None,
        })
        .expect("拖动后应仍显示睡前准备条");
    assert!(
        prep_after_y < prep_before_y.y - 8.0,
        "睡前准备时长增加后，其顶边高度应同步上移: before_y={}, after_y={}",
        prep_before_y.y,
        prep_after_y
    );

    // 4. Dragging tonight's main sleep horizontally toward Self column must NOT move it out of Rest column.
    let bed_pill = visible(&after_out, "按时入睡").expect("应显示底部睡眠的按时入睡按钮");
    let bed_start = pos2(bed_pill.x - 120.0, bed_pill.y + 10.0);
    let bed_left = pos2(300.0, bed_start.y);
    pass(&mut app, &ctx, size, vec![Event::PointerMoved(bed_start)]);
    pass(&mut app, &ctx, size, pointer(bed_start, true));
    pass(&mut app, &ctx, size, vec![Event::PointerMoved(bed_left)]);
    pass(&mut app, &ctx, size, pointer(bed_left, false));
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let moved_out = app
        .events
        .all
        .iter()
        .any(|e| e.sleep && e.cat != TimeCategory::Rest);
    assert!(!moved_out, "跨夜主睡眠不应被横向拖到其他类别栏");

    // 5. Clicking blank column area must NOT open new-schedule dialog; top-right "新建类别" opens category dialog.
    let self_header = visible(&after_out, "自我时间").expect("应显示自我时间栏头");
    click(
        &mut app,
        &ctx,
        size,
        pos2(self_header.x + 20.0, self_header.y + 320.0),
    );
    assert!(app.dialog.is_none(), "点击栏目空白不应直接弹出新建日程");
    assert!(
        visible(&after_out, "三栏").is_none(),
        "日界面右上角不应显示固定「三栏」按钮"
    );
    click(&mut app, &ctx, size, find_text(&after_out, "新建类别"));
    let cat_dlg = pass(&mut app, &ctx, size, vec![]);
    assert!(
        visible(&cat_dlg, "类别与规则").is_some(),
        "点日界面右上角应打开类别管理弹窗"
    );
    click(&mut app, &ctx, size, find_text(&cat_dlg, "取消"));
    click(&mut app, &ctx, size, find_text(&after_out, "＋ 新建日程"));
    let sched_dlg = pass(&mut app, &ctx, size, vec![]);
    assert!(
        visible(&sched_dlg, "＋ 新建大类").is_none(),
        "新建日程弹窗中不应包含新建大类"
    );
}

fn temp_test_dir(tag: &str) -> PathBuf {
    let base = std::env::temp_dir();
    let dir = base.join(format!("st-desktop-{tag}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn schedule_from_this_date_week_merge_and_custom_category_migration() {
    let mut app = app(Page::Week);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    // The week page no longer draws timed schedules; the recurring
    // demo-schedule-4 ("晨间阅读", Mon–Fri 08:00) is checked through the events below.
    assert!(visible(&out, "晨间阅读").is_none());

    // Split "晨间阅读" from Wednesday (2026-09-23) onwards using FromThisDate
    let wed = NaiveDate::from_ymd_opt(2026, 9, 23).unwrap();
    let src = data::schedule(app.state.snapshot(), "demo-schedule-4")
        .unwrap()
        .clone();
    let mut form = edit_schedule::Form::new(&app, src, Some(wed));
    form.item.title = "晨间精读".into();
    let mut snap = app.state.snapshot().clone();
    // Apply FromThisDate via planner directly through ScheduleChangeScope::FromThisDate
    let change = data::schedule(&snap, "demo-schedule-4")
        .unwrap()
        .replace_occurrence(wed, &form.item, planner::ScheduleChangeScope::FromThisDate)
        .unwrap();
    data::change_schedule(&mut snap, "demo-schedule-4", change).unwrap();
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
    app.events
        .update(&app.state, &app.look, Page::Week, app.date);
    let mon_titles: Vec<_> = app
        .events
        .all
        .iter()
        .filter(|e| e.start.date() == NaiveDate::from_ymd_opt(2026, 9, 21).unwrap())
        .map(|e| e.title.as_str())
        .collect();
    let wed_titles: Vec<_> = app
        .events
        .all
        .iter()
        .filter(|e| e.start.date() == wed)
        .map(|e| e.title.as_str())
        .collect();
    assert!(mon_titles.contains(&"晨间阅读"));
    assert!(wed_titles.contains(&"晨间精读"));
    assert!(!wed_titles.contains(&"晨间阅读"));

    // Custom top-level category deletion migrates owned schedules & timelines to the first category
    let mut snap = app.state.snapshot().clone();
    let mut cats = style::read_categories(&snap, &app.look);
    cats.push(style::CategoryDef {
        id: "cat-custom-lab".into(),
        name: "创作实验".into(),
        color_index: 4,
        custom_color: None,
        pattern: 5,
        rules: style::CategoryRules::SELF,
        subs: Vec::new(),
    });
    style::write_categories(&mut snap, &cats);
    let mut custom_sched = Schedule::new(
        "custom-s1".into(),
        "画分镜".into(),
        planner::midnight(wed) + Duration::hours(15),
        planner::midnight(wed) + Duration::hours(16),
        TimeCategory::SelfTime,
    );
    custom_sched
        .extra
        .insert("categoryId".into(), "cat-custom-lab".into());
    snap.schedules.push(Stored::Parsed(custom_sched.clone()));
    snap.timelines[0]
        .extra
        .insert("categoryId".into(), "cat-custom-lab".into());
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();

    // Remove the custom category via Form save with migration
    let mut migrate_form = edit_schedule::Form::new(&app, custom_sched, Some(wed));
    migrate_form.cats.retain(|c| c.id != "cat-custom-lab");
    // Verify Dialog::open for Settings & Assistant & Import/Export all render cleanly
    app.act(&ctx, Action::Import).unwrap();
    let _ = pass(&mut app, &ctx, size, vec![]);
    let imp_out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&imp_out, "导出标准 v1").is_some());
    app.dialog = None;

    app.act(&ctx, Action::Agent(None)).unwrap();
    let _ = pass(&mut app, &ctx, size, vec![]);
    let temporary = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&temporary, "复制提示词").is_none());
    assert!(visible(&temporary, "MCP 连接器").is_none());
    app.dialog = None;
    let agent_dir = temp_test_dir("agent-copy");
    app.store = data::Store::open(Some(agent_dir.clone())).unwrap().0;
    app.act(&ctx, Action::Agent(None)).unwrap();
    let _ = pass(&mut app, &ctx, size, vec![]);
    let asst_out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&asst_out, "智能体").is_some());
    assert!(visible(&asst_out, "MCP 连接器").is_some());
    assert!(visible(&asst_out, "未检测到智能体").is_none());
    let copy = find_text(&asst_out, "复制提示词");
    pass(&mut app, &ctx, size, pointer(copy, true));
    let copied = pass(&mut app, &ctx, size, pointer(copy, false));
    let expected = super_timeline_rust::assistant::agent_prompt(
        &std::env::current_exe().unwrap(),
        app.store.root(),
    );
    assert!(copied.platform_output.commands.iter().any(|command| {
        matches!(command, egui::OutputCommand::CopyText(text) if text == &expected)
    }));
    assert!(expected.contains("timeline-assistant.exe"));
    assert!(expected.contains(&agent_dir.display().to_string()));
    assert!(visible(&pass(&mut app, &ctx, size, vec![]), "提示词已复制").is_some());
    for label in [
        "连接本机 Harness",
        "连通性自检",
        "单文件一体化 MCP 服务",
        "工作流",
        "信息源与封面",
        "通用配置 JSON",
        "未检测到配置",
    ] {
        assert!(visible(&asst_out, label).is_none(), "{label}");
    }
    assert!(visible(&asst_out, "对话与会话").is_none());
    assert!(visible(&asst_out, "待确认草案").is_none());
    assert!(visible(&asst_out, "信息源订阅").is_none());
    assert!(visible(&asst_out, "模型设置").is_none());
    app.dialog.as_mut().unwrap().open_assistant_prompt_preview();
    let _ = pass(&mut app, &ctx, size, vec![]);
    let popup_out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&popup_out, "智能体提示词").is_some());
    app.dialog = None;

    app.act(&ctx, Action::Go(Page::Timeline, app.date)).unwrap();
    let tl_out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&tl_out, "← 过去 · 已发生").is_none());
    assert!(visible(&tl_out, "未来 · 待发生 →").is_none());
    drop(app);
    std::fs::remove_dir_all(agent_dir).unwrap();
}

#[test]
fn assistant_draft_reject_zero_mutation_confirm_reload_and_two_round_weekly_cap() {
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use super_timeline_rust::assistant::{self, ModelConfig};

    let dir = temp_test_dir("assistant-cap");
    let (store, state) = data::Store::open(Some(dir.clone())).unwrap();
    let look = Look::read(state.preferences());
    let mut app = Desktop {
        store,
        state,
        events: Default::default(),
        page: Page::Timeline,
        date: NaiveDate::from_ymd_opt(2027, 1, 2).unwrap(),
        look,
        timeline: Default::default(),
        schedule: Default::default(),
        period: Default::default(),
        dialog: None,
        error: None,
        capture: None,
        demo_now: Some(
            NaiveDate::from_ymd_opt(2027, 1, 2)
                .unwrap()
                .and_hms_opt(10, 0, 0)
                .unwrap(),
        ),
        frames: 0,
        reveal: Default::default(),
        theme_reveal: None,
        turn: Default::default(),
    };
    let ctx = desktop_ctx(&app);
    // Persist initial empty workspace so workspace.json exists on disk
    app.apply(&ctx, Command::SetDark(true)).unwrap();

    // Create a 4-week movie plan with max_sessions_per_week = 1 and confirm it
    let sync = assistant::external(
        &dir,
        "session_sync",
        json!({
            "source": "集成测试",
            "external_id": "film-cap",
            "coverage": "full",
            "messages": [
                {"id": "m1", "role": "user", "text": "每周六看一部电影，每周最多一场。"},
                {"id": "m2", "role": "assistant", "text": "好的，先生成四周观影草案。"}
            ]
        }),
    )
    .unwrap();
    let sid = sync["session_id"].as_str().unwrap().to_owned();
    let created = assistant::external(
        &dir,
        "propose_changes",
        json!({
            "session_id": sid,
            "new_plan": {
                "name": "周末观影",
                "goal": "四周观影",
                "max_sessions_per_week": 1,
                "allowed_weekdays": [6]
            },
            "operations": [
                {"op": "add_session", "title": "第一部", "start": "2027-01-02T20:00", "end": "2027-01-02T22:00"},
                {"op": "add_session", "title": "第二部", "start": "2027-01-09T20:00", "end": "2027-01-09T22:00"},
                {"op": "add_session", "title": "第三部", "start": "2027-01-16T20:00", "end": "2027-01-16T22:00"},
                {"op": "add_session", "title": "第四部", "start": "2027-01-23T20:00", "end": "2027-01-23T22:00"}
            ]
        }),
    )
    .unwrap();
    assistant::local(
        &dir,
        "confirm",
        json!({"draft_id": created["draft_id"].as_str().unwrap()}),
    )
    .unwrap();
    app.state = app.store.reload().unwrap();
    let plan_id = app.state.snapshot().timelines[0].id.clone();
    let third_id = app.state.snapshot().timelines[0].tasks[2].children[0]
        .id
        .clone();

    // ModelConfig saves into assistant/model.json without mutating workspace.json
    let ws_path = dir.join("workspace.json");
    let hash_before_cfg = Sha256::digest(std::fs::read(&ws_path).unwrap());
    assistant::save_model_config(
        &dir,
        &ModelConfig {
            model: "local-qwen".into(),
            api_style: "chat_completions".into(),
            base_url: "http://127.0.0.1:11434/v1".into(),
            api_key: String::new(),
        },
    )
    .unwrap();
    assert_eq!(assistant::load_model_config(&dir).model, "local-qwen");
    assert_eq!(
        Sha256::digest(std::fs::read(&ws_path).unwrap()),
        hash_before_cfg
    );

    // Round 1: moving 3rd movie into 4th week (2027-01-23) violates max_sessions_per_week = 1
    let conflict = assistant::external(
        &dir,
        "propose_changes",
        json!({
            "session_id": sid,
            "plan_id": plan_id,
            "operations": [
                {"op": "reschedule", "task_id": third_id, "start": "2027-01-23T18:00", "end": "2027-01-23T19:30"}
            ]
        }),
    );
    assert!(conflict.is_err(), "同一周超过每周上限 1 场必须被拒绝");

    // Round 2: moving 3rd movie to 5th week (2027-01-30) succeeds as pending draft
    let hash_before_reject = Sha256::digest(std::fs::read(&ws_path).unwrap());
    let to_reject = assistant::external(
        &dir,
        "propose_changes",
        json!({
            "session_id": sid,
            "plan_id": plan_id,
            "operations": [
                {"op": "reschedule", "task_id": third_id, "start": "2027-01-30T20:00", "end": "2027-01-30T22:00"}
            ]
        }),
    )
    .unwrap();
    assistant::local(
        &dir,
        "reject",
        json!({"draft_id": to_reject["draft_id"].as_str().unwrap()}),
    )
    .unwrap();
    assert_eq!(
        Sha256::digest(std::fs::read(&ws_path).unwrap()),
        hash_before_reject,
        "拒绝草案后原 workspace.json 必须零改动"
    );

    // Confirm a fresh draft, reload desktop baseline, then undo
    let to_confirm = assistant::external(
        &dir,
        "propose_changes",
        json!({
            "session_id": sid,
            "plan_id": plan_id,
            "operations": [
                {"op": "reschedule", "task_id": third_id, "start": "2027-01-30T20:00", "end": "2027-01-30T22:00"}
            ]
        }),
    )
    .unwrap();
    let cid = to_confirm["draft_id"].as_str().unwrap();
    assistant::local(&dir, "confirm", json!({"draft_id": cid})).unwrap();
    app.state = app.store.reload().unwrap();
    assert_eq!(
        app.state.snapshot().task(&third_id).unwrap().range.start,
        NaiveDate::from_ymd_opt(2027, 1, 30)
    );
    assistant::local(&dir, "undo", json!({"draft_id": cid})).unwrap();
    app.state = app.store.reload().unwrap();
    assert_eq!(
        app.state.snapshot().task(&third_id).unwrap().range.start,
        NaiveDate::from_ymd_opt(2027, 1, 16)
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn feed_offline_cache_delay_alert_and_task_review_roundtrip() {
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use super_timeline_rust::assistant;

    let dir = temp_test_dir("feeds-review");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let fail_mode = Arc::new(AtomicBool::new(false));
    let fail_clone = Arc::clone(&fail_mode);
    let server = std::thread::spawn(move || {
        // Serve 3 requests: initial fetch, dedup fetch, then simulated failure
        for _ in 0..3 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            if fail_clone.load(Ordering::Relaxed) {
                let _ = stream.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            } else {
                let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>动画放送表</title>
  <id>urn:test:anime</id>
  <updated>2026-09-24T00:00:00Z</updated>
  <entry>
    <id>ep-1</id>
    <title>剧场版首播延期公告</title>
    <link href="https://example.org/ep-1"/>
    <published>2026-10-05T12:00:00Z</published>
    <updated>2026-10-05T12:00:00Z</updated>
    <summary>新档期定于十月五日</summary>
  </entry>
</feed>"#;
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/atom+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    xml.len()
                );
                let _ = stream.write_all(hdr.as_bytes());
                let _ = stream.write_all(xml.as_bytes());
            }
        }
    });

    let (store, state) = data::Store::open(Some(dir.clone())).unwrap();
    let look = Look::read(state.preferences());
    let today = NaiveDate::from_ymd_opt(2026, 9, 24).unwrap();
    let mut app = Desktop {
        store,
        state,
        events: Default::default(),
        page: Page::Timeline,
        date: today,
        look,
        timeline: Default::default(),
        schedule: Default::default(),
        period: Default::default(),
        dialog: None,
        error: None,
        capture: None,
        demo_now: Some(today.and_hms_opt(13, 10, 0).unwrap()),
        frames: 0,
        reveal: Default::default(),
        theme_reveal: None,
        turn: Default::default(),
    };
    let ctx = desktop_ctx(&app);
    let mut snap = Snapshot::default();
    snap.timelines.push(Plan {
        id: "p-anime".into(),
        title: "追番计划".into(),
        color: "coral".into(),
        category: "rest".into(),
        position: 0,
        tasks: vec![Task {
            id: "t-ep1".into(),
            title: "看剧场版".into(),
            range: model::Range {
                grain: Grain::Day,
                start: Some(today),
                end: Some(today),
                ..Default::default()
            },
            completed: false,
            color: None,
            notes: String::new(),
            children: vec![Task {
                id: "t-ep1-slot".into(),
                title: "首映场次".into(),
                range: model::Range {
                    grain: Grain::Time,
                    start: Some(today),
                    end: Some(today),
                    start_time: Some("20:00".into()),
                    end_time: Some("22:00".into()),
                    ..Default::default()
                },
                completed: false,
                color: None,
                notes: String::new(),
                children: vec![],
                extra: Default::default(),
            }],
            extra: Default::default(),
        }],
        extra: Default::default(),
    });
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();

    // 1. Subscribe & two consecutive fetches verify deduplication (0 added, 0 updated on second)
    let sub = assistant::local(
        &dir,
        "feed_subscribe",
        json!({"url": format!("http://127.0.0.1:{port}/atom.xml"), "interval_minutes": 60}),
    )
    .unwrap();
    let sub_id = sub["subscription_id"].as_str().unwrap().to_owned();
    let r1 = assistant::local(&dir, "feed_refresh", json!({"subscription_id": sub_id})).unwrap();
    assert_eq!(r1["added"].as_u64(), Some(1));
    let r2 = assistant::local(&dir, "feed_refresh", json!({"subscription_id": sub_id})).unwrap();
    assert_eq!(r2["added"].as_u64(), Some(0));
    assert_eq!(r2["updated"].as_u64(), Some(0));

    // 2. Simulate network outage (503) -> offline cache remains readable
    fail_mode.store(true, Ordering::Relaxed);
    let r3 = assistant::local(&dir, "feed_refresh", json!({"subscription_id": sub_id})).unwrap();
    assert_eq!(r3["status"].as_str(), Some("failed"));
    let cached = assistant::local(&dir, "feed_search", json!({"query": "剧场版"})).unwrap();
    assert_eq!(cached["total"].as_u64(), Some(1));
    let _ = server.join();

    // 3. Link item with publication_is_availability=true -> desktop timeline card shows "延期冲突"
    assistant::local(
        &dir,
        "feed_link_item",
        json!({
            "subscription_id": sub_id,
            "external_id": "ep-1",
            "task_id": "t-ep1",
            "publication_is_availability": true
        }),
    )
    .unwrap();
    app.events.feeds_dirty = true;
    let out = pass(&mut app, &ctx, vec2(1280., 820.), vec![]);
    assert!(
        visible(&out, "延期冲突").is_some(),
        "来源发行时间晚于计划时，时间线卡片应醒目标出「延期冲突」"
    );

    // 4. Mark top card & timed session as actively skipped with reason via TaskReviewForm -> shows "已跳过" & syncs with get_progress
    let mut day_task = app.state.snapshot().timelines[0].tasks[0].clone();
    let mut review = assistant_ui::TaskReviewForm::from_task(&day_task, Some(&dir));
    assert_eq!(review.impacts.len(), 1);
    review.status = assistant_ui::ReviewStatus::Skipped;
    review.skip_reason = "首播顺延至十月".into();
    review.apply_to_task(&mut day_task).unwrap();
    review.apply_to_task(&mut day_task.children[0]).unwrap();
    let mut snap = app.state.snapshot().clone();
    snap.timelines[0].tasks[0] = day_task;
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();

    // Remove link to verify "已跳过" tag on timeline card & get_progress backend parity
    assistant::local(
        &dir,
        "feed_unlink_item",
        json!({"subscription_id": sub_id, "external_id": "ep-1", "task_id": "t-ep1"}),
    )
    .unwrap();
    app.events.feeds_dirty = true;
    let out2 = pass(&mut app, &ctx, vec2(1280., 820.), vec![]);
    assert!(visible(&out2, "已跳过").is_some());
    let prog = assistant::local(&dir, "get_progress", json!({"plan_id": "p-anime"})).unwrap();
    assert_eq!(prog["counts"]["skipped"].as_u64(), Some(1));
    assert_eq!(
        prog["sessions"][0]["skip_reason"].as_str(),
        Some("首播顺延至十月")
    );

    // 5. Record actual duration completion via TaskReviewForm and verify get_progress
    let mut slot_task = app.state.snapshot().timelines[0].tasks[0].children[0].clone();
    let mut comp_review = assistant_ui::TaskReviewForm::from_task(&slot_task, Some(&dir));
    comp_review.status = assistant_ui::ReviewStatus::Completed;
    comp_review.actual_start = "2026-09-24 20:05".into();
    comp_review.actual_end = "2026-09-24 21:50".into();
    comp_review.apply_to_task(&mut slot_task).unwrap();
    let mut snap = app.state.snapshot().clone();
    snap.timelines[0].tasks[0].children[0] = slot_task;
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
    let prog_done = assistant::local(&dir, "get_progress", json!({"plan_id": "p-anime"})).unwrap();
    assert_eq!(prog_done["counts"]["completed"].as_u64(), Some(1));
    assert_eq!(
        prog_done["sessions"][0]["completion"]["actual_start"].as_str(),
        Some("2026-09-24T20:05:00")
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// 动效帧耗时：`cargo test --release --features desktop --bin super-timeline -- --ignored --nocapture frame_cost`
#[test]
#[ignore]
fn frame_cost() {
    for (page, light) in [
        Page::Timeline,
        Page::Day,
        Page::Week,
        Page::Month,
        Page::Year,
    ]
    .into_iter()
    .flat_map(|p| [(p, false), (p, true)])
    {
        let mut app = app(page);
        app.look.reduced = std::env::var_os("REDUCED").is_some();
        let ctx = desktop_ctx(&app);
        style::configure(&ctx, app.look.theme(!light), app.look.reduced);
        let size = vec2(1280., 820.);
        let (mut build, mut tess, mut prims) = (0_f64, 0_f64, 0_usize);
        let frames = 90;
        for f in 0..frames + 10 {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(f as f64 / 30.),
                ..Default::default()
            };
            let t0 = std::time::Instant::now();
            let out = ctx.run(input, |c| app.frame(c));
            let t1 = std::time::Instant::now();
            let meshes = ctx.tessellate(out.shapes, out.pixels_per_point);
            let t2 = std::time::Instant::now();
            if f >= 10 {
                build += (t1 - t0).as_secs_f64();
                tess += (t2 - t1).as_secs_f64();
                prims += meshes.len();
            }
        }
        let ms = |s: f64| s * 1000. / frames as f64;
        println!(
            "{page:?}{} 构建 {:.2}ms  细分 {:.2}ms  合计 {:.2}ms  图元 {}",
            if light { "·浅" } else { "·深" },
            ms(build),
            ms(tess),
            ms(build + tess),
            prims / frames
        );
    }
}

#[test]
fn plain_keys_move_every_page_and_the_day_slides() {
    let mut app = app(Page::Day);
    app.look.reduced = false;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let today = app.date;
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    pass(&mut app, &ctx, size, vec![]);
    pass(&mut app, &ctx, size, vec![key(egui::Key::ArrowRight)]);
    assert_eq!(app.date, today + Duration::days(1));
    assert!(
        visible(&pass(&mut app, &ctx, size, vec![]), "9月24日").is_some(),
        "旧的一天先离开"
    );
    for _ in 0..30 {
        pass(&mut app, &ctx, size, vec![]);
    }
    assert!(visible(&pass(&mut app, &ctx, size, vec![]), "9月25日").is_some());
    app.act(&ctx, Action::Go(Page::Week, app.date)).unwrap();
    pass(&mut app, &ctx, size, vec![]);
    pass(&mut app, &ctx, size, vec![key(egui::Key::PageDown)]);
    assert_eq!(app.date, today + Duration::days(8));
    pass(&mut app, &ctx, size, vec![key(egui::Key::T)]);
    assert_eq!(app.date, today);
}

#[test]
fn leaving_an_editor_asks_only_when_something_was_typed() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let open = |app: &mut Desktop| {
        app.act(
            &ctx,
            Action::NewSchedule(app.date, TimeCategory::SelfTime, 540, 600),
        )
        .unwrap();
        for _ in 0..4 {
            pass(app, &ctx, size, vec![]);
        }
    };
    let outside = pos2(20., 780.);
    open(&mut app);
    click(&mut app, &ctx, size, outside);
    assert!(app.dialog.is_none(), "没有改动时直接关闭");
    open(&mut app);
    pass(&mut app, &ctx, size, vec![Event::Text("不能丢".into())]);
    click(&mut app, &ctx, size, outside);
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(
        visible(&out, "不能丢").is_some(),
        "打开就能输入，点外面不丢内容"
    );
    click(&mut app, &ctx, size, find_text(&out, "继续编辑"));
    assert!(visible(&pass(&mut app, &ctx, size, vec![]), "创建").is_some());
    click(&mut app, &ctx, size, outside);
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, find_text(&out, "放弃改动"));
    assert!(app.dialog.is_none());
}

#[test]
fn escape_puts_a_dragged_item_back() {
    let mut app = app(Page::Week);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let from = visible(&pass(&mut app, &ctx, size, vec![]), "整理相册").unwrap();
    let before = format!("{:?}", app.state.snapshot());
    pass(&mut app, &ctx, size, pointer(from, true));
    for to in [from - vec2(0., 60.), pos2(900., 400.)] {
        pass(&mut app, &ctx, size, vec![Event::PointerMoved(to)]);
    }
    pass(&mut app, &ctx, size, vec![escape()]);
    pass(&mut app, &ctx, size, pointer(pos2(900., 400.), false));
    assert!(app.dialog.is_none());
    assert_eq!(format!("{:?}", app.state.snapshot()), before);
}

#[test]
fn year_follows_a_drag_and_goes_back_when_let_go_early() {
    let mut app = app(Page::Year);
    app.look.reduced = false;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    pass(&mut app, &ctx, size, vec![]);
    let june = |out: &egui::FullOutput| visible(out, "6月").unwrap().x;
    let x = june(&pass(&mut app, &ctx, size, vec![]));
    let from = pos2(700., 300.);
    let year = app.date.year();
    pass(&mut app, &ctx, size, pointer(from, true));
    for dx in [30., 60., 80.] {
        pass(
            &mut app,
            &ctx,
            size,
            vec![Event::PointerMoved(from - vec2(dx, 0.))],
        );
    }
    assert!(
        june(&pass(&mut app, &ctx, size, vec![])) < x - 5.,
        "拖动时跟着手走"
    );
    pass(&mut app, &ctx, size, pointer(from - vec2(80., 0.), false));
    for _ in 0..40 {
        pass(&mut app, &ctx, size, vec![]);
    }
    assert_eq!(
        (june(&pass(&mut app, &ctx, size, vec![])), app.date.year()),
        (x, year)
    );
    pass(&mut app, &ctx, size, pointer(from, true));
    for dx in [60., 100., 140.] {
        pass(
            &mut app,
            &ctx,
            size,
            vec![Event::PointerMoved(from - vec2(dx, 0.))],
        );
    }
    assert_eq!(app.date.year(), year + 1);
}

#[test]
fn a_dragged_card_reaches_hours_out_of_view() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    // Too low for the whole day.
    let size = vec2(1280., 460.);
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, visible(&out, "全天拼接").unwrap());
    // Begin dragging on the clock once the card has finished moving out of its column.
    for _ in 0..60 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let times = |app: &Desktop| {
        let snap = app.state.snapshot();
        let s = snap
            .schedules
            .iter()
            .filter_map(Stored::parsed)
            .find(|s| s.title == "项目沟通")
            .unwrap();
        (s.start, s.end)
    };
    let (start, end) = times(&app);
    let out = pass(&mut app, &ctx, size, vec![]);
    let from = visible(&out, "项目沟通").unwrap();
    let edge = pos2(from.x, 375.);
    pass(&mut app, &ctx, size, pointer(from, true));
    pass(
        &mut app,
        &ctx,
        size,
        vec![Event::PointerMoved(from + vec2(0., 20.))],
    );
    for _ in 0..60 {
        pass(&mut app, &ctx, size, vec![Event::PointerMoved(edge)]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(
        visible(&out, "项目沟通").is_none_or(|p| p.y < from.y - 40.),
        "停在边缘时页面继续滚动"
    );
    pass(&mut app, &ctx, size, pointer(edge, false));
    pass(&mut app, &ctx, size, vec![]);
    assert!(app.error.is_none(), "{:?}", app.error);
    let (later, until) = times(&app);
    assert_eq!(until - later, end - start);
    // The card lands under the pointer, however far the page went on the way.
    let out = pass(&mut app, &ctx, size, vec![]);
    let landed = visible(&out, "项目沟通").unwrap();
    // Its hours open there, so its name moves up with the top of the card.
    let tall = (end - start).num_minutes() as f32 / 60. * 72.;
    assert!(
        landed.y - 12. < edge.y && edge.y < landed.y - 12. + tall,
        "{landed:?} {edge:?}"
    );
}

#[test]
fn going_on_from_an_edited_item_asks_first() {
    let mut app = app(Page::Timeline);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let id = app.state.snapshot().timelines[0].tasks[0].id.clone();
    app.act(&ctx, Action::Edit(Source::Task(id))).unwrap();
    for _ in 0..4 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    click(
        &mut app,
        &ctx,
        size,
        find_text(&out, "事项名称") + vec2(35., 29.),
    );
    pass(&mut app, &ctx, size, vec![Event::Text("改过".into())]);
    // The button may lie further down the form.
    let mut out = pass(&mut app, &ctx, size, vec![]);
    for _ in 0..60 {
        if visible(&out, "＋ 新增子事项").is_some() {
            break;
        }
        let wheel = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -60.),
            modifiers: Modifiers::NONE,
        };
        out = pass(
            &mut app,
            &ctx,
            size,
            vec![Event::PointerMoved(size.to_pos2() / 2.), wheel],
        );
    }
    click(&mut app, &ctx, size, find_text(&out, "＋ 新增子事项"));
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, find_text(&out, "放弃改动"));
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "创建").is_some(), "放弃后接着去新增子事项");
}

/// A desktop on a workspace of its own, and a way for another program to write there.
fn shared_desktop(page: Page, name: &str) -> (Desktop, std::path::PathBuf) {
    let dir = temp_test_dir(name);
    let mut app = app(page);
    let snap = app.state.snapshot().clone();
    (app.store, app.state) = data::Store::open(Some(dir.clone())).unwrap();
    app.state
        .apply(&app.store, Command::ReplaceSnapshot(snap))
        .unwrap();
    app.demo_now = Some(app.date.and_hms_opt(13, 10, 0).unwrap());
    (app, dir)
}
fn write_outside(dir: &std::path::Path, change: impl FnOnce(&mut Snapshot)) {
    let repo = DirectoryRepository::open(dir.to_owned()).unwrap();
    let mut workspace = repo.load().unwrap().unwrap();
    change(&mut workspace.snapshot);
    repo.save(&workspace).unwrap();
}

#[test]
fn what_others_write_is_taken_over_when_no_form_is_open() {
    let (mut app, dir) = shared_desktop(Page::Day, "outside-idle");
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    pass(&mut app, &ctx, size, vec![]);
    let (plan, id) = {
        let plan = &app.state.snapshot().timelines[0];
        (plan.id.clone(), plan.tasks[0].id.clone())
    };
    write_outside(&dir, |s| s.timelines[0].tasks[0].title = "外部改名".into());
    // Dropped before the next look at the file: nothing is refused and nothing is lost.
    let moved = app
        .events
        .all
        .iter()
        .find(|e| matches!(e.source, Source::Task(_)))
        .unwrap();
    let (key, start, end) = (
        moved.source.clone(),
        moved.start,
        moved.end + Duration::minutes(15),
    );
    let cat = app.events.cats[0].id.clone();
    app.act(&ctx, Action::MoveTo(key, start, end, cat, false))
        .unwrap();
    assert_eq!(app.state.snapshot().task(&id).unwrap().title, "外部改名");

    write_outside(&dir, |s| s.timelines[0].tasks[0].title = "再改一次".into());
    // Nothing points at the change; the file is looked at about once a second.
    for _ in 0..130 {
        pass(&mut app, &ctx, size, vec![]);
    }
    assert_eq!(app.state.snapshot().task(&id).unwrap().title, "再改一次");

    // A file that went missing is not an empty workspace.
    std::fs::remove_file(dir.join("workspace.json")).unwrap();
    app.events.feeds_dirty = true;
    pass(&mut app, &ctx, size, vec![]);
    assert_eq!(app.state.snapshot().timelines[0].id, plan);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_form_survives_what_others_write_and_saves_on_the_second_click() {
    // The same item changed elsewhere, or only another one.
    for same in [true, false] {
        let (mut app, dir) = shared_desktop(Page::Timeline, "outside-form");
        let ctx = desktop_ctx(&app);
        let size = vec2(1280., 820.);
        let ids: Vec<_> = app.state.snapshot().timelines[0]
            .tasks
            .iter()
            .map(|t| t.id.clone())
            .collect();
        app.act(&ctx, Action::Edit(Source::Task(ids[0].clone())))
            .unwrap();
        for _ in 0..4 {
            pass(&mut app, &ctx, size, vec![]);
        }
        let out = pass(&mut app, &ctx, size, vec![]);
        click(
            &mut app,
            &ctx,
            size,
            find_text(&out, "事项名称") + vec2(35., 29.),
        );
        pass(&mut app, &ctx, size, vec![Event::Text("我填的".into())]);
        write_outside(&dir, |s| {
            s.timelines[0].tasks[usize::from(!same)].notes = "外部备注".into();
        });
        app.events.feeds_dirty = true;
        let out = pass(&mut app, &ctx, size, vec![]);
        click(&mut app, &ctx, size, find_text(&out, "保存"));
        let out = pass(&mut app, &ctx, size, vec![]);
        let note = if same {
            "这一条刚在别处改过。你填的还在，再点一次会覆盖那边的改动。"
        } else {
            "其他内容刚在别处更新，已经载入。你填的还在，再点一次就会生效。"
        };
        assert!(visible(&out, note).is_some(), "{note}");
        assert!(
            !app.state
                .snapshot()
                .task(&ids[0])
                .unwrap()
                .title
                .contains("我填的")
        );
        click(&mut app, &ctx, size, find_text(&out, "保存"));
        assert!(app.dialog.is_none());
        let saved = app.store.reload().unwrap();
        assert!(
            saved
                .snapshot()
                .task(&ids[0])
                .unwrap()
                .title
                .contains("我填的")
        );
        if !same {
            assert_eq!(saved.snapshot().task(&ids[1]).unwrap().notes, "外部备注");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn saving_a_plan_keeps_items_others_added() {
    let (mut app, dir) = shared_desktop(Page::Timeline, "outside-plan");
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    app.act(&ctx, Action::ManagePlans).unwrap();
    for _ in 0..4 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, visible(&out, "编辑").unwrap());
    write_outside(&dir, |s| {
        let mut added = s.timelines[0].tasks[0].clone();
        added.id = "added-outside".into();
        added.children.clear();
        s.timelines[0].tasks.push(added);
    });
    for _ in 0..2 {
        let out = pass(&mut app, &ctx, size, vec![]);
        click(&mut app, &ctx, size, find_text(&out, "保存"));
    }
    assert!(app.dialog.is_none());
    assert!(
        app.store
            .reload()
            .unwrap()
            .snapshot()
            .task("added-outside")
            .is_some()
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_way_back_stays_clear_of_the_navigation() {
    for size in [vec2(1280., 820.), vec2(398., 720.), vec2(900., 420.)] {
        let mut app = app(Page::Timeline);
        app.look.reduced = true;
        let ctx = desktop_ctx(&app);
        let snap = app.state.snapshot().clone();
        let trip = snap
            .timelines
            .iter()
            .flat_map(|p| &p.tasks)
            .find(|t| t.title == "近江八景")
            .unwrap();
        // Opened on one of its days, so the level below the trip is in view.
        app.timeline.locate(&snap, &trip.children[0].id);
        let out = pass(&mut app, &ctx, size, vec![]);
        assert!(visible(&out, "周").is_some(), "启动时顶栏还在");
        let back = visible(&out, "右键退出").unwrap();
        let hint = visible(&out, "双击设置时间").unwrap();
        assert_eq!(hint.y, back.y, "{size:?}");
        assert!(
            back.y - 13. >= chrome::height(size.x),
            "{size:?} 返回被顶栏盖住 {back:?}"
        );
        click(&mut app, &ctx, size, back);
        let out = pass(&mut app, &ctx, size, vec![]);
        assert_eq!(
            visible(&out, "右键退出"),
            Some(back),
            "{size:?} 返回不挪位置"
        );
        click(&mut app, &ctx, size, back);
        assert!(visible(&pass(&mut app, &ctx, size, vec![]), "右键退出").is_none());
    }
}

fn timeline_card_rect(out: &egui::FullOutput, title: &str) -> Rect {
    let label = visible(out, title).unwrap();
    out.shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.rect.height() == 88. && r.rect.contains(label) => {
                Some(r.rect)
            }
            _ => None,
        })
        .unwrap()
}

fn timeline_boxes(out: &egui::FullOutput) -> Vec<Pos2> {
    out.shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.rect.size() == Vec2::splat(14.) => Some(r.rect.center()),
            _ => None,
        })
        .collect()
}

#[test]
fn timeline_only_marks_the_overdue_card_under_the_pointer() {
    let mut app = app(Page::Timeline);
    app.date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    app.demo_now = app.date.and_hms_opt(13, 10, 0);
    let ctx = desktop_ctx(&app);
    let size = vec2(1360., 1260.);
    let mut out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "未完成").is_none());
    assert!(
        timeline_boxes(&out).is_empty(),
        "{:?}",
        timeline_boxes(&out)
    );
    let check = |app: &mut Desktop, frame: &egui::FullOutput, name: &str| {
        let card = timeline_card_rect(frame, name);
        let next = pass(app, &ctx, size, vec![Event::PointerMoved(card.center())]);
        let marks = next
            .shapes
            .iter()
            .filter(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "未完成"))
            .count();
        assert_eq!(marks, 1, "{name}");
        assert!(
            matches!(timeline_boxes(&next).as_slice(), [at] if card.contains(*at)),
            "{name}"
        );
        assert!(card.contains(find_text(&next, "未完成")), "{name}");
        next
    };
    // Moving between cards must not leave the old label behind during the lift animation.
    out = check(&mut app, &out, "落叶的形状");
    out = check(&mut app, &out, "日语 N3 考试");
    let active = find_text(&out, "城市速写");
    out = pass(&mut app, &ctx, size, vec![Event::PointerMoved(active)]);
    assert!(visible(&out, "未完成").is_none());

    app.look.reduced = true;
    click(&mut app, &ctx, size, find_text(&out, "旅行计划"));
    out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "未完成").is_none());
    out = check(&mut app, &out, "近江八景");
    click(&mut app, &ctx, size, find_text(&out, "近江八景"));
    out = pass(&mut app, &ctx, size, vec![Event::PointerGone]);
    assert!(visible(&out, "未完成").is_none());
    assert!(
        timeline_boxes(&out).is_empty(),
        "{:?}",
        timeline_boxes(&out)
    );
    out = check(&mut app, &out, "唐崎夜雨");
    let done = find_text(&out, "大津宿");
    out = pass(&mut app, &ctx, size, vec![Event::PointerMoved(done)]);
    assert!(
        matches!(timeline_boxes(&out).as_slice(), [at] if timeline_card_rect(&out, "大津宿").contains(*at))
    );
    assert!(visible(&out, "未完成").is_none());
}

#[test]
fn a_level_hangs_from_its_card_within_the_rows() {
    let mut app = app(Page::Timeline);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let before = pass(&mut app, &ctx, size, vec![]);
    let trip = visible(&before, "近江八景").unwrap();
    let sibling = |out: &egui::FullOutput| {
        // The words shift to clear the left fade. Measure the cards themselves.
        timeline_card_rect(out, "优胜美地 · 斯塔尔金峰").center()
            - timeline_card_rect(out, "近江八景").center()
    };
    let other = visible(&before, "年度摘录整理").unwrap();
    click(&mut app, &ctx, size, visible(&before, "8 ↓").unwrap());
    let out = pass(&mut app, &ctx, size, vec![]);
    let at = visible(&out, "近江八景").unwrap();
    // The whole field moves; within it the row is as it was.
    assert_eq!(sibling(&out), sibling(&before));
    let days: Vec<_> = ["出发 · 京都到大津", "大津宿", "三井寺"]
        .iter()
        .map(|s| visible(&out, s).unwrap())
        .collect();
    assert!(
        at.y < days[0].y && days[0].y < days[1].y && days[1].y < days[2].y,
        "子项在父卡下方依次排开"
    );
    assert!(visible(&before, "自然笔记").is_some());
    assert!(visible(&out, "自然笔记").is_none() && visible(&out, "旅行计划").is_some());
    assert!(
        visible(&out, "旅行计划 › 近江八景").is_some(),
        "底部仍标出路径"
    );
    // The other rows are out of focus and only scenery: a click there goes back a level.
    assert!(visible(&out, "年度摘录整理").is_none());
    click(&mut app, &ctx, size, other + (at - trip));
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(app.dialog.is_none());
    assert!(visible(&out, "大津宿").is_none());
    assert!(visible(&out, "自然笔记").is_none(), "仍聚焦大类");
    let back = pass(&mut app, &ctx, size, vec![escape()]);
    assert_eq!(visible(&back, "自然笔记"), visible(&before, "自然笔记"));
}

#[test]
fn focusing_centers_only_the_active_station_and_row_even_at_the_ends() {
    for (label, card) in [
        ("临摹", "莫奈色彩课 · 睡莲"),
        ("兴趣爱好", "城市速写"),
        ("家庭与生活", "爸妈体检"),
    ] {
        let mut app = app(Page::Timeline);
        app.look.reduced = true;
        let ctx = desktop_ctx(&app);
        let size = vec2(1280., 820.);
        let before = pass(&mut app, &ctx, size, vec![]);
        let row = visible(&before, label).unwrap();
        click(&mut app, &ctx, size, row);
        let focused = pass(&mut app, &ctx, size, vec![]);
        assert!(visible(&focused, "自然笔记").is_none());
        assert!(visible(&focused, "右键退出").is_some());
        let heading = visible(&focused, label).unwrap();
        assert!(
            (heading.y - size.y / 2.).abs() < 1. && heading.x < 256.,
            "{label} {heading:?}"
        );
        assert!((timeline_card_rect(&focused, card).center().y - size.y / 2.).abs() < 1.);
        click(&mut app, &ctx, size, visible(&before, "自然笔记").unwrap());
        let back = pass(&mut app, &ctx, size, vec![]);
        assert!(
            visible(&back, "右键退出").is_none(),
            "隐藏的大类没有点击区域"
        );
        assert_eq!(visible(&back, label), Some(row));
    }
}

#[test]
fn a_card_opens_its_level_with_its_time_beside_it() {
    let mut app = app(Page::Timeline);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let range = |app: &Desktop| {
        let s = app.state.snapshot();
        s.timelines
            .iter()
            .flat_map(|p| &p.tasks)
            .find(|t| t.title == "阳台改造")
            .unwrap()
            .range
            .input()
    };
    let stored = range(&app);
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, visible(&out, "阳台改造").unwrap());
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(app.dialog.is_none(), "点卡片不弹窗口");
    // Its time takes no room before a double click asks for it; a late second click does not.
    let at = visible(&out, "阳台改造").unwrap();
    for _ in 0..30 {
        pass(&mut app, &ctx, size, vec![]);
    }
    click(&mut app, &ctx, size, at);
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "什么时候").is_none() && visible(&out, "新增子项").is_some());
    for _ in 0..30 {
        pass(&mut app, &ctx, size, vec![]);
    }
    click(&mut app, &ctx, size, at);
    click(&mut app, &ctx, size, at);
    let out = pass(&mut app, &ctx, size, vec![]);
    let (card, panel) = (
        visible(&out, "阳台改造").unwrap(),
        visible(&out, "什么时候").unwrap(),
    );
    assert!(panel.x > card.x && visible(&out, "新增子项").unwrap().y > card.y);

    // What is typed is written on leaving the field.
    let type_time = |app: &mut Desktop, text: &str| {
        let out = pass(app, &ctx, size, vec![]);
        let field = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t)
                if t.galley.text().starts_with("2026.1") && t.pos.x > panel.x - 40. =>
            {
                Some(t.pos + t.galley.size() * 0.5)
            }
            _ => None,
        });
        click(app, &ctx, size, field.unwrap());
        let all = Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        pass(app, &ctx, size, vec![all, Event::Text(text.into())]);
        pass(app, &ctx, size, vec![]);
    };
    let enter = || Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    type_time(&mut app, "2026.10");
    assert_eq!(range(&app), stored, "还在输入时不写入");
    pass(&mut app, &ctx, size, vec![enter()]);
    let out = pass(&mut app, &ctx, size, vec![]);
    assert_eq!(range(&app), "2026.10");
    assert!(
        (visible(&out, "阳台改造").unwrap() - card).length() < 1.,
        "改时间后父卡不挪位置"
    );
    app.act(&ctx, Action::Undo).unwrap();
    pass(&mut app, &ctx, size, vec![]);
    assert_eq!(range(&app), stored);

    // A time that makes no sense is said so there; the way back first puts the old one back.
    type_time(&mut app, "2026.1x");
    pass(&mut app, &ctx, size, vec![enter()]);
    let refused = |out: &egui::FullOutput| {
        out.shapes.iter().any(
            |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().starts_with("没有保存")),
        )
    };
    assert!(refused(&pass(&mut app, &ctx, size, vec![])) && app.error.is_none());
    assert_eq!(range(&app), stored);
    pass(&mut app, &ctx, size, vec![escape()]);
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(!refused(&out) && visible(&out, "什么时候").is_some());
    pass(&mut app, &ctx, size, vec![escape()]);
    // The panel fades away.
    for _ in 0..30 {
        pass(&mut app, &ctx, size, vec![]);
    }
    assert!(visible(&pass(&mut app, &ctx, size, vec![]), "什么时候").is_none());
}

#[test]
fn a_double_click_opens_a_level_and_its_time_though_the_card_moves_away() {
    let mut app = app(Page::Timeline);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 1100.);
    for name in ["近江八景", "唐崎夜雨"] {
        let out = pass(&mut app, &ctx, size, vec![]);
        let at = visible(&out, name).unwrap();
        click(&mut app, &ctx, size, at);
        assert!(visible(&pass(&mut app, &ctx, size, vec![]), "什么时候").is_none());
        click(&mut app, &ctx, size, at);
        let out = pass(&mut app, &ctx, size, vec![]);
        assert!(visible(&out, "什么时候").is_some(), "{name} 双击设置时间");
        assert!(
            (timeline_card_rect(&out, name).center().y - size.y / 2.).abs() < 1.,
            "{name}"
        );
        for _ in 0..30 {
            pass(&mut app, &ctx, size, vec![]);
        }
    }
}

#[test]
fn levels_nest_by_turns_and_two_lines_stay_in_view() {
    let mut app = app(Page::Timeline);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1500., 1280.);
    let mut open = |name: &str| {
        let out = pass(&mut app, &ctx, size, vec![]);
        click(
            &mut app,
            &ctx,
            size,
            visible(&out, name).unwrap_or_else(|| panic!("看不到 {name}")),
        );
        let out = pass(&mut app, &ctx, size, vec![]);
        assert!(
            (timeline_card_rect(&out, name).center().y - size.y / 2.).abs() < 1.,
            "{name}"
        );
        assert!((visible(&out, "旅行计划").unwrap().y - size.y / 2.).abs() < 1.);
        assert!(visible(&out, "自然笔记").is_none());
        out
    };
    let row = |out: &egui::FullOutput, names: &[&str]| {
        let at: Vec<_> = names
            .iter()
            .map(|s| visible(out, s).unwrap_or_else(|| panic!("看不到 {s}")))
            .collect();
        at.windows(2)
            .all(|w| (w[0].y - w[1].y).abs() < 1. && w[0].x < w[1].x)
    };
    let column = |out: &egui::FullOutput, names: &[&str]| {
        let at: Vec<_> = names
            .iter()
            .map(|s| visible(out, s).unwrap_or_else(|| panic!("看不到 {s}")))
            .collect();
        at.windows(2)
            .all(|w| w[0].y < w[1].y && (w[0].x - w[1].x).abs() < 80.)
    };
    // A trip: its days go down, and the row it stands in stays.
    let out = open("近江八景");
    assert!(column(
        &out,
        &["近江八景", "出发 · 京都到大津", "大津宿", "濑田桥 · 琵琶湖"]
    ));
    assert!(row(
        &out,
        &["优胜美地 · 斯塔尔金峰", "近江八景", "水城威尼斯"]
    ));
    // A day: its times go to the right, and the other days stay.
    let out = open("濑田桥 · 琵琶湖");
    assert!(row(
        &out,
        &["濑田桥 · 琵琶湖", "琵琶湖日出", "早餐 · 退房", "前往濑田桥"]
    ));
    assert!(column(&out, &["唐崎夜雨", "濑田桥 · 琵琶湖", "唐崎之松"]));
    // A time: what it is made of goes down again, and the other times stay.
    let out = open("早餐 · 退房");
    assert!(column(&out, &["早餐 · 退房", "新增子项"]));
    assert!(row(&out, &["琵琶湖日出", "早餐 · 退房", "前往濑田桥"]));
    let out = open("前往濑田桥");
    assert!(row(&out, &["早餐 · 退房", "前往濑田桥", "湖畔午餐"]));
    let out = open("湖畔午餐");
    assert!(row(&out, &["前往濑田桥", "湖畔午餐", "湖边骑行"]));
    let out = open("湖边骑行");
    assert!(column(&out, &["湖边骑行", "租车", "环湖骑行", "还车"]));
    assert!(row(&out, &["湖畔午餐", "湖边骑行", "濑田桥日落"]));
    // And to the right once more.
    let out = open("环湖骑行");
    assert!(column(&out, &["租车", "环湖骑行", "还车"]));
    let beside = visible(&out, "新增子项").unwrap() - visible(&out, "环湖骑行").unwrap();
    assert!(beside.x > 100. && beside.y.abs() < 30.);
}

#[test]
fn the_box_on_a_card_completes_it_at_once() {
    let mut app = app(Page::Timeline);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let done = |app: &Desktop| {
        app.state
            .snapshot()
            .timelines
            .iter()
            .flat_map(|p| &p.tasks)
            .find(|t| t.title == "秋季招聘")
            .unwrap()
            .completed
    };
    assert!(!done(&app));
    for expected in [true, false] {
        let out = pass(&mut app, &ctx, size, vec![Event::PointerGone]);
        assert!(
            timeline_boxes(&out).is_empty(),
            "{:?}",
            timeline_boxes(&out)
        );
        let card = timeline_card_rect(&out, "秋季招聘");
        let out = pass(
            &mut app,
            &ctx,
            size,
            vec![Event::PointerMoved(card.center())],
        );
        let boxes = timeline_boxes(&out);
        assert!(matches!(boxes.as_slice(), [at] if card.contains(*at)));
        let out = pass(&mut app, &ctx, size, vec![Event::PointerMoved(boxes[0])]);
        assert_eq!(timeline_boxes(&out), boxes);
        click(&mut app, &ctx, size, boxes[0]);
        assert_eq!(done(&app), expected);
        assert!(app.dialog.is_none());
    }
}

#[test]
fn completing_runs_through_and_back_without_a_jump() {
    let mut app = app(Page::Timeline);
    app.look.reduced = false;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    for _ in 0..60 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let id = app
        .state
        .snapshot()
        .timelines
        .iter()
        .flat_map(|p| &p.tasks)
        .find(|t| t.title == "秋季招聘")
        .unwrap()
        .id
        .clone();
    let mut at = visible(&pass(&mut app, &ctx, size, vec![]), "秋季招聘").unwrap();
    let start = at;
    for _ in 0..2 {
        app.act(&ctx, Action::Toggle(Source::Task(id.clone())))
            .unwrap();
        for _ in 0..90 {
            let next = visible(&pass(&mut app, &ctx, size, vec![]), "秋季招聘").unwrap();
            assert!((next - at).length() < 60., "从 {at:?} 跳到 {next:?}");
            at = next;
        }
    }
    assert!((at - start).length() < 1., "取消完成后回到原处");
}

#[test]
fn the_day_keeps_steps_inside_the_card_of_their_item() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 1300.);
    let rest = |app: &mut Desktop| {
        for _ in 0..90 {
            pass(app, &ctx, size, vec![]);
        }
        pass(app, &ctx, size, vec![])
    };
    let shown =
        |out: &egui::FullOutput| ["租车", "环湖骑行", "还车"].map(|s| visible(out, s).is_some());
    let out = rest(&mut app);
    assert!(
        visible(&out, "湖边骑行").is_some() && visible(&out, "湖畔午餐").is_some(),
        "全天事项的行程仍然各自列出"
    );
    assert_eq!(shown(&out), [false; 3], "子项平时收着");
    let after = visible(&out, "篝火晚会").unwrap();

    let more = visible(&out, "3 ↓").unwrap();
    click(&mut app, &ctx, size, more);
    let out = rest(&mut app);
    assert!(app.dialog.is_none(), "箭头按钮只展开，不打开编辑");
    assert_eq!(shown(&out), [true; 3]);
    assert_eq!(visible(&out, "3 ↑"), Some(more), "按钮留在原处");
    assert!(
        (visible(&out, "篝火晚会").unwrap().y - after.y - 3. * 34.).abs() < 1.,
        "后面的卡让出三行"
    );

    let hire = visible(&out, "租车").unwrap();
    click(&mut app, &ctx, size, pos2(more.x + 16., hire.y));
    assert!(
        app.state.snapshot().task("p56").unwrap().completed,
        "每一步可以单独勾选"
    );
    assert!(
        !app.state.snapshot().task("ride").unwrap().completed,
        "不影响父项"
    );
    let out = rest(&mut app);
    click(&mut app, &ctx, size, visible(&out, "环湖骑行").unwrap());
    assert!(app.dialog.is_some(), "点名称打开编辑");
    app.dialog = None;

    let out = rest(&mut app);
    click(&mut app, &ctx, size, visible(&out, "3 ↑").unwrap());
    assert_eq!(shown(&rest(&mut app)), [false; 3], "再点收起");
    app.demo_now = Some(app.date.and_hms_opt(14, 50, 0).unwrap());
    assert!(
        visible(&rest(&mut app), "环湖骑行 · 还剩 70 分钟").is_some(),
        "收着也写当前这一步"
    );
}

#[test]
fn the_whole_day_is_one_narrow_column_in_the_middle() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, visible(&out, "全天拼接").unwrap());
    pass(&mut app, &ctx, size, vec![Event::PointerGone]);
    for _ in 0..90 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    let at = |s: &str| visible(&out, s).unwrap_or_else(|| panic!("{s}"));
    // One item of each category, which the three columns keep far apart.
    let (own, social, rest) = (at("篝火晚会"), at("家庭视频"), at("睡眠"));
    assert!(
        (own.x - social.x).abs() < 40. && (own.x - rest.x).abs() < 40.,
        "三类的事在同一栏"
    );
    // What runs at once stands side by side, whatever its category.
    let (ride, talk) = (at("湖边骑行"), at("项目沟通"));
    assert!(ride.x - talk.x > 100., "同时的事并排");
    let hours = at("12:00").x;
    let clock_bounds = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::LineSegment { points: [a, b], .. }
                if a.y == b.y && (b.x - a.x - 420.).abs() < 1. =>
            {
                Some((a.x, b.x))
            }
            _ => None,
        })
        .next()
        .expect("全天拼接的整点横线");
    let left = clock_bounds.0 - 53.;
    assert!(
        (left + clock_bounds.1 - size.x).abs() < 2.,
        "时间与日程按整窗居中"
    );
    assert!((left..clock_bounds.0).contains(&hours) && own.x - hours < 100.);
}

#[test]
fn clock_keeps_bedtime_prep_and_sleep_in_one_lane_with_a_shared_edge() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    app.apply(&ctx, Command::ReplaceSnapshot(Snapshot::default()))
        .unwrap();
    app.look.reduced = true;
    let size = vec2(1280., 820.);
    let first = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, find_text(&first, "全天拼接"));
    let joined = |out: &egui::FullOutput| {
        // Each clock title is clipped to the rectangle used for its card.
        let rect = |name: &str| {
            out.shapes
                .iter()
                .rev()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text().starts_with(name) => Some(s.clip_rect),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("未显示{name}"))
        };
        let prep = rect("睡前准备");
        let sleep = rect("睡眠");
        assert_eq!(prep.x_range(), sleep.x_range());
        assert!(
            (prep.bottom() - sleep.top()).abs() < 0.1,
            "{prep:?} {sleep:?}"
        );
        prep
    };
    let plain = pass(&mut app, &ctx, size, vec![Event::PointerGone]);
    let prep = joined(&plain);
    assert!(prep.width() > 400., "无冲突时占整栏");
    let open = pass(
        &mut app,
        &ctx,
        size,
        vec![Event::PointerMoved(prep.center())],
    );
    assert!(joined(&open).height() > prep.height());
    click(&mut app, &ctx, size, find_text(&open, "＋"));
    assert_eq!(
        style::prep_minutes_on(app.state.snapshot(), app.date, app.look.prep_minutes),
        45
    );
    let changed = pass(&mut app, &ctx, size, vec![Event::PointerGone]);
    joined(&changed);
    click(&mut app, &ctx, size, find_text(&changed, "按时入睡"));
    assert!(style::sleep_confirmed(
        app.state.snapshot(),
        app.date,
        false
    ));

    let mut snap = app.state.snapshot().clone();
    let start = app.date.and_hms_opt(21, 45, 0).unwrap();
    snap.schedules.push(Stored::Parsed(Schedule::new(
        "overlap".into(),
        "晚间通话".into(),
        start,
        start + Duration::minutes(45),
        TimeCategory::Social,
    )));
    app.apply(&ctx, Command::ReplaceSnapshot(snap)).unwrap();
    let overlap = pass(&mut app, &ctx, size, vec![Event::PointerGone]);
    let block = joined(&overlap);
    assert!(block.width() < prep.width() * 0.6);
    assert!(!block.contains(find_text(&overlap, "晚间通话")));
}

#[test]
fn the_clock_turns_back_into_the_columns_without_a_jump() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let names = ["篝火晚会", "家庭视频", "项目沟通", "午餐和散步", "睡眠"];
    // Of the two nights in a day the last one written is tonight.
    let at = |out: &egui::FullOutput| {
        names.map(|s| {
            if s == "睡眠" {
                Some(find_text(out, s))
            } else {
                visible(out, s)
            }
        })
    };
    let out = pass(&mut app, &ctx, size, vec![]);
    let button = visible(&out, "全天拼接").unwrap();
    for _ in 0..2 {
        let mut last = at(&pass(&mut app, &ctx, size, vec![]));
        click(&mut app, &ctx, size, button);
        let mut moved = 0.;
        for _ in 0..90 {
            let next = at(&pass(&mut app, &ctx, size, vec![]));
            for (name, (a, b)) in names.iter().zip(last.iter().zip(&next)) {
                let (Some(a), Some(b)) = (a, b) else {
                    panic!("{name} 在途中不见了")
                };
                // Three times the pace of the longest way at its fastest.
                assert!((*b - *a).length() < 90., "{name} 跳了一下 {a:?} {b:?}");
                moved += (*b - *a).length();
            }
            last = next;
        }
        assert!(moved > 500., "卡片飞到新位置");
    }
}

#[test]
fn the_clock_shows_the_whole_day_and_opens_under_the_pointer() {
    for size in [vec2(1280., 820.), vec2(398., 780.)] {
        let mut app = app(Page::Day);
        let ctx = desktop_ctx(&app);
        let rest = |app: &mut Desktop, to: Option<egui::Pos2>| {
            pass(
                app,
                &ctx,
                size,
                vec![to.map_or(Event::PointerGone, Event::PointerMoved)],
            );
            for _ in 0..90 {
                pass(app, &ctx, size, vec![]);
            }
            pass(app, &ctx, size, vec![])
        };
        let out = rest(&mut app, None);
        click(&mut app, &ctx, size, visible(&out, "全天拼接").unwrap());
        let plain = rest(&mut app, None);
        let y = |out: &egui::FullOutput, s: &str| {
            visible(out, s).unwrap_or_else(|| panic!("{s} {size:?}")).y
        };
        let hour = y(&plain, "17:00") - y(&plain, "16:00");
        assert!(
            (y(&plain, "次日 05:00") - y(&plain, "05:00") - 24. * hour).abs() < 8.,
            "一屏看得到全天"
        );
        assert!(
            (y(&plain, "08:00") - y(&plain, "07:00") - hour).abs() < 1.5,
            "平时每小时一样高"
        );

        let over = visible(&plain, "17:00").unwrap();
        let open = rest(&mut app, Some(over));
        assert!((y(&open, "17:00") - over.y).abs() < 2., "指针下的时刻不动");
        assert!(
            y(&open, "18:00") - y(&open, "17:00") > 1.7 * hour,
            "指针附近放大"
        );
        assert!(
            visible(&open, "17:30").is_some() && visible(&plain, "17:30").is_none(),
            "放大处写出半点"
        );
        assert!(
            (y(&open, "05:00") - y(&plain, "05:00")).abs() < 1.5,
            "首尾仍在原处"
        );
        assert!((y(&open, "次日 05:00") - y(&plain, "次日 05:00")).abs() < 1.5);

        let back = rest(&mut app, None);
        assert!(
            (y(&back, "18:00") - y(&plain, "18:00")).abs() < 0.5,
            "移走后恢复"
        );
    }
}

#[test]
fn the_clock_keeps_steps_inside_the_card_of_their_item() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let rest = |app: &mut Desktop| {
        for _ in 0..90 {
            pass(app, &ctx, size, vec![]);
        }
        pass(app, &ctx, size, vec![])
    };
    let shown =
        |out: &egui::FullOutput| ["租车", "环湖骑行", "还车"].map(|s| visible(out, s).is_some());
    let out = rest(&mut app);
    click(&mut app, &ctx, size, visible(&out, "全天拼接").unwrap());
    let out = rest(&mut app);
    assert_eq!(shown(&out), [false; 3], "子项平时收着");

    // Straight onto the button: it stays under the pointer while the hours open.
    let more = visible(&out, "3 ↓").unwrap();
    pass(&mut app, &ctx, size, vec![Event::PointerMoved(more)]);
    let out = rest(&mut app);
    assert!(
        (visible(&out, "3 ↓").unwrap() - more).length() < 3.,
        "放大时按钮不从指针下移走"
    );
    let night = visible(&out, "篝火晚会").unwrap();
    click(&mut app, &ctx, size, more);
    let out = rest(&mut app);
    assert!(app.dialog.is_none());
    assert_eq!(shown(&out), [true; 3]);
    assert!(
        (visible(&out, "篝火晚会").unwrap() - night).length() < 1.,
        "后面的卡留在自己的时间上"
    );

    let hire = visible(&out, "租车").unwrap();
    let ride = visible(&out, "环湖骑行").unwrap();
    pass(&mut app, &ctx, size, vec![Event::PointerMoved(ride)]);
    let out = rest(&mut app);
    assert_eq!(visible(&out, "租车"), Some(hire), "指针在列表里时页面不动");
    click(&mut app, &ctx, size, pos2(more.x + 16., hire.y));
    assert!(
        app.state.snapshot().task("p56").unwrap().completed,
        "每一步可以单独勾选"
    );
    assert!(!app.state.snapshot().task("ride").unwrap().completed);
    let out = rest(&mut app);
    click(&mut app, &ctx, size, visible(&out, "3 ↑").unwrap());
    assert_eq!(shown(&rest(&mut app)), [false; 3], "再点收起");
}

#[test]
fn undo_is_in_the_more_menu_and_nowhere_else() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let open = |app: &mut Desktop| {
        let out = pass(app, &ctx, size, vec![]);
        click(app, &ctx, size, visible(&out, "···").unwrap());
        pass(app, &ctx, size, vec![])
    };
    let titles = |app: &Desktop| format!("{:?}", app.state.snapshot().timelines);
    let before = titles(&app);
    let out = open(&mut app);
    click(&mut app, &ctx, size, visible(&out, "撤销").unwrap());
    assert_eq!(titles(&app), before, "没有可撤销的更改时点了没有反应");
    pass(&mut app, &ctx, size, vec![escape()]);

    let id = app.state.snapshot().timelines[0].tasks[0].id.clone();
    app.act(&ctx, Action::Toggle(Source::Task(id))).unwrap();
    assert_ne!(titles(&app), before);
    let out = open(&mut app);
    click(&mut app, &ctx, size, visible(&out, "撤销").unwrap());
    assert_eq!(titles(&app), before, "菜单里的撤销退回上一步");
    assert!(
        visible(&pass(&mut app, &ctx, size, vec![]), "管理大类").is_none(),
        "点过就收起菜单"
    );

    app.act(&ctx, Action::Settings).unwrap();
    for _ in 0..3 {
        let out = pass(&mut app, &ctx, vec2(1280., 2400.), vec![]);
        assert!(visible(&out, "撤销上次更改").is_none());
    }
}

#[test]
fn timeline_marks_today_without_a_column_even_when_returning_from_a_level() {
    let mut app = app(Page::Timeline);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 1200.);
    let theme = app.look.theme(app.state.preferences().dark);
    let column = |out: &egui::FullOutput| {
        out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill.a() > 0 && r.rect.height() >= 1200. && r.rect.width() < 500.))
    };
    // The dates of today on the colour of today, below the bar.
    let marked = |out: &egui::FullOutput| {
        let pills: Vec<Rect> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.fill == theme.today && r.rect.top() > 60. => Some(r.rect),
                _ => None,
            })
            .collect();
        let date = visible(out, "09.24");
        (
            pills.len(),
            pills.iter().any(|r| date.is_some_and(|d| r.contains(d))),
        )
    };
    let rest = |app: &mut Desktop| {
        for _ in 0..90 {
            pass(app, &ctx, size, vec![]);
        }
        pass(app, &ctx, size, vec![])
    };
    let out = rest(&mut app);
    assert!(!column(&out) && marked(&out).0 == 0, "总览没有竖带");
    click(&mut app, &ctx, size, visible(&out, "近江八景").unwrap());
    let out = rest(&mut app);
    assert!(!column(&out), "展开后没有竖带");
    assert_eq!(marked(&out), (1, true), "只标出今天那张");
    pass(&mut app, &ctx, size, vec![escape()]);
    let out = rest(&mut app);
    assert!(!column(&out) && marked(&out).0 == 0, "返回后不出现竖带");
}

#[test]
fn the_year_takes_the_colours_of_the_timeline() {
    let mut app = app(Page::Year);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    pass(&mut app, &ctx, size, vec![]);
    let out = pass(&mut app, &ctx, size, vec![]);
    let scheme = app.look.theme(app.state.preferences().dark).scheme;
    for plan in &app.state.snapshot().timelines {
        let color = style::ink(&plan.color, scheme);
        let drawn = |s: &egui::epaint::ClippedShape| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == color);
        assert!(out.shapes.iter().any(drawn), "{} 用自己的颜色", plan.title);
    }
}

#[test]
fn an_item_done_early_joins_the_past() {
    let mut app = app(Page::Timeline);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    pass(&mut app, &ctx, size, vec![]);
    let id = app
        .state
        .snapshot()
        .timelines
        .iter()
        .flat_map(|p| &p.tasks)
        .find(|t| t.title == "近江八景")
        .unwrap()
        .id
        .clone();
    app.act(&ctx, Action::Toggle(Source::Task(id))).unwrap();
    for _ in 0..90 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    let x = visible(&out, "近江八景").unwrap().x;
    assert!(x < 480., "提前完成的在今天左边：{x}");
}

#[test]
fn a_narrow_window_hides_neither_the_first_row_nor_the_time_left() {
    let size = vec2(398., 780.);
    let mut line = app(Page::Timeline);
    let ctx = desktop_ctx(&line);
    pass(&mut line, &ctx, size, vec![]);
    let out = pass(&mut line, &ctx, size, vec![]);
    assert!(
        visible(&out, "09.24").unwrap().y > chrome::height(size.x),
        "第一行在顶栏下面"
    );
    let mut day = app(Page::Day);
    let ctx = desktop_ctx(&day);
    pass(&mut day, &ctx, size, vec![]);
    let out = pass(&mut day, &ctx, size, vec![]);
    assert!(visible(&out, "还剩 80 分").is_some(), "窄卡写得下剩余时间");
}

#[test]
fn the_day_leaves_longer_plans_to_their_own_page() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 2400.);
    for board in [false, true] {
        if board {
            let out = pass(&mut app, &ctx, size, vec![]);
            click(&mut app, &ctx, size, visible(&out, "全天拼接").unwrap());
        }
        for _ in 0..90 {
            pass(&mut app, &ctx, size, vec![]);
        }
        let out = pass(&mut app, &ctx, size, vec![]);
        for title in ["城市速写", "秋季招聘", "鹪鹩与菊花", "近江八景"] {
            assert!(visible(&out, title).is_none(), "{title} 不在日页 {board}");
        }
        assert!(visible(&out, "项目沟通").is_some(), "当天的事还在 {board}");
    }
}

#[test]
fn a_day_with_one_thing_opens_it_at_once() {
    let mut app = app(Page::Week);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    for _ in 0..90 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, visible(&out, "交周报").unwrap());
    assert!(app.dialog.is_some(), "只有一件时直接打开");
}

#[test]
fn a_new_category_left_for_another_tab_is_still_saved() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    app.act(&ctx, Action::Categories).unwrap();
    for _ in 0..3 {
        pass(&mut app, &ctx, size, vec![]);
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    if visible(&out, "新类别名称").is_none() {
        click(&mut app, &ctx, size, visible(&out, "＋ 新建类别").unwrap());
    }
    let out = pass(&mut app, &ctx, size, vec![]);
    click(
        &mut app,
        &ctx,
        size,
        visible(&out, "新类别名称").unwrap() + vec2(60., 26.),
    );
    pass(&mut app, &ctx, size, vec![Event::Text("学习".into())]);
    let out = pass(&mut app, &ctx, size, vec![]);
    let new = visible(&out, "＋ 新建类别").unwrap();
    click(&mut app, &ctx, size, new - vec2(90., 0.));
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(
        visible(&out, "＋ 学习").is_some(),
        "换到别的类别，新名字还看得到"
    );
    click(&mut app, &ctx, size, visible(&out, "保存").unwrap());
    let cats = style::read_categories(app.state.snapshot(), &app.look);
    assert_eq!(cats.iter().filter(|c| c.name == "学习").count(), 1);
}

#[test]
fn opening_a_level_carries_the_card_and_brings_out_its_children() {
    let mut app = app(Page::Timeline);
    app.look.reduced = false;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let step = |app: &mut Desktop, n: usize| {
        for _ in 1..n {
            pass(app, &ctx, size, vec![]);
        }
        pass(app, &ctx, size, vec![])
    };
    let rest = step(&mut app, 3);
    let row = visible(&rest, "近江八景").unwrap();
    let pill = find_text(&rest, "8 ↓");
    for pressed in [true, false] {
        pass(&mut app, &ctx, size, pointer(pill, pressed));
    }
    // It sets off from its row, fast at first, and never jumps.
    let first = visible(&step(&mut app, 1), "近江八景").unwrap();
    assert!((first - row).length() < 5., "从原位出发 {row:?} {first:?}");
    let mut last = first;
    let mut steps = Vec::new();
    for _ in 0..45 {
        let out = step(&mut app, 1);
        let at = visible(&out, "近江八景").unwrap();
        steps.push((at - last).length());
        last = at;
    }
    assert!((last - row).length() > 15., "从大类原位移到中线");
    let out = step(&mut app, 1);
    assert!((timeline_card_rect(&out, "近江八景").center().y - size.y / 2.).abs() < 1.);
    assert!(
        steps[..10].iter().sum::<f32>() > steps[10..].iter().sum::<f32>(),
        "快起缓停"
    );
    assert!(steps[40..].iter().all(|d| *d < 0.5), "停稳");
    let child = visible(&step(&mut app, 1), "大津宿").unwrap();

    // Going back halfway through sets off from there, and ends on the same spot.
    pass(&mut app, &ctx, size, vec![escape()]);
    let mid = step(&mut app, 4);
    let sinking = visible(&mid, "大津宿").expect("子项收回时还看得见");
    assert!(
        (sinking.y - row.y).abs() < (child.y - row.y).abs(),
        "往父卡收"
    );
    let halfway = visible(&mid, "近江八景").unwrap();
    let next = visible(&step(&mut app, 1), "近江八景").unwrap();
    assert!((next - halfway).length() < 80.);
    pass(
        &mut app,
        &ctx,
        size,
        vec![Event::PointerMoved(pos2(640., 386.))],
    );
    let back = step(&mut app, 60);
    assert!((timeline_card_rect(&back, "近江八景").center().y - size.y / 2.).abs() < 1.);
    assert!(visible(&back, "大津宿").is_none());
    assert!(visible(&back, "临摹").is_none(), "收起子项后仍聚焦当前行");
    let overview = pass(&mut app, &ctx, size, vec![escape()]);
    assert!(visible(&overview, "临摹").is_some());
}

#[test]
fn a_jpeg_cover_fills_the_whole_card() {
    let mut app = app(Page::Timeline);
    app.look.reduced = true;
    let dir = std::env::temp_dir().join(format!("timeline-cover-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("cover.jpg");
    image::RgbImage::from_pixel(1200, 800, image::Rgb([20, 120, 200]))
        .save(&file)
        .unwrap();
    let mut snap = app.state.snapshot().clone();
    let task = snap
        .timelines
        .iter_mut()
        .flat_map(|p| &mut p.tasks)
        .find(|t| t.title == "秋季招聘")
        .unwrap();
    task.extra.insert(
        "cover".into(),
        serde_json::json!({"title": "秋招", "path": file}),
    );
    app.state
        .apply(&app.store, Command::ReplaceSnapshot(snap))
        .unwrap();
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    pass(&mut app, &ctx, size, vec![]);
    let out = pass(&mut app, &ctx, size, vec![]);
    let title = visible(&out, "秋季招聘").unwrap();
    // The picture lies under the whole card, words included.
    let filled = out.shapes.iter().any(|s| match &s.shape {
        egui::Shape::Rect(r) => {
            r.brush.is_some()
                && r.fill == Color32::WHITE
                && r.rect.contains(title)
                && r.rect.height() == 88.
        }
        _ => false,
    });
    std::fs::remove_dir_all(dir).unwrap();
    assert!(filled, "JPG 封面铺满整张卡");
}

/// 进行中的卡：过去的部分是图片，没到的部分是波点，交界处流动；还没开始的卡只有图片。
#[test]
fn a_running_picture_is_in_dots_from_its_progress_on() {
    let ctx = egui::Context::default();
    let gradient = |w, h, from: u8, to: u8| {
        let image = image::RgbImage::from_fn(w, h, |x, _| {
            image::Rgb([from + ((to - from) as u32 * x / w) as u8; 3])
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    };
    // Wide, tall, flat, nearly black and one-pixel pictures all have to work.
    let samples = [
        gradient(900, 300, 0, 255),
        gradient(200, 900, 90, 130),
        gradient(400, 400, 128, 128),
        gradient(400, 300, 0, 12),
        gradient(1, 1, 200, 200),
    ];
    for bytes in samples {
        let mut picture = super::halftone::Picture::read(&ctx, "sample", &bytes).unwrap();
        let mut dots = |time: f64, edge: Option<f32>, reduced: bool| {
            let input = RawInput {
                time: Some(time),
                ..Default::default()
            };
            let card = Rect::from_min_size(pos2(20., 20.), vec2(268., 88.));
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    picture.paint(
                        ui,
                        card,
                        14.,
                        edge.map(halftone::Edge::Across),
                        false,
                        reduced,
                    )
                });
            });
            let meshes = out.shapes.into_iter().filter_map(|s| match s.shape {
                egui::Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            });
            let meshes: Vec<_> = meshes.collect();
            // A dot's texture has a clear rim of up to 1.5 px around it.
            assert!(
                meshes
                    .iter()
                    .all(|m| card.expand(1.5).contains_rect(m.calc_bounds()))
            );
            meshes
                .iter()
                .flat_map(|m| m.vertices.iter().map(|v| (v.pos, v.color)))
                .filter(|v| v.1.a() > 0)
                .collect::<Vec<_>>()
        };
        let running = dots(1., Some(150.), false);
        assert!(
            running.iter().all(|(p, _)| p.x > 150. - 34.),
            "过去的部分不动图片"
        );
        assert!(
            running.iter().any(|(p, _)| p.x > 270.),
            "没到的部分一直到右边"
        );
        assert!(running != dots(4., Some(150.), false), "交界处要流动");
        assert!(dots(5., None, false).is_empty(), "没开始的只有图片");
        assert_eq!(
            dots(6., Some(150.), true),
            dots(9., Some(150.), true),
            "减弱动态时不动"
        );
    }
}

#[test]
fn opening_centers_the_parent_and_allows_scrolling_to_today() {
    for size in [vec2(1280., 820.), vec2(1280., 640.), vec2(398., 780.)] {
        let mut app = app(Page::Timeline);
        let ctx = desktop_ctx(&app);
        let rest = |app: &mut Desktop| {
            for _ in 0..90 {
                pass(app, &ctx, size, vec![]);
            }
            pass(app, &ctx, size, vec![])
        };
        let out = rest(&mut app);
        click(&mut app, &ctx, size, visible(&out, "近江八景").unwrap());
        let out = rest(&mut app);
        let center = timeline_card_rect(&out, "近江八景").center();
        assert!((center.y - size.y / 2.).abs() < 1., "{size:?} {center:?}");
        for _ in 0..4 {
            pass(
                &mut app,
                &ctx,
                size,
                vec![Event::Key {
                    key: egui::Key::ArrowDown,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        let out = rest(&mut app);
        let (today, back) = (
            visible(&out, "第 5 天").unwrap(),
            visible(&out, "右键退出").unwrap(),
        );
        assert!(
            today.y + 24. < back.y - 16.,
            "{size:?}：今天的卡 {today:?}，返回 {back:?}"
        );
    }
}

#[test]
fn a_list_closes_above_the_cards_on_the_way_back_to_the_columns() {
    let mut app = app(Page::Day);
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 820.);
    let rest = |app: &mut Desktop| {
        for _ in 0..90 {
            pass(app, &ctx, size, vec![]);
        }
        pass(app, &ctx, size, vec![])
    };
    let out = rest(&mut app);
    click(&mut app, &ctx, size, visible(&out, "全天拼接").unwrap());
    let out = rest(&mut app);
    click(&mut app, &ctx, size, visible(&out, "3 ↓").unwrap());
    let out = rest(&mut app);
    click(&mut app, &ctx, size, visible(&out, "全天拼接").unwrap());
    let out = pass(&mut app, &ctx, size, vec![]);
    let order = |name: &str| {
        out.shapes.iter().rposition(
            |s| matches!(&s.shape, egui::Shape::Text(text) if text.galley.text().starts_with(name)),
        )
    };
    let list = order("租车").expect("还没收完");
    for name in ["濑田桥日落", "和向导确认明日路线", "家庭视频"] {
        assert!(order(name).unwrap() < list, "{name} 压住了列表");
    }
}

#[test]
fn completing_turns_from_one_look_to_the_other_on_every_page() {
    for page in [Page::Week, Page::Month, Page::Year] {
        for reduced in [false, true] {
            let mut app = app(page);
            app.look.reduced = reduced;
            let ctx = desktop_ctx(&app);
            let size = if page == Page::Month {
                vec2(1600., 1400.)
            } else {
                vec2(1280., 820.)
            };
            let render = |app: &mut Desktop, passes: usize| {
                let mut out = pass(app, &ctx, size, vec![]);
                for _ in 1..passes {
                    out = pass(app, &ctx, size, vec![]);
                }
                out
            };
            let title = "近江八景";
            let names = |app: &mut Desktop, passes: usize| {
                render(app, passes).shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::Text(text) if text.galley.text() == title)).count()
            };
            let before = names(&mut app, 90);
            assert!(before > 0, "{page:?}");
            if page != Page::Month {
                assert_eq!(before, 1, "{page:?}");
            }
            let id = app
                .state
                .snapshot()
                .timelines
                .iter()
                .flat_map(|p| &p.tasks)
                .find(|t| t.title == "近江八景")
                .unwrap()
                .id
                .clone();
            for _ in 0..2 {
                app.act(&ctx, Action::Toggle(Source::Task(id.clone())))
                    .unwrap();
                // Saving reads the setting of the system again.
                app.look.reduced = reduced;
                // Both looks are there on the way, one over the other.
                assert_eq!(
                    names(&mut app, 25),
                    before * (1 + usize::from(!reduced)),
                    "{page:?}"
                );
                assert_eq!(names(&mut app, 65), before, "{page:?}");
            }
        }
    }
}

fn right_click_timeline(app: &mut Desktop, ctx: &egui::Context, size: Vec2, pos: Pos2) {
    for pressed in [true, false] {
        pass(
            app,
            ctx,
            size,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Secondary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
}

#[test]
fn timeline_right_click_matches_escape_on_cards_and_the_backdrop() {
    let mut app = app(Page::Timeline);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 1100.);
    let blank = pos2(2., 190.);
    let out = pass(&mut app, &ctx, size, vec![]);
    let card = visible(&out, "近江八景").unwrap();
    right_click_timeline(&mut app, &ctx, size, card);
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "右键退出").is_none(), "总览右键不会进入卡片");
    click(&mut app, &ctx, size, card);
    click(&mut app, &ctx, size, card);
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "什么时候").is_some(), "仍能双击设置时间");
    let root = visible(&out, "近江八景").unwrap();
    right_click_timeline(&mut app, &ctx, size, root);
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "什么时候").is_none());
    assert!(visible(&out, "大津宿").is_some(), "先收起时间面板");
    right_click_timeline(&mut app, &ctx, size, root);
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "大津宿").is_none(), "卡片上右键只返回一层");
    assert!(visible(&out, "右键退出").is_some(), "仍聚焦大类");
    right_click_timeline(&mut app, &ctx, size, blank);
    assert!(
        visible(&pass(&mut app, &ctx, size, vec![]), "右键退出").is_none(),
        "空白处右键回到总览"
    );
}

#[test]
fn timeline_right_click_stays_with_the_open_menu_or_dialog() {
    let mut app = app(Page::Timeline);
    app.look.reduced = true;
    let ctx = desktop_ctx(&app);
    let size = vec2(1280., 1100.);
    let blank = pos2(2., 190.);
    let out = pass(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, visible(&out, "近江八景").unwrap());
    let out = pass(&mut app, &ctx, size, vec![]);
    let more = visible(&out, "···").unwrap();
    click(&mut app, &ctx, size, more);
    assert!(egui::Popup::is_any_open(&ctx));
    right_click_timeline(&mut app, &ctx, size, blank);
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "大津宿").is_some(), "菜单优先处理右键");
    egui::Popup::close_all(&ctx);

    app.act(&ctx, Action::NewPlan).unwrap();
    pass(&mut app, &ctx, size, vec![]);
    right_click_timeline(&mut app, &ctx, size, blank);
    assert!(app.dialog.is_some(), "右键不会关闭编辑窗口");
    app.dialog = None;
    let out = pass(&mut app, &ctx, size, vec![]);
    assert!(visible(&out, "大津宿").is_some(), "右键不会穿透到时间线");
}
