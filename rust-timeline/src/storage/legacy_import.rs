use super::compat::{normalize_snapshot, read_json};
use crate::domain::planner::{Schedule, ScheduleSpan, ScheduleTimePrecision, TimeCategory};
use crate::model::{Grain, Plan, Range, Snapshot, Stored, Task};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LegacyImportCounts {
    pub schedules: usize,
    pub timelines: usize,
}

/// Compatibility entry point for the former text and JSON planner import formats.
pub fn decode_legacy_import(bytes: &[u8]) -> Result<Snapshot, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "旧格式导入文件必须使用 UTF-8")?;
    let text = text.trim_start_matches('\u{feff}');
    let trimmed = text.trim_start();
    let first_line = trimmed.lines().next().unwrap_or_default().trim();
    let snapshot = if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && !looks_like_section(first_line)
    {
        let value =
            read_json(text.as_bytes()).map_err(|error| format!("旧 JSON 解析失败：{error}"))?;
        decode_json(value)?
    } else {
        decode_text(text)?
    };
    if snapshot.schedules.is_empty() && snapshot.timelines.is_empty() {
        return Err("文件中没有可导入的数据".into());
    }
    Ok(snapshot)
}

/// Appends fresh local identities to a candidate snapshot. The caller persists
/// that candidate via the application's normal transaction boundary.
pub fn append_legacy_import(
    target: &mut Snapshot,
    imported: Snapshot,
    stamp_micros: i64,
) -> LegacyImportCounts {
    let mut schedule_ids: HashSet<String> = target
        .schedules
        .iter()
        .filter_map(|record| match record {
            Stored::Parsed(item) => Some(item.id.clone()),
            Stored::Opaque(raw) => raw.get("id").and_then(Value::as_str).map(str::to_owned),
        })
        .collect();
    let mut plan_ids: HashSet<String> = target
        .timelines
        .iter()
        .map(|plan| plan.id.clone())
        .collect();
    let mut task_ids = HashSet::new();
    for plan in &target.timelines {
        collect_task_ids(&plan.tasks, &mut task_ids);
    }
    let counts = LegacyImportCounts {
        schedules: imported.schedules.len(),
        timelines: imported.timelines.len(),
    };
    for (index, mut item) in imported.schedules.into_iter().enumerate() {
        let id = unique_id(
            &mut schedule_ids,
            format!("schedule-import-{stamp_micros}-{index}"),
        );
        match &mut item {
            Stored::Parsed(item) => item.id = id,
            Stored::Opaque(Value::Object(item)) => {
                item.insert("id".into(), id.into());
            }
            Stored::Opaque(_) => {}
        }
        target.schedules.push(item);
    }
    for (index, mut plan) in imported.timelines.into_iter().enumerate() {
        plan.id = unique_id(
            &mut plan_ids,
            format!("timeline-import-{stamp_micros}-{index}"),
        );
        plan.position = i32::try_from(target.timelines.len()).unwrap_or(i32::MAX);
        let mut serial = 0;
        renew_task_ids(&mut plan.tasks, &plan.id, &mut serial, &mut task_ids);
        target.timelines.push(plan);
    }
    counts
}

fn collect_task_ids(tasks: &[Task], ids: &mut HashSet<String>) {
    for task in tasks {
        ids.insert(task.id.clone());
        collect_task_ids(&task.children, ids);
    }
}

fn renew_task_ids(
    tasks: &mut [Task],
    plan_id: &str,
    serial: &mut usize,
    ids: &mut HashSet<String>,
) {
    for task in tasks {
        task.id = unique_id(ids, format!("{plan_id}-task-{serial}"));
        *serial += 1;
        renew_task_ids(&mut task.children, plan_id, serial, ids);
    }
}

fn unique_id(ids: &mut HashSet<String>, base: String) -> String {
    let mut id = base.clone();
    let mut suffix = 2;
    while !ids.insert(id.clone()) {
        id = format!("{base}-{suffix}");
        suffix += 1;
    }
    id
}

