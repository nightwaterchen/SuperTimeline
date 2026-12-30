use crate::model::{Grain, INKS, Range, Snapshot, Stored, clock, minute, month_end};
use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::HashSet;

pub const SNAPSHOT_VERSION: u32 = 6;

#[derive(Clone, Debug, Serialize)]
pub struct MigrationRepair {
    pub path: String,
    pub detail: String,
}

pub fn object(value: &mut Value) -> Result<&mut Map<String, Value>, String> {
    value
        .as_object_mut()
        .ok_or_else(|| "快照应是 JSON 对象".into())
}

pub fn read_json(bytes: &[u8]) -> Result<Value, String> {
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
        .map_err(|error| error.to_string())
}

pub fn integer(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| {
        let value = value.as_f64()?;
        (value >= i64::MIN as f64 && value < i64::MAX as f64).then(|| value.trunc() as i64)
    })
}

pub fn normalize_snapshot(
    mut value: Value,
    repairs: &mut Vec<MigrationRepair>,
) -> Result<(Snapshot, Option<u32>), String> {
    let data = object(&mut value)?;
    const ARRAYS: [&str; 4] = ["schedules", "timelines", "fixedItems", "timelineImports"];
    if !data.contains_key("version") && !ARRAYS.iter().any(|key| data.contains_key(*key)) {
        return Err("未找到快照版本或日程、时间线、固定事项等快照字段".into());
    }
    let version = data.get("version").and_then(integer);
    if version.is_some_and(|version| version > SNAPSHOT_VERSION.into()) {
        return Err(format!("不支持更新版本的快照 v{}", version.unwrap()));
    }
    let version = version.and_then(|version| u32::try_from(version).ok());
    if version != Some(SNAPSHOT_VERSION) {
        repair(repairs, "version", "转换为 v6 快照");
    }
    data.insert("version".into(), SNAPSHOT_VERSION.into());
    for key in ARRAYS {
        let items = array(data, key)?;
        match key {
            "schedules" => {
                repair_record_ids(items, key, "legacy-schedule", repairs);
                normalize_schedule_dates(items, repairs);
            }
            "fixedItems" => repair_record_ids(items, key, "legacy-fixed", repairs),
            "timelines" => normalize_plans(items, repairs)?,
            _ => {}
        }
    }
    let snapshot = Snapshot::decode(&value.to_string())?;
    report_opaque(&snapshot.schedules, "schedules", repairs);
    report_opaque(&snapshot.fixed_items, "fixedItems", repairs);
    report_opaque(&snapshot.timeline_imports, "timelineImports", repairs);
    Ok((snapshot, version))
}

fn normalize_schedule_dates(items: &mut [Value], repairs: &mut Vec<MigrationRepair>) {
    for (index, value) in items.iter_mut().enumerate() {
        let Some(item) = value.as_object_mut() else {
            continue;
        };
        for key in ["start", "end", "recurrenceStart", "recurrenceEnd"] {
            let Some(text) = item.get(key).and_then(Value::as_str) else {
                continue;
            };
            if text.parse::<NaiveDateTime>().is_ok() {
                continue;
            }
            if let Some(time) = legacy_datetime(text) {
                // The legacy DateTime parser exposes offset timestamps in UTC
                // and leaves date-only and local values in their original day.
                item.insert(
                    key.into(),
                    time.format("%Y-%m-%dT%H:%M:%S%.f").to_string().into(),
                );
                repair(
                    repairs,
                    &format!("schedules[{index}].{key}"),
                    "转换旧时刻格式",
                );
            }
        }
    }
}

fn report_opaque<T>(items: &[Stored<T>], key: &str, repairs: &mut Vec<MigrationRepair>) {
    for (index, item) in items.iter().enumerate() {
        if let Stored::Opaque(_) = item {
            repair(
                repairs,
                &format!("{key}[{index}]"),
                "记录无法解释，保留原值供恢复，暂不参与业务查询",
            );
        }
    }
}

fn normalize_plans(plans: &mut [Value], repairs: &mut Vec<MigrationRepair>) -> Result<(), String> {
    let mut plan_ids = HashSet::new();
    let mut task_ids = HashSet::new();
    let mut order: Vec<_> = (0..plans.len()).collect();
    order.sort_by_key(|index| plans[*index].get("position").and_then(integer).unwrap_or(0));
    for (position, index) in order.into_iter().enumerate() {
        let plan_number = position + 1;
        let path = format!("timelines[{index}]");
        let plan = plans[index]
            .as_object_mut()
            .ok_or_else(|| format!("{path} 应为大类对象"))?;
        ensure_id(
            plan,
            &mut plan_ids,
            format!("legacy-plan-{plan_number}"),
            &path,
            repairs,
        );
        string_field(plan, "title", "导入的时间线", &path, repairs);
        let category = match plan.get("category").and_then(Value::as_str) {
            Some("social") => "social",
            Some("rest") => "rest",
            _ => "self",
        };
        plan.insert("category".into(), category.into());
        if !valid_color(plan.get("color")) {
            let color = match category {
                "social" => "green",
                "rest" => "sky",
                _ => "coral",
            };
            plan.insert("color".into(), color.into());
            repair(
                repairs,
                &format!("{path}.color"),
                format!("按类别使用 {color}"),
            );
        }
        plan.insert("position".into(), position.into());
        let mut tasks = TaskNormalizer {
            plan_number,
            serial: 0,
            ids: &mut task_ids,
            repairs,
        };
        tasks.normalize(array(plan, "tasks")?, &format!("{path}.tasks"), true)?;
    }
    Ok(())
}

