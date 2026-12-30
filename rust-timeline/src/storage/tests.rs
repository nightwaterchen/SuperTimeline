use super::*;
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let path = std::env::temp_dir().join(format!(
            "super-timeline-storage-{}-{}-{sequence}",
            std::process::id(),
            time.as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn open(&self) -> DirectoryRepository {
        DirectoryRepository::open(self.0.clone()).unwrap()
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        for file in fs::read_dir(&self.0).into_iter().flatten().flatten() {
            let _ = fs::remove_file(file.path());
        }
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn missing_workspace_and_preferences_round_trip() {
    let dir = TestDirectory::new();
    let repository = dir.open();
    assert!(repository.load().unwrap().is_none());

    let mut workspace = Workspace::default();
    workspace.preferences.dark = true;
    workspace.preferences.background_index = 6;
    workspace
        .preferences
        .extra
        .insert("future".into(), 20.into());
    repository.save(&workspace).unwrap();
    workspace.preferences.background_index = 8;
    repository.save(&workspace).unwrap();
    drop(repository);

    let workspace = dir.open().load().unwrap().unwrap();
    assert_eq!(workspace.snapshot.version, 6);
    assert!(workspace.preferences.dark);
    assert_eq!(workspace.preferences.background_index, 8);
    assert_eq!(workspace.preferences.extra["future"], 20);
}

#[test]
fn data_directory_has_one_writer_even_through_alias() {
    let dir = TestDirectory::new();
    let owner = dir.open();
    assert!(DirectoryRepository::open(dir.0.join(".")).is_err());
    drop(owner);
    assert!(DirectoryRepository::open(dir.0.clone()).is_ok());
}

#[test]
fn failed_replace_preserves_previous_workspace_and_removes_own_temp() {
    let dir = TestDirectory::new();
    let repository = dir.open();
    repository.save(&Workspace::default()).unwrap();
    let previous = fs::read(repository.path()).unwrap();
    let mut candidate = Workspace::default();
    candidate.preferences.dark = true;
    let result = repository.save_locked(&candidate, |temp, _| {
        assert!(
            Workspace::decode(&fs::read(temp).unwrap())
                .unwrap()
                .preferences
                .dark
        );
        Err(io::Error::other("injected replace failure"))
    });
    assert!(result.unwrap_err().contains("injected replace failure"));
    assert_eq!(fs::read(repository.path()).unwrap(), previous);
    assert!(!repository.load().unwrap().unwrap().preferences.dark);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
}

#[test]
fn stale_temp_does_not_hide_truncated_workspace() {
    let dir = TestDirectory::new();
    let repository = dir.open();
    let partial = br#"{"snapshot": {"version": 6"#;
    fs::write(repository.path(), partial).unwrap();
    let stale = repository.path().with_extension("pending-100-20");
    fs::write(&stale, serde_json::to_vec(&Workspace::default()).unwrap()).unwrap();
    assert!(repository.load().unwrap_err().contains("workspace.json"));
    assert_eq!(fs::read(repository.path()).unwrap(), partial);
    assert!(stale.exists());
}

#[cfg(windows)]
#[test]
fn windows_sharing_failure_preserves_existing_bytes() {
    use std::os::windows::fs::OpenOptionsExt;

    let dir = TestDirectory::new();
    let repository = dir.open();
    let mut workspace = Workspace::default();
    repository.save(&workspace).unwrap();
    let previous = fs::read(repository.path()).unwrap();
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    let reader = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(repository.path())
        .unwrap();
    workspace.preferences.dark = true;
    assert!(repository.save(&workspace).is_err());
    assert_eq!(fs::read(repository.path()).unwrap(), previous);
    drop(reader);
    repository.save(&workspace).unwrap();
    assert!(repository.load().unwrap().unwrap().preferences.dark);
}

#[test]
fn v4_fixture_converts_legacy_dates_colors_and_identifiers() {
    let dir = TestDirectory::new();
    let repository = dir.open();
    let source = dir.0.join("旧计划.json");
    let original = include_bytes!("../../test-fixtures/snapshot_v4.json");
    fs::write(&source, original).unwrap();

    let preview = repository.preview_migration(&source).unwrap();
    assert_eq!(preview.source_version, Some(4));
    assert_eq!(
        (
            preview.counts.schedules,
            preview.counts.fixed_items,
            preview.counts.plans
        ),
        (1, 1, 3)
    );
    assert!(!preview.preferences_found);
    assert!(
        preview
            .repairs
            .iter()
            .any(|repair| repair.path == "timelines[2].id")
    );
    assert!(!repository.path().exists());
    let workspace = repository.commit_migration(preview).unwrap();
    let plans = &workspace.snapshot.timelines;
    let games = &plans[0].tasks;
    assert_eq!(plans[0].color, "sky");
    assert_eq!(plans[1].color, "coral");
    assert_eq!(plans[2].color, "green");
    assert_eq!(plans[2].id, "legacy-plan-3");
    assert_eq!(games[1].range.start.unwrap().to_string(), "2026-03-01");
    assert_eq!(games[1].range.end.unwrap().to_string(), "2026-08-31");
    assert!(games[1].completed);
    assert_eq!(games[1].extra["backgroundImage"], "night.jpg");
    assert_eq!(games[2].id, "legacy-1-3");
    assert_eq!(games[2].range.label(), "11.19");
    assert_eq!(games[2].extra["progress"], json!(0.4));
    assert_eq!(games[3].id, "legacy-1-4");
    assert_eq!(
        workspace.snapshot.schedules[0].parsed().unwrap().title,
        "晨跑"
    );
    assert_eq!(
        workspace.snapshot.fixed_items[0].parsed().unwrap().name,
        "房租"
    );
    assert_eq!(fs::read(&source).unwrap(), original);
    let backup = workspace.migration.as_ref().unwrap().backup.clone();
    assert_eq!(fs::read(backup).unwrap(), original);
    assert_eq!(
        serde_json::to_value(&workspace).unwrap(),
        serde_json::to_value(repository.load().unwrap().unwrap()).unwrap()
    );
}

#[test]
fn old_schedule_dates_use_legacy_wall_fields_and_report_opaque_records() {
    let dir = TestDirectory::new();
    let repository = dir.open();
    let source = dir.0.join("old-schedules.json");
    let data = json!({"version": 4, "schedules": [
        {"id": "a", "start": "2024-02-29", "end": "2024-02-29 01:20", "recurrenceStart": "2024-02-29"},
        {"id": "b", "start": "2024-03-01T03:00:00+08:00", "end": "2024-03-01T04:00:00+08:00"},
        {"id": "c", "start": "broken", "futureField": true}
    ]});
    fs::write(&source, data.to_string()).unwrap();
    let preview = repository.preview_migration(&source).unwrap();
    assert!(
        preview
            .repairs
            .iter()
            .any(|repair| repair.path == "schedules[2]")
    );
    let workspace = repository.commit_migration(preview).unwrap();
    let schedules = &workspace.snapshot.schedules;
    assert_eq!(
        schedules[0].parsed().unwrap().start.to_string(),
        "2024-02-29 00:00:00"
    );
    assert_eq!(
        schedules[1].parsed().unwrap().start.to_string(),
        "2024-02-29 19:00:00"
    );
    assert_eq!(
        serde_json::to_value(&schedules[2]).unwrap(),
        data["schedules"][2]
    );
}

#[test]
fn prefixed_v5_bom_preserves_extra_fields_and_nested_ids() {
    let dir = TestDirectory::new();
    let repository = dir.open();
    let source = dir.0.join("SharedPreferences.json");
    let snapshot = json!({
        "version": 5,
        "someFutureRoot": {"object": [null, 1]},
        "timelines": [{
            "id": "plan", "title": "大类", "color": "green", "position": 17,
            "backgroundImage": "旧背景.jpg", "futurePlan": true,
            "tasks": [{
                "id": "task", "title": "长标题", "grain": "time",
                "start": "2024-02-29T13:08:00.000", "startTime": "13:08",
                "futureTask": {"a": "未知"}, "children": [{
                    "id": "task", "title": "子项", "grain": "time",
                    "start": "2024-02-29", "startTime": "23:30", "endTime": "24:00",
                    "importId": "import-1", "updatedAt": "2024-02-20T13:00:00.123+08:00"
                }]
            }]
        }]
    });
    let wrapped = json!({
        "flutter.super_timeline.snapshot.v1": snapshot.to_string(),
        "flutter.super_timeline.dark_mode.v1": true,
        "flutter.super_timeline.light_background.v1": 5,
        "flutter.super_timeline.dark_background.v1": 5,
        "dark": "未来偏好"
    });
    let mut bytes = b"\xef\xbb\xbf".to_vec();
    bytes.extend_from_slice(wrapped.to_string().as_bytes());
    fs::write(&source, &bytes).unwrap();
    let preview = repository.preview_migration(&source).unwrap();
    assert_eq!(preview.source_version, Some(5));
    assert_eq!(preview.counts.tasks, 2);
    assert!(preview.preferences_found);
    let workspace = repository.commit_migration(preview).unwrap();
    assert_eq!(workspace.preferences.background_index, 6);
    assert!(workspace.preferences.dark);
    assert_eq!(
        workspace.preferences.extra["legacyPreferences"]["dark"],
        "未来偏好"
    );
    let plan = &workspace.snapshot.timelines[0];
    let task = &plan.tasks[0];
    let child = &task.children[0];
    assert_eq!(plan.position, 0);
    assert_eq!(plan.extra["futurePlan"], true);
    assert_eq!(task.range.grain, crate::model::Grain::Day);
    assert_eq!(task.extra["futureTask"]["a"], "未知");
    assert_eq!(child.id, "legacy-1-2");
    assert_eq!(child.range.end_time.as_deref(), Some("24:00"));
    assert_eq!(child.extra["importId"], "import-1");
    assert_eq!(child.extra["updatedAt"], "2024-02-20T13:00:00.123+08:00");
    assert_eq!(
        workspace.snapshot.extra["someFutureRoot"],
        snapshot["someFutureRoot"]
    );
    assert_eq!(
        fs::read(workspace.migration.unwrap().backup).unwrap(),
        bytes
    );
}

#[test]
fn migration_is_idempotent_and_cannot_replace_edited_or_unrelated_targets() {
    let dir = TestDirectory::new();
    let repository = dir.open();
    let source = dir.0.join("timeline-v6.json");
    let original = include_bytes!("../../fixtures/d5-v6.json");
    fs::write(&source, original).unwrap();
    let mut workspace = repository
        .commit_migration(repository.preview_migration(&source).unwrap())
        .unwrap();
    workspace.preferences.dark = true;
    repository.save(&workspace).unwrap();
    let saved = fs::read(repository.path()).unwrap();
    let migrated_again = repository
        .commit_migration(repository.preview_migration(&source).unwrap())
        .unwrap();
    assert!(migrated_again.preferences.dark);
    assert_eq!(fs::read(repository.path()).unwrap(), saved);
    assert!(!dir.0.join("legacy-original-1.json").exists());

    fs::write(&source, br#"{"version":4,"timelines":[]}"#).unwrap();
    let preview = repository.preview_migration(&source).unwrap();
    assert!(
        repository
            .commit_migration(preview)
            .unwrap_err()
            .contains("已有数据")
    );
    assert_eq!(fs::read(repository.path()).unwrap(), saved);
    assert_eq!(
        fs::read(dir.0.join("legacy-original.json")).unwrap(),
        original
    );
}

#[test]
fn stale_migration_preview_and_invalid_sources_do_not_write() {
    let dir = TestDirectory::new();
    let repository = dir.open();
    let source = dir.0.join("old.json");
    fs::write(&source, b"{truncated").unwrap();
    assert!(repository.preview_migration(&source).is_err());
    fs::write(&source, br#"{"version":4,"timelines":[]}"#).unwrap();
    let preview = repository.preview_migration(&source).unwrap();
    fs::write(&source, br#"{"version":5,"timelines":[]}"#).unwrap();
    assert!(
        repository
            .commit_migration(preview)
            .unwrap_err()
            .contains("发生变化")
    );
    assert!(!repository.path().exists());
    assert!(!dir.0.join("legacy-original.json").exists());
}

#[test]
fn old_snapshot_reader_preserves_existing_forty_level_tree() {
    let dir = TestDirectory::new();
    let repository = dir.open();
    let source = dir.0.join("deep.json");
    let mut children = Vec::new();
    for id in (1..=40).rev() {
        children = vec![
            json!({"id": format!("task-{id}"), "title": "深层事项", "grain": "none", "children": children}),
        ];
    }
    let snapshot = json!({"version": 6, "timelines": [{"id": "plan", "title": "深层", "color": "blue", "tasks": children}]});
    fs::write(&source, snapshot.to_string()).unwrap();
    let preview = repository.preview_migration(&source).unwrap();
    assert_eq!(preview.counts.tasks, 40);
    repository.commit_migration(preview).unwrap();
    let workspace = repository.load().unwrap().unwrap();
    assert_eq!(
        workspace.snapshot.task("task-40").unwrap().title,
        "深层事项"
    );
}

#[test]
fn rest_day_preference_v2_uses_schema_3_and_keeps_regions_separate() {
    let dir = TestDirectory::new();
    let repository = dir.open();
    let source = dir.0.join("shared_preferences.json");
    let current = json!({
        "schemaVersion": 3, "regionMode": "manual", "manualRegionCode": "TW",
        "statutoryEnabled": false, "scheduleMode": "rotation",
        "weeklyRestWeekdays": [], "rotationAnchorDate": "2026-11-01",
        "rotationPattern": ["workday", "restDay"],
        "calendarRestDates": ["2026-11-12"], "futureRule": 5
    });
    let cache = json!({
        "2026": {"year": 2026, "regionCode": "CN", "fetchedAt": "2026-09-01T00:00:00Z", "workdayOverrides": ["2026-09-26"]},
        "foreign": {"year": 2026, "regionCode": "TW", "restDays": ["2026-10-10"], "futureCache": true}
    });
    let wrapped = json!({
        "super_timeline.snapshot.v1": "{\"version\":6,\"timelines\":[]}",
        "super_timeline.rest_day.settings.v2": current.to_string(),
        "super_timeline.rest_day.settings.v1": "{\"customRestWeekdays\":[2]}",
        "super_timeline.rest_day.cache.v1": cache.to_string()
    });
    fs::write(&source, wrapped.to_string()).unwrap();
    let preview = repository.preview_migration(&source).unwrap();
    let preferences = repository.commit_migration(preview).unwrap().preferences;
    assert_eq!(preferences.rest_day_settings.schema_version, 3);
    assert_eq!(
        preferences.rest_day_settings.manual_region_code.as_deref(),
        Some("TW")
    );
    assert_eq!(
        preferences.rest_day_settings.schedule_mode,
        crate::domain::rest_day::ScheduleMode::Rotation
    );
    assert!(
        preferences
            .rest_day_settings
            .weekly_rest_weekdays
            .is_empty()
    );
    assert_eq!(preferences.rest_day_settings.extra["futureRule"], 5);
    assert_eq!(
        preferences.holiday_cache["TW:2026"].extra["futureCache"],
        true
    );
    assert_eq!(
        preferences.holiday_cache["CN:2026"].fetched_at.as_deref(),
        Some("2026-09-01T00:00:00Z")
    );
    assert_eq!(
        preferences.holiday_cache["CN:2026"].workday_overrides.len(),
        1
    );
}

#[test]
fn legacy_rest_day_preference_migrates_weekends_overrides_and_bad_current_key() {
    let dir = TestDirectory::new();
    let repository = dir.open();
    let source = dir.0.join("shared_preferences.json");
    let legacy = json!({
        "statutoryEnabled": false, "customRestWeekdays": [3],
        "customRestDates": ["2026-11-12", "invalid"]
    });
    let wrapped = json!({
        "super_timeline.snapshot.v1": "{\"timelines\":[]}",
        "super_timeline.rest_day.settings.v2": "{invalid",
        "super_timeline.rest_day.settings.v1": legacy.to_string(),
        "super_timeline.dark_background.v1": 7
    });
    fs::write(&source, wrapped.to_string()).unwrap();
    let preview = repository.preview_migration(&source).unwrap();
    assert_eq!(preview.source_version, None);
    assert!(
        preview
            .repairs
            .iter()
            .any(|repair| repair.path == "super_timeline.rest_day.settings.v2")
    );
    let preferences = repository.commit_migration(preview).unwrap().preferences;
    assert_eq!(preferences.background_index, 5);
    let settings = preferences.rest_day_settings;
    assert_eq!(
        settings
            .weekly_rest_weekdays
            .into_iter()
            .collect::<Vec<_>>(),
        [3, 6, 7]
    );
    assert_eq!(settings.date_overrides.len(), 1);
    assert_eq!(
        settings.date_overrides[&"2026-11-12".parse().unwrap()],
        crate::domain::rest_day::RestDayType::RestDay
    );
}

#[test]
fn old_text_template_parses_schedule_repeats_and_plan_backgrounds() {
    let snapshot =
        decode_legacy_import(include_bytes!("../../../docs/import-export/template.txt")).unwrap();
    assert_eq!(snapshot.schedules.len(), 2);
    let schedule = snapshot.schedules[0].parsed().unwrap();
    assert_eq!(schedule.title, "Morning run");
    assert_eq!(schedule.background_image.as_deref(), Some("mist"));
    assert!(schedule.repeats);
    let weekly = snapshot.schedules[1].parsed().unwrap();
    assert_eq!(weekly.weekdays, [1]);
    assert_eq!(
        weekly.recurrence_end.unwrap().date().to_string(),
        "2026-12-31"
    );
    let plan = &snapshot.timelines[0];
    assert_eq!(plan.extra["backgroundImage"], "workspace.jpg");
    assert_eq!(plan.tasks[0].range.end.unwrap().to_string(), "2029-06-30");
    assert_eq!(plan.tasks[0].extra["progress"], 0.35);
    assert_eq!(plan.tasks[0].extra["backgroundImage"], "books.jpg");
}

#[test]
fn old_text_detects_sections_and_rejects_bad_rows_with_line_number() {
    let snapshot = decode_legacy_import(
        "[时间线]\n课题\t休息\t说明\n[任务]\n课题 | 里程碑 | 节点 | 2024年2月29日 | | 100％"
            .as_bytes(),
    )
    .unwrap();
    assert_eq!(snapshot.timelines[0].color, "sky");
    let task = &snapshot.timelines[0].tasks[0];
    assert!(task.completed);
    assert_eq!(task.range.start.unwrap().to_string(), "2024-02-29");
    let error = decode_legacy_import("# comment\n[日程]\n测试 | 2026-02-29 | | 自我".as_bytes())
        .unwrap_err();
    assert!(error.contains("第 3 行"));
    let error = decode_legacy_import("测试 | 2026-11-11 | | 自我 | 每周十".as_bytes()).unwrap_err();
    assert!(error.contains("第 1 行"));
    assert!(decode_legacy_import(b"\xff").is_err());
}

#[test]
fn old_json_append_preserves_source_order_and_gives_every_object_fresh_ids() {
    let source = json!({"schedules": [{"id": "old", "title": "早班", "start": "2026-09-01T08:00:00", "end": "2026-09-01T10:00:00"}], "timelines": [
        {"id": "old-plan", "title": "文件中的第一个", "position": 20, "tasks": [
            {"id": "old-task", "title": "祖先", "grain": "none", "children": [{"id": "old-child", "title": "后代", "grain": "none"}]}
        ]},
        {"id": "old-plan-2", "title": "文件中的第二个", "position": 2}
    ], "fixedItems": [{"id": "old-fixed", "name": "固定事项"}]});
    let snapshot = decode_legacy_import(source.to_string().as_bytes()).unwrap();
    let mut target = Snapshot::default();
    assert_eq!(
        append_legacy_import(&mut target, snapshot.clone(), 42),
        LegacyImportCounts {
            schedules: 1,
            timelines: 2
        }
    );
    append_legacy_import(&mut target, snapshot, 42);
    assert_eq!(
        target
            .timelines
            .iter()
            .map(|plan| plan.title.as_str())
            .collect::<Vec<_>>(),
        [
            "文件中的第一个",
            "文件中的第二个",
            "文件中的第一个",
            "文件中的第二个"
        ]
    );
    assert_eq!(target.timelines[0].id, "timeline-import-42-0");
    assert_eq!(target.timelines[2].id, "timeline-import-42-0-2");
    assert_eq!(
        target.timelines[0].tasks[0].children[0].id,
        "timeline-import-42-0-task-1"
    );
    assert_eq!(
        target.schedules[0].parsed().unwrap().id,
        "schedule-import-42-0"
    );
    assert_eq!(
        target.schedules[1].parsed().unwrap().id,
        "schedule-import-42-0-2"
    );
    assert!(target.fixed_items.is_empty());
    assert!(Snapshot::decode(&serde_json::to_string(&target).unwrap()).is_ok());
}