fn decode_json(raw: Value) -> Result<Snapshot, String> {
    let (schedules, mut plans) = match raw {
        Value::Array(items) => (Vec::new(), objects(items)),
        Value::Object(mut object)
            if object.get("timelines").is_some_and(Value::is_array)
                || object.get("schedules").is_some_and(Value::is_array) =>
        {
            let schedules = match object.remove("schedules") {
                Some(Value::Array(items)) => objects(items),
                _ => Vec::new(),
            };
            let plans = match object.remove("timelines") {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Array(items)) => objects(items),
                _ => return Err("时间线文件格式不正确".into()),
            };
            (schedules, plans)
        }
        Value::Object(object) => (Vec::new(), vec![Value::Object(object)]),
        _ => return Err("时间线文件格式不正确".into()),
    };
    plans.retain(|plan| {
        !plan
            .get("title")
            .and_then(Value::as_str)
            .is_some_and(|title| title.trim().is_empty())
    });
    // Legacy append uses file order regardless of stored plan positions.
    for (index, plan) in plans.iter_mut().enumerate() {
        plan["position"] = index.into();
    }
    let snapshot = json!({"version": 6, "timelines": plans, "schedules": schedules});
    normalize_snapshot(snapshot, &mut Vec::new()).map(|(snapshot, _)| snapshot)
}

fn objects(items: Vec<Value>) -> Vec<Value> {
    items.into_iter().filter(Value::is_object).collect()
}

fn looks_like_section(line: &str) -> bool {
    let Some(name) = section_name(line) else {
        return false;
    };
    !name.is_empty()
        && name.chars().all(|character| {
            character.is_ascii_alphabetic() || ('\u{4e00}'..='\u{9fa5}').contains(&character)
        })
}

fn section_name(line: &str) -> Option<&str> {
    Some(line.strip_prefix('[')?.strip_suffix(']')?.trim())
}

enum Section {
    Schedule,
    Timeline,
    Task,
}

impl Section {
    fn read(raw: &str, line: usize) -> Result<Self, String> {
        match raw.to_ascii_lowercase().as_str() {
            "日程" | "日程表" | "schedule" | "schedules" => Ok(Self::Schedule),
            "时间线" | "时间线信息" | "timeline" | "timelines" | "plan" => {
                Ok(Self::Timeline)
            }
            "任务" | "tasks" | "task" => Ok(Self::Task),
            _ => Err(format!("第 {line} 行无法识别的分区：[{raw}]")),
        }
    }
}

struct TextPlan {
    category: TimeCategory,
    extra: BTreeMap<String, Value>,
    tasks: Vec<Task>,
}

impl Default for TextPlan {
    fn default() -> Self {
        Self {
            category: TimeCategory::default(),
            extra: BTreeMap::from([("description".into(), "".into())]),
            tasks: Vec::new(),
        }
    }
}

fn decode_text(text: &str) -> Result<Snapshot, String> {
    let mut plans = Vec::new();
    let mut snapshot = Snapshot::default();
    let mut section = Section::Schedule;
    for (line, raw) in text.lines().map(str::trim).enumerate() {
        let line = line + 1;
        if raw.is_empty() || raw.starts_with('#') || raw.starts_with("//") {
            continue;
        }
        if let Some(name) = section_name(raw) {
            section = Section::read(name, line)?;
            continue;
        }
        let cells = split_cells(raw);
        if matches!(cells[0], "标题" | "计划标题" | "任务标题" | "时间线标题") {
            continue;
        }
        match section {
            Section::Schedule => snapshot
                .schedules
                .push(Stored::Parsed(read_schedule(&cells, line)?)),
            Section::Timeline => read_plan(&mut plans, &cells, line)?,
            Section::Task => read_task(&mut plans, &cells, line)?,
        }
    }
    snapshot.timelines = plans
        .into_iter()
        .enumerate()
        .map(|(position, (title, plan))| Plan {
            id: String::new(),
            title,
            color: match plan.category {
                TimeCategory::SelfTime => "coral",
                TimeCategory::Social => "green",
                TimeCategory::Rest => "sky",
            }
            .into(),
            position: i32::try_from(position).unwrap_or(i32::MAX),
            category: plan.category.name().into(),
            tasks: plan.tasks,
            extra: plan.extra,
        })
        .collect();
    Ok(snapshot)
}

fn split_cells(raw: &str) -> Vec<&str> {
    if raw.contains('|') {
        raw.split('|').map(str::trim).collect()
    } else {
        raw.split('\t')
            .filter(|cell| !cell.is_empty())
            .map(str::trim)
            .collect()
    }
}

fn cells_with_limit<'a, const N: usize>(
    cells: &[&'a str],
    line: usize,
    section: &str,
) -> Result<[&'a str; N], String> {
    if cells.len() > N {
        return Err(format!(
            "第 {line} 行{section}的列数超过 {N} 列，请检查分隔符"
        ));
    }
    let mut output = [""; N];
    output[..cells.len()].copy_from_slice(cells);
    Ok(output)
}