struct TaskNormalizer<'a> {
    plan_number: usize,
    serial: usize,
    ids: &'a mut HashSet<String>,
    repairs: &'a mut Vec<MigrationRepair>,
}

impl TaskNormalizer<'_> {
    fn normalize(&mut self, tasks: &mut [Value], path: &str, root: bool) -> Result<(), String> {
        for (index, value) in tasks.iter_mut().enumerate() {
            let path = format!("{path}[{index}]");
            let task = value
                .as_object_mut()
                .ok_or_else(|| format!("{path} 应为事项对象"))?;
            self.serial += 1;
            ensure_id(
                task,
                self.ids,
                format!("legacy-{}-{}", self.plan_number, self.serial),
                &path,
                self.repairs,
            );
            string_field(task, "title", "未命名任务", &path, self.repairs);
            string_field(task, "notes", "", &path, self.repairs);

            let mut range = if task.contains_key("grain") {
                if !task.get("completed").is_some_and(Value::is_boolean) {
                    task.insert("completed".into(), false.into());
                }
                read_range(task)
            } else {
                let range = legacy_range(task);
                let completed = task.get("progress").and_then(Value::as_f64).unwrap_or(0.) >= 1.;
                task.insert("completed".into(), completed.into());
                task.remove("kind");
                task.remove("date");
                repair(self.repairs, &path, "旧节点或时间段转换为当前日期粒度");
                range
            };
            if root && range.grain == Grain::Time {
                range = date_range(Grain::Day, range.start.unwrap(), range.start.unwrap());
                repair(self.repairs, &path, "一级事项的时刻转换为单日");
            } else if task
                .get("grain")
                .and_then(Value::as_str)
                .is_some_and(|grain| {
                    grain != "none" && range.grain == Grain::None
                        || grain == "time" && range.grain != Grain::Time
                })
            {
                repair(self.repairs, &path, "按可解析的日期和时刻修复事项粒度");
            }
            if !valid_color(task.get("color")) && task.remove("color").is_some_and(|v| !v.is_null())
            {
                repair(self.repairs, &format!("{path}.color"), "使用继承颜色");
            }
            for key in ["grain", "start", "end", "startTime", "endTime", "viaWeek"] {
                task.remove(key);
            }
            let canonical = serde_json::to_value(range).map_err(|error| error.to_string())?;
            task.extend(canonical.as_object().unwrap().clone());
            self.normalize(array(task, "children")?, &format!("{path}.children"), false)?;
        }
        Ok(())
    }
}

fn read_range(task: &Map<String, Value>) -> Range {
    let Some(start) = task
        .get("start")
        .and_then(Value::as_str)
        .and_then(calendar_date)
    else {
        return Range::default();
    };
    let end = task
        .get("end")
        .and_then(Value::as_str)
        .and_then(calendar_date)
        .filter(|end| *end >= start);
    match task.get("grain").and_then(Value::as_str) {
        Some("year") => date_range(
            Grain::Year,
            NaiveDate::from_ymd_opt(start.year(), 1, 1).unwrap(),
            NaiveDate::from_ymd_opt(start.year(), 12, 31).unwrap(),
        ),
        Some("month") => date_range(Grain::Month, start, end.unwrap_or_else(|| month_end(start))),
        Some("day") => Range {
            via_week: task
                .get("viaWeek")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            ..date_range(Grain::Day, start, end.unwrap_or(start))
        },
        Some("time") => {
            let Some(first) = read_minute(task.get("startTime")).filter(|minute| *minute < 1440)
            else {
                return date_range(Grain::Day, start, start);
            };
            Range {
                start_time: Some(clock(first)),
                end_time: read_minute(task.get("endTime"))
                    .filter(|minute| *minute > first)
                    .map(clock),
                ..date_range(Grain::Time, start, start)
            }
        }
        _ => Range::default(),
    }
}

fn read_minute(value: Option<&Value>) -> Option<u32> {
    let text = value?.as_str()?.trim();
    let (hours, minutes) = text.split_once(':')?;
    ((1..=2).contains(&hours.len()) && minutes.len() == 2)
        .then(|| minute(text))
        .flatten()
}