fn read_schedule(cells: &[&str], line: usize) -> Result<Schedule, String> {
    let [
        title,
        start_raw,
        end_raw,
        category,
        repeat,
        until,
        notes,
        background,
    ] = cells_with_limit(cells, line, "日程")?;
    if title.is_empty() {
        return Err(format!("第 {line} 行日程缺少标题"));
    }
    let start = required_date(start_raw, line, "日程开始时间")?;
    let precision = if has_time(start_raw) || has_time(end_raw) {
        ScheduleTimePrecision::Minute
    } else {
        ScheduleTimePrecision::Hour
    };
    let end = if end_raw.is_empty() {
        add_duration(
            start,
            if has_time(start_raw) {
                Duration::hours(1)
            } else {
                Duration::days(1)
            },
            line,
        )?
    } else {
        required_date(end_raw, line, "日程结束时间")?
    };
    let end = if end > start {
        end
    } else {
        add_duration(start, Duration::hours(1), line)?
    };
    let mut item = Schedule::new(
        String::new(),
        title.into(),
        start,
        end,
        read_category(category, line)?,
    );
    item.time_precision = precision;
    item.notes = notes.into();
    item.background_image = (!background.is_empty()).then(|| background.into());
    let until = (!until.is_empty())
        .then(|| required_date(until, line, "重复结束日期"))
        .transpose()?;
    read_repeat(&mut item, repeat, line)?;
    if item.repeats {
        item.recurrence_start = start.date().and_hms_opt(0, 0, 0);
        item.recurrence_end = until;
    }
    Ok(item)
}

fn read_plan(
    plans: &mut Vec<(String, TextPlan)>,
    cells: &[&str],
    line: usize,
) -> Result<(), String> {
    let [title, category, description, background] = cells_with_limit(cells, line, "时间线信息")?;
    if title.is_empty() {
        return Err(format!("第 {line} 行时间线缺少计划标题"));
    }
    let plan = get_or_create_plan(plans, title);
    plan.category = if category.is_empty() {
        TimeCategory::SelfTime
    } else {
        read_category(category, line)?
    };
    plan.extra.insert("description".into(), description.into());
    if background.is_empty() {
        plan.extra.remove("backgroundImage");
    } else {
        plan.extra
            .insert("backgroundImage".into(), background.into());
    }
    Ok(())
}

fn read_task(
    plans: &mut Vec<(String, TextPlan)>,
    cells: &[&str],
    line: usize,
) -> Result<(), String> {
    let [
        plan_title,
        task_title,
        kind,
        start,
        end,
        progress,
        notes,
        background,
    ] = cells_with_limit(cells, line, "任务")?;
    if plan_title.is_empty() {
        return Err(format!("第 {line} 行任务缺少计划标题"));
    }
    if task_title.is_empty() {
        return Err(format!("第 {line} 行任务缺少任务标题"));
    }
    let start = required_date(start, line, "任务开始时间")?;
    let end = (!end.is_empty())
        .then(|| required_date(end, line, "任务结束时间"))
        .transpose()?;
    let period = match kind.to_ascii_lowercase().as_str() {
        "" => end.is_some(),
        "milestone" | "节点" | "里程碑" | "日期节点" => false,
        "period" | "时间段" | "期间" | "区间" => true,
        _ => {
            return Err(format!(
                "第 {line} 行的类型“{kind}”无法识别，请使用：节点 / 时间段"
            ));
        }
    };
    let end = if period {
        let end = match end {
            Some(end) => end,
            None => add_duration(start, Duration::days(1), line)?,
        };
        if end <= start {
            return Err(format!("第 {line} 行任务的结束时间必须晚于开始时间"));
        }
        end
    } else {
        start
    };
    let progress = read_progress(progress, line)?;
    let mut extra = BTreeMap::new();
    if progress > 0. {
        extra.insert("progress".into(), json!(progress));
    }
    if !background.is_empty() {
        extra.insert("backgroundImage".into(), background.into());
    }
    get_or_create_plan(plans, plan_title).tasks.push(Task {
        id: String::new(),
        title: task_title.into(),
        range: Range {
            grain: Grain::Day,
            start: Some(start.date()),
            end: Some(end.date()),
            ..Range::default()
        },
        completed: progress >= 1.,
        color: None,
        notes: notes.into(),
        children: Vec::new(),
        extra,
    });
    Ok(())
}

fn get_or_create_plan<'a>(plans: &'a mut Vec<(String, TextPlan)>, title: &str) -> &'a mut TextPlan {
    let index = plans
        .iter()
        .position(|(name, _)| name == title)
        .unwrap_or_else(|| {
            plans.push((title.into(), TextPlan::default()));
            plans.len() - 1
        });
    &mut plans[index].1
}

fn read_category(raw: &str, line: usize) -> Result<TimeCategory, String> {
    match raw.to_ascii_lowercase().as_str() {
        "self" | "自我" | "自我时间" => Ok(TimeCategory::SelfTime),
        "social" | "社会" | "社会时间" => Ok(TimeCategory::Social),
        "rest" | "休息" | "休息时间" => Ok(TimeCategory::Rest),
        _ => Err(format!(
            "第 {line} 行的类别“{raw}”无法识别，请使用：自我 / 社会 / 休息"
        )),
    }
}

fn read_repeat(item: &mut Schedule, raw: &str, line: usize) -> Result<(), String> {
    let weekday = item.start.weekday().number_from_monday();
    let error = || {
        format!(
            "第 {line} 行的重复方式“{raw}”无法识别，请使用：每天 / 每周 / 每周一…日 / 每月 / 每年"
        )
    };
    item.repeats = true;
    match raw.to_ascii_lowercase().as_str() {
        "" | "无" | "不重复" | "不" | "none" | "no" | "-" => item.repeats = false,
        "每天" | "每日" | "daily" | "day" => {}
        "每周" | "weekly" | "周" => {
            item.span = ScheduleSpan::Week;
            item.weekdays.push(weekday);
        }
        "每月" | "monthly" | "月" => {
            item.span = ScheduleSpan::Month;
            item.weekdays.push(weekday);
            item.month_weeks.push((item.start.day() - 1) / 7 + 1);
        }
        "每年" | "yearly" | "年" => {
            item.span = ScheduleSpan::Year;
            item.months.push(item.start.month());
        }
        pattern => {
            let days = pattern.strip_prefix("每周").ok_or_else(error)?;
            item.span = ScheduleSpan::Week;
            for char in days.chars() {
                item.weekdays.push(match char {
                    '一' => 1,
                    '二' => 2,
                    '三' => 3,
                    '四' => 4,
                    '五' => 5,
                    '六' => 6,
                    '日' | '天' => 7,
                    _ => return Err(error()),
                });
            }
            item.weekdays.sort_unstable();
            item.weekdays.dedup();
        }
    }
    Ok(())
}

fn read_progress(raw: &str, line: usize) -> Result<f64, String> {
    if raw.is_empty() {
        return Ok(0.);
    }
    let percent = raw.strip_suffix(['%', '％']);
    let progress: f64 =
        percent.unwrap_or(raw).trim().parse().map_err(|_| {
            format!("第 {line} 行的进度“{raw}”无法识别，请使用 0 到 1 的小数或百分比")
        })?;
    let progress = if percent.is_some() {
        progress / 100.
    } else {
        progress
    };
    Ok(if progress.is_nan() {
        1.
    } else {
        progress.clamp(0., 1.)
    })
}

fn required_date(raw: &str, line: usize, field: &str) -> Result<NaiveDateTime, String> {
    parse_date(raw).ok_or_else(|| {
        format!("第 {line} 行的{field}“{raw}”格式不正确，请使用 2026-08-03 或 2026-08-03 07:00")
    })
}

fn parse_date(raw: &str) -> Option<NaiveDateTime> {
    let text = raw.replace(['年', '月'], "-").replace('日', "");
    let (date, time) = text
        .split_once([' ', 'T'])
        .map_or((text.as_str(), None), |(date, time)| (date, Some(time)));
    let mut parts = date.split(['-', '/', '.']);
    let year = number(parts.next()?, 4, 4)?;
    let month = number(parts.next()?, 1, 2)?;
    let day = number(parts.next()?, 1, 2)?;
    if year == 0 || parts.next().is_some() {
        return None;
    }
    let date = NaiveDate::from_ymd_opt(year as i32, month, day)?;
    let start = date.and_hms_opt(0, 0, 0)?;
    let Some(time) = time else {
        return Some(start);
    };
    let mut parts = time.split(':');
    let hours = number(parts.next()?, 1, 2)?;
    let minutes = number(parts.next()?, 2, 2)?;
    let seconds = match parts.next() {
        Some(seconds) => number(seconds, 2, 2)?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    let time = start.checked_add_signed(Duration::seconds(i64::from(
        hours * 3600 + minutes * 60 + seconds,
    )))?;
    (time.date() == date).then_some(time)
}

fn number(text: &str, min: usize, max: usize) -> Option<u32> {
    if !(min..=max).contains(&text.len()) || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn has_time(raw: &str) -> bool {
    raw.contains(':')
}

fn add_duration(
    time: NaiveDateTime,
    duration: Duration,
    line: usize,
) -> Result<NaiveDateTime, String> {
    time.checked_add_signed(duration)
        .filter(|time| time.year() <= 9999)
        .ok_or_else(|| format!("第 {line} 行日期超出有效范围"))
}