fn legacy_range(task: &Map<String, Value>) -> Range {
    let date = task.get("date").and_then(Value::as_str);
    let Some(start) = date
        .or_else(|| task.get("start").and_then(Value::as_str))
        .and_then(legacy_datetime)
    else {
        return Range::default();
    };
    let end = task
        .get("end")
        .and_then(Value::as_str)
        .and_then(legacy_datetime);
    let period = match task.get("kind") {
        None | Some(Value::Null) => date.is_none() && end.is_some_and(|end| end > start),
        Some(kind) => kind.as_str() == Some("period"),
    };
    let last = if period {
        end.map(|end| end.date())
            .unwrap_or_else(|| start.date().succ_opt().unwrap_or(start.date()))
    } else {
        start.date()
    };
    date_range(Grain::Day, start.date(), last.max(start.date()))
}

fn date_range(grain: Grain, start: NaiveDate, end: NaiveDate) -> Range {
    Range {
        grain,
        start: Some(start),
        end: Some(end),
        ..Range::default()
    }
}

fn calendar_date(text: &str) -> Option<NaiveDate> {
    let text = text.trim();
    let date = text.get(..10)?;
    if !matches!(text.as_bytes().get(10), None | Some(b'T' | b' '))
        || date.as_bytes().get(4) != Some(&b'-')
        || date.as_bytes().get(7) != Some(&b'-')
    {
        return None;
    }
    let date = NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    (1..=9999).contains(&date.year()).then_some(date)
}

fn legacy_datetime(text: &str) -> Option<NaiveDateTime> {
    let text = text.trim();
    let date = DateTime::parse_from_rfc3339(text)
        .map(|stamp| stamp.naive_utc())
        .ok()
        .or_else(|| {
            ["%Y-%m-%dT%H:%M:%S%.f%z", "%Y-%m-%d %H:%M:%S%.f%z"]
                .iter()
                .find_map(|format| {
                    DateTime::parse_from_str(text, format)
                        .ok()
                        .map(|stamp| stamp.naive_utc())
                })
        })
        .or_else(|| {
            [
                "%Y-%m-%dT%H:%M:%S%.f",
                "%Y-%m-%d %H:%M:%S%.f",
                "%Y-%m-%dT%H:%M",
                "%Y-%m-%d %H:%M",
            ]
            .iter()
            .find_map(|format| NaiveDateTime::parse_from_str(text, format).ok())
        })
        .or_else(|| {
            ["%Y-%m-%d", "%Y%m%d"].iter().find_map(|format| {
                NaiveDate::parse_from_str(text, format)
                    .ok()?
                    .and_hms_opt(0, 0, 0)
            })
        })?;
    (1..=9999).contains(&date.year()).then_some(date)
}

fn valid_color(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_str)
        .is_some_and(|color| INKS.iter().any(|ink| ink.0 == color))
}

fn string_field(
    item: &mut Map<String, Value>,
    key: &str,
    default: &str,
    path: &str,
    repairs: &mut Vec<MigrationRepair>,
) {
    if item.get(key).is_some_and(Value::is_string) {
        return;
    }
    if let Some(previous) = item.insert(key.into(), default.into()) {
        repair(
            repairs,
            &format!("{path}.{key}"),
            format!("{} 转为文本默认值", previous),
        );
    }
}

fn repair_record_ids(
    items: &mut [Value],
    key: &str,
    prefix: &str,
    repairs: &mut Vec<MigrationRepair>,
) {
    let mut ids = HashSet::new();
    for (index, value) in items.iter_mut().enumerate() {
        if let Some(item) = value.as_object_mut() {
            ensure_id(
                item,
                &mut ids,
                format!("{prefix}-{}", index + 1),
                &format!("{key}[{index}]"),
                repairs,
            );
        }
    }
}

fn ensure_id(
    item: &mut Map<String, Value>,
    ids: &mut HashSet<String>,
    base: String,
    path: &str,
    repairs: &mut Vec<MigrationRepair>,
) {
    let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
    if !id.is_empty() && ids.insert(id.to_owned()) {
        return;
    }
    let mut id = base.clone();
    let mut suffix = 2;
    while !ids.insert(id.clone()) {
        id = format!("{base}-{suffix}");
        suffix += 1;
    }
    repair(
        repairs,
        &format!("{path}.id"),
        format!("空值或重复 ID 改为 {id}"),
    );
    item.insert("id".into(), id.into());
}

fn array<'a>(item: &'a mut Map<String, Value>, key: &str) -> Result<&'a mut Vec<Value>, String> {
    let value = item.entry(key).or_insert_with(|| Value::Array(Vec::new()));
    if value.is_null() {
        *value = Value::Array(Vec::new());
    }
    value
        .as_array_mut()
        .ok_or_else(|| format!("{key} 应为数组"))
}

pub fn repair(repairs: &mut Vec<MigrationRepair>, path: &str, detail: impl Into<String>) {
    repairs.push(MigrationRepair {
        path: path.into(),
        detail: detail.into(),
    });
}
