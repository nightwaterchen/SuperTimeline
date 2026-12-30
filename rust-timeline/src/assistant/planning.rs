use crate::domain::planner::{midnight, overlaps, query_schedules, start_of_week};
use crate::domain::timeline_projection::{ProjectionLayer, project_range};
use crate::model::{
    Grain, Plan, Range, Snapshot, Stored, Task, ancestry, clock, find, find_mut, minute, month_end,
    remove,
};
use crate::storage::Preferences;
use chrono::{DateTime, Datelike, FixedOffset, Local, NaiveDate, NaiveDateTime, TimeDelta};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

const PLAN_META: &str = "assistantPlanning";
const SESSION_META: &str = "assistantSession";
const SESSION_DAY: &str = "assistantSessionDay";
const MAX_OPERATIONS: usize = 200;

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Planning {
    goal: String,
    constraints: Rules,
    history: Vec<Value>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Rules {
    max_sessions_per_week: Option<usize>,
    allowed_weekdays: Vec<u32>,
    preferred_weekdays: Vec<u32>,
    notes: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct PlanFields {
    name: Option<String>,
    goal: Option<String>,
    max_sessions_per_week: Option<usize>,
    allowed_weekdays: Option<Vec<u32>>,
    preferred_weekdays: Option<Vec<u32>>,
    rules: Option<Vec<String>>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Session {
    original: Option<Range>,
    locked: bool,
    completion: Option<Completion>,
    skipped_at: Option<String>,
    skip_reason: Option<String>,
    history: Vec<Value>,
}

#[derive(Deserialize, Serialize)]
struct Completion {
    recorded_at: String,
    actual_start: Option<NaiveDateTime>,
    actual_end: Option<NaiveDateTime>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    plan_id: Option<String>,
    new_plan: Option<PlanFields>,
    #[serde(default)]
    operations: Vec<Operation>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    AddStage {
        title: String,
        grain: Grain,
        start: Option<String>,
        end: Option<String>,
        parent_id: Option<String>,
        reference: Option<String>,
    },
    AddSession {
        title: String,
        start: String,
        end: String,
        parent_id: Option<String>,
    },
    Reschedule {
        task_id: String,
        start: String,
        end: String,
        parent_id: Option<String>,
    },
    Complete {
        task_id: String,
        actual_start: Option<String>,
        actual_end: Option<String>,
    },
    Skip {
        task_id: String,
        reason: Option<String>,
    },
    SetLocked {
        task_id: String,
        locked: bool,
    },
    UpdatePlan(PlanFields),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanQuery {
    plan_id: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProgressQuery {
    plan_id: String,
    from: Option<NaiveDate>,
    through: Option<NaiveDate>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FreeQuery {
    from: NaiveDate,
    through: NaiveDate,
    duration_minutes: u32,
    daily_start: Option<String>,
    daily_end: Option<String>,
    #[serde(default)]
    weekdays: Vec<u32>,
    limit: Option<usize>,
    plan_id: Option<String>,
    exclude_task_id: Option<String>,
}

fn decode<T: DeserializeOwned>(args: &Value) -> Result<T, String> {
    serde_json::from_value(args.clone()).map_err(|err| format!("工具参数无效：{err}"))
}

fn metadata<T: DeserializeOwned + Default>(
    extra: &BTreeMap<String, Value>,
    key: &str,
) -> Result<T, String> {
    extra
        .get(key)
        .map(|value| {
            serde_json::from_value(value.clone()).map_err(|err| format!("无法读取规划记录：{err}"))
        })
        .transpose()
        .map(Option::unwrap_or_default)
}

fn plan_index(snapshot: &Snapshot, id: &str) -> Result<usize, String> {
    snapshot
        .timelines
        .iter()
        .position(|plan| plan.id == id)
        .ok_or_else(|| format!("找不到计划「{id}」"))
}

fn plan_profile(plan: &Plan, planning: &Planning) -> Value {
    json!({
        "plan_id": plan.id, "name": plan.title,
        "goal": planning.goal, "constraints": planning.constraints,
    })
}

pub fn query(
    snapshot: &Snapshot,
    prefs: &Preferences,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    match name {
        "get_plan" => query_plan(snapshot, args, false),
        "get_progress" => progress(snapshot, decode(args)?),
        "find_free_slots" => free_slots(snapshot, prefs, decode(args)?),
        _ => Err(format!("未知的规划工具「{name}」")),
    }
}

pub(super) fn query_plan(
    snapshot: &Snapshot,
    args: &Value,
    include_sources: bool,
) -> Result<Value, String> {
    let args: PlanQuery = decode(args)?;
    let plan = match (args.plan_id, args.name) {
        (Some(id), None) => &snapshot.timelines[plan_index(snapshot, &id)?],
        (None, name) => {
            let matches: Vec<_> = snapshot
                .timelines
                .iter()
                .filter(|plan| name.as_ref().is_none_or(|name| plan.title == name.trim()))
                .collect();
            if name.is_none() || matches.len() != 1 {
                return Ok(json!({
                    "plans": matches.iter().map(|p| json!({"plan_id":p.id,"name":p.title})).collect::<Vec<_>>(),
                }));
            }
            matches[0]
        }
        _ => return Err("请提供计划 ID 或计划名称中的一项".into()),
    };
    let planning: Planning = metadata(&plan.extra, PLAN_META)?;
    let mut tasks = Vec::new();
    for (task, parent) in task_tree(&plan.tasks) {
        let session = metadata(&task.extra, SESSION_META)?;
        let mut detail = session_view(task, parent, &session);
        detail["history"] = json!(session.history);
        if include_sources {
            detail["notes"] = json!(task.notes);
            for key in ["source", "cover"] {
                if let Some(value) = task.extra.get(key) {
                    detail[key] = value.clone();
                }
            }
        }
        tasks.push(detail);
    }
    let mut result = plan_profile(plan, &planning);
    result["tasks"] = json!(tasks);
    result["history"] = json!(planning.history);
    Ok(result)
}

fn task_tree(tasks: &[Task]) -> Vec<(&Task, Option<&str>)> {
    let mut pending: Vec<_> = tasks.iter().rev().map(|task| (task, None)).collect();
    let mut visited = Vec::new();
    while let Some((task, parent)) = pending.pop() {
        visited.push((task, parent));
        pending.extend(
            task.children
                .iter()
                .rev()
                .map(|child| (child, Some(task.id.as_str()))),
        );
    }
    visited
}

fn is_session(task: &Task) -> bool {
    task.range.grain == Grain::Time
        && (task.children.is_empty() || task.extra.contains_key(SESSION_META))
}

fn is_skipped(task: &Task) -> bool {
    !task.completed
        && task
            .extra
            .get(SESSION_META)
            .is_some_and(|s| s["skipped_at"].is_string())
}

fn session_view(task: &Task, parent: Option<&str>, session: &Session) -> Value {
    let original = session.original.as_ref().unwrap_or(&task.range);
    let status = if task.completed {
        "completed"
    } else if session.skipped_at.is_some() {
        "skipped"
    } else {
        "unrecorded"
    };
    json!({
        "task_id": task.id, "title": task.title, "parent_id": parent,
        "original": original, "scheduled": task.range, "status": status,
        "rescheduled": original != &task.range || session.history.iter().any(|item| item["op"] == "reschedule"),
        "locked": session.locked,
        "completion": task.completed.then_some(session.completion.as_ref()).flatten(),
        "skipped_at": (status == "skipped").then_some(session.skipped_at.as_ref()).flatten(),
        "skip_reason": (status == "skipped").then_some(session.skip_reason.as_ref()).flatten(),
    })
}

fn progress(snapshot: &Snapshot, args: ProgressQuery) -> Result<Value, String> {
    validate_dates(args.from, args.through)?;
    let plan = &snapshot.timelines[plan_index(snapshot, &args.plan_id)?];
    let in_period = |date| {
        args.from.is_none_or(|first| first <= date) && args.through.is_none_or(|last| date <= last)
    };
    let mut sessions = Vec::new();
    let mut counts = BTreeMap::from([
        ("original_scheduled", 0),
        ("currently_scheduled", 0),
        ("completed", 0),
        ("skipped", 0),
        ("unrecorded", 0),
        ("rescheduled", 0),
    ]);
    for (task, parent) in task_tree(&plan.tasks)
        .into_iter()
        .filter(|(task, _)| is_session(task))
    {
        let session: Session = metadata(&task.extra, SESSION_META)?;
        let original = session
            .original
            .as_ref()
            .unwrap_or(&task.range)
            .start
            .is_some_and(in_period);
        let current = task.range.start.is_some_and(in_period);
        let actual = task.completed
            && session
                .completion
                .as_ref()
                .and_then(|completion| completion.actual_start)
                .is_some_and(|date| in_period(date.date()));
        if !original && !current && !actual {
            continue;
        }
        let mut detail = session_view(task, parent, &session);
        *counts.get_mut("original_scheduled").unwrap() += usize::from(original);
        *counts.get_mut("currently_scheduled").unwrap() += usize::from(current);
        *counts.get_mut(detail["status"].as_str().unwrap()).unwrap() += 1;
        *counts.get_mut("rescheduled").unwrap() += usize::from(detail["rescheduled"] == true);
        detail["history"] = json!(session.history);
        sessions.push(detail);
    }
    Ok(json!({
        "plan_id": plan.id, "from": args.from, "through": args.through,
        "counts": counts, "sessions": sessions,
    }))
}

fn validate_dates(from: Option<NaiveDate>, through: Option<NaiveDate>) -> Result<(), String> {
    if from
        .into_iter()
        .chain(through)
        .any(|date| !(1..=9999).contains(&date.year()))
        || from
            .zip(through)
            .is_some_and(|(from, through)| from > through)
    {
        return Err("日期范围无效".into());
    }
    Ok(())
}

fn validate_weekdays(days: &[u32]) -> Result<(), String> {
    if days.iter().any(|day| !(1..=7).contains(day)) {
        return Err("星期用 1 到 7 表示，周一为 1".into());
    }
    Ok(())
}

fn busy_intervals(
    snapshot: &Snapshot,
    prefs: &Preferences,
    from: NaiveDateTime,
    through: NaiveDateTime,
    exclude: &HashSet<&str>,
) -> Vec<(NaiveDateTime, NaiveDateTime)> {
    let locale = crate::platform::system_locale();
    let region = prefs.rest_day_settings.region_code(locale.as_deref());
    let mut busy: Vec<_> = query_schedules(
        snapshot.schedules.iter().filter_map(Stored::parsed),
        from,
        through,
        None,
        |date| {
            let cached = prefs
                .holiday_cache
                .get(&format!("{region}:{}", date.year()));
            prefs.rest_day_settings.is_rest_day(date, &region, cached)
        },
    )
    .into_iter()
    .map(|occurrence| (occurrence.start, occurrence.end))
    .collect();
    let mut excluded = exclude.clone();
    for plan in &snapshot.timelines {
        excluded.extend(
            task_tree(&plan.tasks)
                .into_iter()
                .filter(|(task, _)| is_skipped(task))
                .map(|(task, _)| task.id.as_str()),
        );
    }
    busy.extend(
        project_range(
            &snapshot.timelines,
            from,
            through,
            &[ProjectionLayer::Timed],
        )
        .into_iter()
        .filter(|item| item.start < item.end && !excluded.contains(item.link.task_id.as_str()))
        .map(|item| (item.start, item.end)),
    );
    busy.sort_unstable();
    busy
}

fn free_slots(snapshot: &Snapshot, prefs: &Preferences, args: FreeQuery) -> Result<Value, String> {
    validate_dates(Some(args.from), Some(args.through))?;
    if (args.through - args.from).num_days() >= 366 {
        return Err("一次最多查询 366 天的空档".into());
    }
    validate_weekdays(&args.weekdays)?;
    let start_minute =
        minute(args.daily_start.as_deref().unwrap_or("00:00")).ok_or("每天开始时刻无效")?;
    let end_minute =
        minute(args.daily_end.as_deref().unwrap_or("24:00")).ok_or("每天结束时刻无效")?;
    let limit = args.limit.unwrap_or(12);
    if end_minute <= start_minute
        || !(1..=1440).contains(&args.duration_minutes)
        || !(1..=200).contains(&limit)
    {
        return Err("请指定有效的每日时段、时长和候选数量".into());
    }
    let plan = args
        .plan_id
        .as_deref()
        .map(|id| plan_index(snapshot, id))
        .transpose()?
        .map(|index| &snapshot.timelines[index]);
    let planning: Planning = plan
        .map(|plan| metadata(&plan.extra, PLAN_META))
        .transpose()?
        .unwrap_or_default();
    let exclude: HashSet<_> = args.exclude_task_id.as_deref().into_iter().collect();
    let weekly = plan
        .map(|plan| weekly_counts(plan, &exclude))
        .unwrap_or_default();
    let bounds = busy_intervals(
        snapshot,
        prefs,
        midnight(args.from),
        at_minute(args.through, 1440),
        &exclude,
    );
    let duration = TimeDelta::minutes(i64::from(args.duration_minutes));
    let mut slots = Vec::new();
    for date in args
        .from
        .iter_days()
        .take_while(|date| *date <= args.through)
    {
        let weekday = date.weekday().number_from_monday();
        if (!args.weekdays.is_empty() && !args.weekdays.contains(&weekday))
            || (!planning.constraints.allowed_weekdays.is_empty()
                && !planning.constraints.allowed_weekdays.contains(&weekday))
            || planning
                .constraints
                .max_sessions_per_week
                .is_some_and(|max| {
                    weekly
                        .get(&start_of_week(date))
                        .copied()
                        .unwrap_or_default()
                        >= max
                })
        {
            continue;
        }
        let mut start = at_minute(date, start_minute);
        let end = at_minute(date, end_minute);
        let preferred = planning.constraints.preferred_weekdays.is_empty()
            || planning.constraints.preferred_weekdays.contains(&weekday);
        let mut record = |start: NaiveDateTime, end: NaiveDateTime| {
            let min = TimeDelta::minutes(1);
            let trimmed_start = midnight(start.date())
                + TimeDelta::minutes((start - midnight(start.date())).num_minutes());
            let start = if start == trimmed_start {
                start
            } else {
                trimmed_start + min
            };
            let end = midnight(end.date())
                + TimeDelta::minutes((end - midnight(end.date())).num_minutes());
            if start + duration <= end {
                slots.push((!preferred, start, end));
            }
        };
        for (busy_start, busy_end) in bounds.iter().copied() {
            if busy_end <= start {
                continue;
            }
            if busy_start >= end {
                break;
            }
            record(start, busy_start);
            start = start.max(busy_end);
            if start >= end {
                break;
            }
        }
        record(start, end);
    }
    slots.sort_unstable();
    let slots: Vec<_> = slots
        .into_iter()
        .take(limit)
        .map(|(_, start, end)| {
            json!({
                "start": local_text(start),
                "end": local_text(start + duration),
                "latest_start": local_text(end - duration),
                "free_until": local_text(end),
            })
        })
        .collect();
    let unmet: &[&str] = if slots.is_empty() {
        &["指定日期、时段及计划规则内没有足够长的连续空档"]
    } else {
        &[]
    };
    Ok(json!({"slots": slots, "unmet": unmet}))
}

fn weekly_counts(plan: &Plan, exclude: &HashSet<&str>) -> BTreeMap<NaiveDate, usize> {
    let mut counts = BTreeMap::new();
    for (task, _) in task_tree(&plan.tasks) {
        if is_session(task)
            && !is_skipped(task)
            && !exclude.contains(task.id.as_str())
            && let Some(date) = task.range.start
        {
            *counts.entry(start_of_week(date)).or_default() += 1;
        }
    }
    counts
}

fn at_minute(date: NaiveDate, minute: u32) -> NaiveDateTime {
    midnight(date) + TimeDelta::minutes(i64::from(minute))
}

fn local_text(value: NaiveDateTime) -> String {
    value.format("%Y-%m-%dT%H:%M").to_string()
}

fn local_time(value: &str) -> Result<NaiveDateTime, String> {
    let value = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M")
        .map_err(|_| "请使用 YYYY-MM-DDTHH:MM 格式的本地时间")?;
    validate_dates(Some(value.date()), None)?;
    Ok(value)
}

fn timed_range(start: &str, end: &str) -> Result<Range, String> {
    let (start, end) = (local_time(start)?, local_time(end)?);
    let date = start.date();
    if end <= start || end > at_minute(date, 1440) {
        return Err("场次结束必须晚于开始，且最晚可到次日 00:00".into());
    }
    Ok(Range {
        grain: Grain::Time,
        start: Some(date),
        end: Some(date),
        start_time: Some(clock((start - midnight(date)).num_minutes() as u32)),
        end_time: Some(clock((end - midnight(date)).num_minutes() as u32)),
        via_week: false,
    })
}

fn stage_range(grain: Grain, start: Option<String>, end: Option<String>) -> Result<Range, String> {
    let (suffix, pattern) = match grain {
        Grain::None if start.is_none() && end.is_none() => return Ok(Range::default()),
        Grain::None => return Err("待定阶段不能设置日期".into()),
        Grain::Year if end.is_none() => ("-01-01", "YYYY"),
        Grain::Year => return Err("年份阶段只需要起始年份".into()),
        Grain::Month => ("-01", "YYYY-MM"),
        Grain::Day => ("", "YYYY-MM-DD"),
        Grain::Time => return Err("请使用 add_session 新建时刻场次".into()),
    };
    let parse = |value: &str| {
        NaiveDate::parse_from_str(&format!("{value}{suffix}"), "%Y-%m-%d")
            .ok()
            .filter(|_| value.len() == pattern.len())
            .ok_or_else(|| format!("阶段日期应使用 {pattern} 格式"))
    };
    let first = parse(start.as_deref().ok_or("请填写阶段的起始日期")?)?;
    let last = end.as_deref().map(parse).transpose()?.unwrap_or(first);
    validate_dates(Some(first), Some(last))?;
    let last = if grain == Grain::Month {
        month_end(last)
    } else {
        last
    };
    Ok(Range {
        grain,
        start: Some(first),
        end: Some(last),
        ..Range::default()
    })
}

fn new_task(title: String, range: Range) -> Task {
    Task {
        id: Uuid::new_v4().to_string(),
        title,
        range,
        completed: false,
        color: None,
        notes: String::new(),
        children: Vec::new(),
        extra: BTreeMap::new(),
    }
}

fn plan_fields(plan: &mut Plan, state: &mut Planning, fields: PlanFields) -> Result<(), String> {
    if let Some(name) = fields.name {
        let name = name.trim();
        if name.is_empty() {
            return Err("请填写计划名称".into());
        }
        plan.title = name.into();
    }
    if let Some(goal) = fields.goal {
        state.goal = goal.trim().into();
    }
    if let Some(max) = fields.max_sessions_per_week {
        state.constraints.max_sessions_per_week = (max > 0).then_some(max);
    }
    if let Some(days) = fields.allowed_weekdays {
        validate_weekdays(&days)?;
        state.constraints.allowed_weekdays = days;
    }
    if let Some(days) = fields.preferred_weekdays {
        validate_weekdays(&days)?;
        state.constraints.preferred_weekdays = days;
    }
    if let Some(rules) = fields.rules {
        state.constraints.notes = rules;
    }
    Ok(())
}

pub fn propose(
    snapshot: &Snapshot,
    prefs: &Preferences,
    args: &Value,
) -> Result<(Snapshot, Value), String> {
    propose_at(snapshot, prefs, args, Local::now().fixed_offset())
}

fn propose_at(
    snapshot: &Snapshot,
    prefs: &Preferences,
    args: &Value,
    now: DateTime<FixedOffset>,
) -> Result<(Snapshot, Value), String> {
    let args: Proposal = decode(args)?;
    if args.operations.len() > MAX_OPERATIONS {
        return Err(format!("一次提案最多 {MAX_OPERATIONS} 项操作"));
    }
    let recorded = now.to_rfc3339();
    let mut proposed = snapshot.clone();
    let mut changes = Vec::new();
    let mut placed = HashSet::new();
    let mut references = BTreeMap::<String, String>::new();
    let (index, mut state) = match (args.plan_id, args.new_plan) {
        (Some(id), None) => {
            let index = plan_index(snapshot, &id)?;
            (
                index,
                metadata(&snapshot.timelines[index].extra, PLAN_META)?,
            )
        }
        (None, Some(fields)) if fields.name.is_some() => {
            let mut plan = Plan {
                id: Uuid::new_v4().to_string(),
                title: String::new(),
                color: "sky".into(),
                position: snapshot
                    .timelines
                    .iter()
                    .map(|plan| plan.position)
                    .max()
                    .unwrap_or(-1)
                    .saturating_add(1),
                category: "self".into(),
                tasks: Vec::new(),
                extra: BTreeMap::new(),
            };
            let mut state = Planning::default();
            plan_fields(&mut plan, &mut state, fields)?;
            let change = json!({"op": "create_plan", "recorded_at": recorded, "before": null, "after": plan_profile(&plan, &state)});
            state.history.push(change.clone());
            changes.push(change);
            let index = proposed.timelines.len();
            proposed.timelines.push(plan);
            (index, state)
        }
        _ => return Err("请指定一个现有计划，或填写新计划名称".into()),
    };
    for operation in args.operations {
        let resolve =
            |parent: Option<String>| parent.map(|id| references.get(&id).cloned().unwrap_or(id));
        match operation {
            Operation::UpdatePlan(fields) => {
                let plan = &mut proposed.timelines[index];
                let before = plan_profile(plan, &state);
                plan_fields(plan, &mut state, fields)?;
                let after = plan_profile(plan, &state);
                if before != after {
                    let change = json!({"op":"update_plan","recorded_at":recorded,"before":before,"after":after});
                    state.history.push(change.clone());
                    changes.push(change);
                }
            }
            Operation::AddStage {
                title,
                grain,
                start,
                end,
                parent_id,
                reference,
            } => {
                let parent = resolve(parent_id);
                if parent
                    .as_ref()
                    .is_some_and(|id| find(&proposed.timelines[index].tasks, id).is_none())
                {
                    return Err("该计划下找不到指定的阶段".into());
                }
                let task = new_task(title, stage_range(grain, start, end)?);
                let id = task.id.clone();
                if let Some(reference) = reference {
                    if reference.trim().is_empty()
                        || references.contains_key(&reference)
                        || proposed.task(&reference).is_some()
                    {
                        return Err("阶段引用必须是提案内唯一的名称".into());
                    }
                    references.insert(reference, id.clone());
                }
                proposed.save_task_at(index, parent.as_deref(), task, now)?;
                let task = find(&proposed.timelines[index].tasks, &id).unwrap();
                let change = json!({
                    "op":"add_stage","task_id":id,"recorded_at":recorded,"before":null,
                    "after":{"task_id":id,"title":task.title,"parent_id":parent,"scheduled":task.range},
                });
                state.history.push(change.clone());
                changes.push(change);
            }
            Operation::AddSession {
                title,
                start,
                end,
                parent_id,
            } => {
                let range = timed_range(&start, &end)?;
                let date = range.start.unwrap();
                let parent = resolve(parent_id);
                let parent = date_parent(&mut proposed, index, parent.as_deref(), date, now)?;
                let task = new_task(title, range.clone());
                let id = task.id.clone();
                proposed.save_task_at(index, Some(&parent), task, now)?;
                let task = find_mut(&mut proposed.timelines[index].tasks, &id).unwrap();
                let session = Session {
                    original: Some(range),
                    ..Session::default()
                };
                changes.push(record_change(
                    task,
                    Some(&parent),
                    session,
                    "add_session",
                    Value::Null,
                    &recorded,
                ));
                placed.insert(id);
            }
            operation => {
                let id = match &operation {
                    Operation::Reschedule { task_id, .. }
                    | Operation::Complete { task_id, .. }
                    | Operation::Skip { task_id, .. }
                    | Operation::SetLocked { task_id, .. } => task_id.clone(),
                    _ => unreachable!(),
                };
                let mut path = Vec::new();
                if !ancestry(&proposed.timelines[index].tasks, &id, &mut path) {
                    return Err(format!("该计划下找不到事项「{id}」"));
                }
                let original = path.last().unwrap();
                if !is_session(original) {
                    return Err(format!("「{}」不是时刻场次", original.title));
                }
                if original.completed {
                    return Err(format!("「{}」已完成", original.title));
                }
                let mut session: Session = metadata(&original.extra, SESSION_META)?;
                session
                    .original
                    .get_or_insert_with(|| original.range.clone());
                let mut parent = path.iter().rev().nth(1).map(|task| task.id.clone());
                let before = session_view(original, parent.as_deref(), &session);
                let op = match operation {
                    Operation::Reschedule {
                        start,
                        end,
                        parent_id,
                        ..
                    } => {
                        if session.locked {
                            return Err(format!("「{}」的安排已手动锁定", original.title));
                        }
                        if session.skipped_at.is_some() {
                            return Err(format!("「{}」已跳过", original.title));
                        }
                        let range = timed_range(&start, &end)?;
                        let parent_id = resolve(parent_id);
                        if original.range != range || parent_id.is_some() {
                            parent = move_session(
                                &mut proposed,
                                index,
                                &id,
                                range,
                                parent_id.as_deref(),
                                now,
                            )?;
                            placed.insert(id.clone());
                        }
                        "reschedule"
                    }
                    Operation::Complete {
                        actual_start,
                        actual_end,
                        ..
                    } => {
                        let actual_start = actual_start.as_deref().map(local_time).transpose()?;
                        let actual_end = actual_end.as_deref().map(local_time).transpose()?;
                        if actual_end.is_some()
                            && !actual_start
                                .zip(actual_end)
                                .is_some_and(|(start, end)| start < end)
                        {
                            return Err("实际结束时间需要晚于实际开始时间".into());
                        }
                        session.completion = Some(Completion {
                            recorded_at: recorded.clone(),
                            actual_start,
                            actual_end,
                        });
                        session.skipped_at = None;
                        session.skip_reason = None;
                        find_mut(&mut proposed.timelines[index].tasks, &id)
                            .unwrap()
                            .completed = true;
                        "complete"
                    }
                    Operation::Skip { reason, .. } => {
                        if session.skipped_at.is_some() && session.skip_reason == reason {
                            continue;
                        }
                        session.skipped_at = Some(recorded.clone());
                        session.skip_reason = reason;
                        "skip"
                    }
                    Operation::SetLocked { locked, .. } => {
                        session.locked = locked;
                        "set_locked"
                    }
                    _ => unreachable!(),
                };
                let task = find_mut(&mut proposed.timelines[index].tasks, &id).unwrap();
                if before != session_view(task, parent.as_deref(), &session) {
                    changes.push(record_change(
                        task,
                        parent.as_deref(),
                        session,
                        op,
                        before,
                        &recorded,
                    ));
                }
            }
        }
    }
    if changes.is_empty() {
        return Err("提案没有变更".into());
    }
    validate_placements(&proposed, prefs, index, &state.constraints, &placed)?;
    let plan = &mut proposed.timelines[index];
    plan.extra.insert(PLAN_META.into(), json!(state));
    let preview = json!({"plan_id":plan.id,"changes":changes,"conflicts":[]});
    Ok((proposed, preview))
}

fn record_change(
    task: &mut Task,
    parent: Option<&str>,
    mut session: Session,
    op: &str,
    before: Value,
    recorded: &str,
) -> Value {
    let mut after = session_view(task, parent, &session);
    if op == "reschedule" {
        after["rescheduled"] = Value::Bool(true);
    }
    let change = json!({
        "op": op, "task_id": task.id, "recorded_at": recorded,
        "before": before, "after": after,
    });
    session.history.push(change.clone());
    task.extra.insert(SESSION_META.into(), json!(session));
    task.extra.insert("updatedAt".into(), json!(recorded));
    change
}

fn date_parent(
    snapshot: &mut Snapshot,
    index: usize,
    under: Option<&str>,
    date: NaiveDate,
    now: DateTime<FixedOffset>,
) -> Result<String, String> {
    let roots = &snapshot.timelines[index].tasks;
    let siblings = if let Some(under) = under {
        let parent = find(roots, under).ok_or("该计划下找不到指定的阶段或日期")?;
        let constraint = snapshot.constraint(index, Some(under));
        if constraint.grains.contains(&Grain::Time) {
            if constraint.start == Some(date) {
                return Ok(parent.id.clone());
            }
            return Err(format!("日期超出了「{}」的范围", parent.title));
        }
        &parent.children
    } else {
        roots
    };
    if let Some(existing) = siblings
        .iter()
        .find(|task| is_generated_day(task) && task.range.start == Some(date))
    {
        return Ok(existing.id.clone());
    }
    let mut day = new_task(
        date.to_string(),
        Range {
            grain: Grain::Day,
            start: Some(date),
            end: Some(date),
            ..Range::default()
        },
    );
    day.extra.insert(SESSION_DAY.into(), Value::Bool(true));
    let id = day.id.clone();
    snapshot.save_task_at(index, under, day, now)?;
    Ok(id)
}

fn is_generated_day(task: &Task) -> bool {
    task.extra.get(SESSION_DAY) == Some(&Value::Bool(true))
        && task.range.grain == Grain::Day
        && task.range.start == task.range.end
        && task
            .range
            .start
            .is_some_and(|date| task.title == date.to_string())
        && !task.completed
        && task.color.is_none()
        && task.notes.is_empty()
}

fn move_session(
    snapshot: &mut Snapshot,
    index: usize,
    id: &str,
    range: Range,
    under: Option<&str>,
    now: DateTime<FixedOffset>,
) -> Result<Option<String>, String> {
    let roots = &snapshot.timelines[index].tasks;
    let mut path = Vec::new();
    ancestry(roots, id, &mut path);
    let mut task = (*path.pop().unwrap()).clone();
    let parent = path.last().copied();
    let parent_id = parent.map(|parent| parent.id.clone());
    let date = range.start.unwrap();
    let date_changed = task.range.start != Some(date);
    task.range = range;
    if !date_changed && (under.is_none() || under == parent_id.as_deref()) {
        snapshot.save_task_at(index, parent_id.as_deref(), task, now)?;
        return Ok(parent_id);
    }
    if !task.children.is_empty() {
        return Err("该场次有子项，请先在时间线调整子项".into());
    }
    let day_is_generated = parent.is_some_and(is_generated_day);
    let day_is_exclusive =
        day_is_generated && parent.is_some_and(|parent| parent.children.len() == 1);
    let branch = if let Some(under) = under {
        Some(under.to_owned())
    } else if let Some(date_pos) = path.iter().rposition(|ancestor| {
        ancestor.range.grain == Grain::Day && ancestor.range.start == ancestor.range.end
    }) {
        if date_pos + 1 != path.len() {
            return Err("跨日调整需要指定目标阶段或日期的 ID".into());
        }
        date_pos.checked_sub(1).map(|index| path[index].id.clone())
    } else {
        parent_id.clone()
    };
    let sibling_dates = branch
        .as_deref()
        .and_then(|id| find(roots, id))
        .map_or(roots.as_slice(), |task| task.children.as_slice());
    let destination_exists = sibling_dates
        .iter()
        .any(|task| is_generated_day(task) && task.range.start == Some(date));
    let reusable_day = if date_changed && under.is_none() && day_is_exclusive && !destination_exists
    {
        parent.cloned()
    } else {
        None
    };
    remove(&mut snapshot.timelines[index].tasks, id);
    let target = if let Some(mut day) = reusable_day {
        day.range.start = Some(date);
        day.range.end = Some(date);
        day.title = date.to_string();
        let day_id = day.id.clone();
        snapshot.save_task_at(index, branch.as_deref(), day, now)?;
        day_id
    } else {
        date_parent(snapshot, index, branch.as_deref(), date, now)?
    };
    snapshot.save_task_at(index, Some(&target), task, now)?;
    let roots = &mut snapshot.timelines[index].tasks;
    if let Some(old) = parent_id
        && day_is_generated
        && old != target
        && find(roots, &old).is_some_and(|node| node.children.is_empty())
    {
        remove(roots, &old);
    }
    Ok(Some(target))
}

fn validate_placements(
    snapshot: &Snapshot,
    prefs: &Preferences,
    index: usize,
    constraints: &Rules,
    placed: &HashSet<String>,
) -> Result<(), String> {
    if placed.is_empty() {
        return Ok(());
    }
    let plan = &snapshot.timelines[index];
    let weekly = weekly_counts(plan, &HashSet::new());
    for (task, _) in task_tree(&plan.tasks)
        .into_iter()
        .filter(|(task, _)| placed.contains(&task.id) && !is_skipped(task))
    {
        let date = task.range.start.unwrap();
        let weekday = date.weekday().number_from_monday();
        if !constraints.allowed_weekdays.is_empty()
            && !constraints.allowed_weekdays.contains(&weekday)
        {
            return Err(format!(
                "「{}」的日期 {date} 不符合计划允许的星期",
                task.title
            ));
        }
        let week = start_of_week(date);
        if let Some(limit) = constraints.max_sessions_per_week
            && weekly.get(&week).copied().unwrap_or_default() > limit
        {
            return Err(format!(
                "从 {week} 开始的一周已有 {} 场（含本次变更），超过每周 {limit} 场的上限",
                weekly[&week]
            ));
        }
        let mut path = Vec::new();
        ancestry(&plan.tasks, &task.id, &mut path);
        let mut exclude: HashSet<_> = path.into_iter().map(|task| task.id.as_str()).collect();
        exclude.extend(
            task_tree(&task.children)
                .into_iter()
                .map(|(task, _)| task.id.as_str()),
        );
        let start = at_minute(date, task.range.first_minute());
        let end = at_minute(date, task.range.last_minute().unwrap());
        if let Some((busy_start, busy_end)) = busy_intervals(snapshot, prefs, start, end, &exclude)
            .into_iter()
            .find(|(busy_start, busy_end)| overlaps(*busy_start, *busy_end, start, end))
        {
            return Err(format!(
                "「{}」在 {} 至 {} 与现有安排重叠",
                task.title,
                local_text(start.max(busy_start)),
                local_text(end.min(busy_end)),
            ));
        }
    }
    Ok(())
}

pub fn tools() -> Vec<Value> {
    let id = json!({"type":"string","minLength":1});
    let date = json!({"type":"string","pattern":r"^\d{4}-\d{2}-\d{2}$"});
    let local = json!({"type":"string","pattern":r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$","description":"本地日期时间 YYYY-MM-DDTHH:MM"});
    let time = json!({"type":"string","pattern":r"^\d{2}:\d{2}$","description":"本地时刻 HH:MM，可用 24:00 作结束"});
    let weekdays = json!({"type":"array","items":{"type":"integer","minimum":1,"maximum":7},"description":"星期编号，周一为 1，周日为 7。空数组表示不限"});
    let plan_props = json!({
        "name":{"type":"string","minLength":1},
        "goal":{"type":"string","description":"用户的长期目标"},
        "max_sessions_per_week":{"type":"integer","minimum":0,"description":"自然周场次上限。0 移除上限"},
        "allowed_weekdays":weekdays,
        "preferred_weekdays":weekdays,
        "rules":{"type":"array","items":{"type":"string"},"description":"随计划保存的其他约定，由用户和模型理解"},
    });
    let object = |props: Value, required: &[&str]| {
        json!({
            "type":"object","properties":props,"required":required,"additionalProperties":false
        })
    };
    let operation = |name: &str, mut props: Value, required: &[&str]| {
        props["op"] = json!({"type":"string","enum":[name]});
        let mut schema = object(props, required);
        schema["required"].as_array_mut().unwrap().push(json!("op"));
        schema
    };
    let tool = |name: &str, description: &str, input: Value| {
        json!({
            "name":name,"description":description,"inputSchema":input
        })
    };
    let parent = json!({"type":"string","description":"目标上级事项的 ID，也可填同一批前序操作创建的阶段 reference"});
    let stage_date =
        json!({"type":"string","description":"按粒度使用 YYYY、YYYY-MM 或 YYYY-MM-DD"});
    vec![
        tool(
            "get_plan",
            "列出计划名称和 ID，或读取单个计划的目标、规则、事项和历史。名称重名时提供候选。",
            object(
                json!({
                    "plan_id":id,"name":{"type":"string","minLength":1},
                }),
                &[],
            ),
        ),
        tool(
            "find_free_slots",
            "查找可以容纳指定时长的空档。日程明细不会随结果返回。日期范围双端包含。",
            object(
                json!({
                    "from":date,"through":date,"duration_minutes":{"type":"integer","minimum":1,"maximum":1440},
                    "daily_start":time,"daily_end":time,"weekdays":weekdays,
                    "limit":{"type":"integer","minimum":1,"maximum":200},
                    "plan_id": {"type":"string","description":"可选。应用该计划的星期、每周数量限制和偏好"},
                    "exclude_task_id":{"type":"string","description":"改期时填写自身的旧场次 ID"},
                }),
                &["from", "through", "duration_minutes"],
            ),
        ),
        tool(
            "get_progress",
            "读取单个计划的原安排、改期记录、完成、跳过和未记录情况。周期匹配原定、现定或已记录的实际开始日期。",
            object(
                json!({
                    "plan_id":id,"from":date,"through":date,
                }),
                &["plan_id"],
            ),
        ),
        tool(
            "propose_changes",
            "生成单个计划的候选变更。用计划 ID 和事项 ID 定位已有安排。保存前还需用户确认。",
            object(
                json!({
                    "plan_id":id,
                    "new_plan":object(plan_props.clone(), &["name"]),
                    "operations":{"type":"array","maxItems":MAX_OPERATIONS,"items":{"oneOf":[
                        operation("add_stage",json!({
                            "title":{"type":"string","minLength":1},
                            "grain":{"type":"string","enum":["none","year","month","day"],"description":"待定、年份、月份或日期"},
                            "start":stage_date,"end":stage_date,"parent_id":parent,
                            "reference":{"type":"string","description":"本提案内的临时阶段名，后续操作可将它填入 parent_id"},
                        }), &["title","grain"]),
                        operation("add_session",json!({"title":{"type":"string","minLength":1},"start":local,"end":local,"parent_id":parent}), &["title","start","end"]),
                        operation("reschedule",json!({"task_id":id,"start":local,"end":local,"parent_id":parent}), &["task_id","start","end"]),
                        operation("complete",json!({"task_id":id,"actual_start":local,"actual_end":local}), &["task_id"]),
                        operation("skip",json!({"task_id":id,"reason":{"type":"string"}}), &["task_id"]),
                        operation("set_locked",json!({"task_id":id,"locked":{"type":"boolean","description":"是否锁定计划时刻，完成和跳过仍可记录"}}), &["task_id","locked"]),
                        operation("update_plan",plan_props,&[]),
                    ]}},
                }),
                &[],
            ),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::planner::{Schedule, TimeCategory};

    fn at(value: &str) -> NaiveDateTime {
        local_time(value).unwrap()
    }

    fn draft(source: &Snapshot, args: &Value) -> Result<(Snapshot, Value), String> {
        propose_at(
            source,
            &Preferences::default(),
            args,
            DateTime::parse_from_rfc3339("2026-12-14T12:00:00+08:00").unwrap(),
        )
    }

    fn read(source: &Snapshot, name: &str, args: &Value) -> Value {
        query(source, &Preferences::default(), name, args).unwrap()
    }

    #[test]
    fn creates_linked_stages_and_validates_their_date_constraints() {
        let (source, preview) = draft(
            &Snapshot::default(),
            &json!({
                "new_plan":{"name":"训练计划"},
                "operations":[
                    {"op":"add_stage","title":"准备","grain":"none","reference":"setup"},
                    {"op":"add_stage","title":"年度计划","grain":"year","start":"2027","parent_id":"setup","reference":"year"},
                    {"op":"add_stage","title":"第一阶段","grain":"month","start":"2027-01","end":"2027-02","parent_id":"year","reference":"first"},
                    {"op":"add_stage","title":"第一周","grain":"day","start":"2027-01-04","end":"2027-01-10","parent_id":"first","reference":"week"},
                    {"op":"add_session","title":"基础训练","start":"2027-01-04T19:00","end":"2027-01-04T20:00","parent_id":"week"},
                ]
            }),
        ).unwrap();
        let plan_id = &preview["plan_id"];
        let first = &preview["changes"][3];
        assert_eq!(first["after"]["scheduled"]["start"], "2027-01-01");
        assert_eq!(first["after"]["scheduled"]["end"], "2027-02-28");
        assert_eq!(
            first["after"]["parent_id"],
            preview["changes"][2]["task_id"]
        );
        let result = read(&source, "get_plan", &json!({"plan_id":plan_id}));
        assert_eq!(result["tasks"].as_array().unwrap().len(), 6);
        assert_eq!(result["history"].as_array().unwrap().len(), 5);
        let error = draft(&source, &json!({"plan_id":plan_id,"operations":[
            {"op":"add_stage","title":"跨出阶段","grain":"day","start":"2027-02-28","end":"2027-03-01","parent_id":first["task_id"]}
        ]})).unwrap_err();
        assert!(error.contains("日期范围"));
        let target = &preview["changes"][5]["task_id"];
        let (moved, change) = draft(&source, &json!({"plan_id":plan_id,"operations":[
            {"op":"add_stage","title":"第二阶段","grain":"month","start":"2027-03","parent_id":preview["changes"][2]["task_id"],"reference":"next"},
            {"op":"reschedule","task_id":target,"start":"2027-03-04T19:00","end":"2027-03-04T20:00","parent_id":"next"},
        ]})).unwrap();
        assert_eq!(change["changes"][1]["task_id"], *target);
        assert_eq!(
            moved.task(target.as_str().unwrap()).unwrap().range.start,
            Some(at("2027-03-04T00:00").date())
        );
    }

    #[test]
    fn reschedules_one_of_four_movies_and_recovers_history_after_reload() {
        let baseline = Snapshot::default();
        let (source, preview) = draft(&baseline, &json!({
            "new_plan":{"name":"看片","goal":"四周看四部","max_sessions_per_week":1,"preferred_weekdays":[6]},
            "operations":[
                {"op":"add_session","title":"一","start":"2027-01-02T19:00","end":"2027-01-02T21:00"},
                {"op":"add_session","title":"二","start":"2027-01-09T19:00","end":"2027-01-09T21:00"},
                {"op":"add_session","title":"三","start":"2027-01-16T19:00","end":"2027-01-16T21:00"},
                {"op":"add_session","title":"四","start":"2027-01-23T19:00","end":"2027-01-23T21:00"},
            ]
        })).unwrap();
        assert!(baseline.timelines.is_empty());
        let plan_id = &preview["plan_id"];
        let first = &preview["changes"][1]["task_id"];
        let target = &preview["changes"][3]["task_id"];
        let before = json!(source);
        let error = draft(&source, &json!({"plan_id":plan_id,"operations":[
            {"op":"reschedule","task_id":target,"start":"2027-01-24T20:00","end":"2027-01-24T22:00"}
        ]})).unwrap_err();
        assert!(error.contains("每周 1 场"));
        assert_eq!(before, json!(source));
        let (candidate, changes) = draft(&source, &json!({"plan_id":plan_id,"operations":[
            {"op":"reschedule","task_id":target,"start":"2027-02-01T20:00","end":"2027-02-01T22:00"}
        ]})).unwrap();
        assert_eq!(changes["changes"].as_array().unwrap().len(), 1);
        assert_eq!(changes["changes"][0]["task_id"], *target);
        assert_eq!(
            changes["changes"][0]["before"]["parent_id"],
            changes["changes"][0]["after"]["parent_id"]
        );
        assert_eq!(
            json!(source.task(first.as_str().unwrap())),
            json!(candidate.task(first.as_str().unwrap()))
        );
        let reopened = Snapshot::decode(&json!(candidate).to_string()).unwrap();
        let progress = read(
            &reopened,
            "get_progress",
            &json!({
                "plan_id":plan_id, "from":"2027-01-16", "through":"2027-01-16"
            }),
        );
        let item = &progress["sessions"][0];
        assert_eq!(item["original"]["start"], "2027-01-16");
        assert_eq!(item["scheduled"]["start"], "2027-02-01");
        assert_eq!(item["history"][1]["op"], "reschedule");
        assert_eq!(progress["counts"]["original_scheduled"], 1);
        assert_eq!(progress["counts"]["currently_scheduled"], 0);
    }

    #[test]
    fn merges_recurring_exceptions_ordinary_schedules_and_timed_projections() {
        let (mut source, preview) = draft(&Snapshot::default(), &json!({
            "new_plan":{"name":"测试"},
            "operations":[{"op":"add_session","title":"私密投影","start":"2027-01-04T11:00","end":"2027-01-04T12:00"}]
        })).unwrap();
        let mut repeated = Schedule::new(
            "series".into(),
            "私密重复".into(),
            at("2027-01-04T09:00"),
            at("2027-01-04T10:00"),
            TimeCategory::SelfTime,
        );
        repeated.repeats = true;
        repeated.excluded_dates.push("2027-01-05".into());
        let exception = Schedule::new(
            "ordinary".into(),
            "私密改期例外".into(),
            at("2027-01-05T10:00"),
            at("2027-01-05T11:00"),
            TimeCategory::SelfTime,
        );
        source
            .schedules
            .extend([Stored::Parsed(repeated), Stored::Parsed(exception)]);
        let args = json!({
            "from":"2027-01-04","through":"2027-01-05","daily_start":"08:00","daily_end":"13:00",
            "duration_minutes":120
        });
        let result = read(&source, "find_free_slots", &args);
        assert_eq!(result["slots"].as_array().unwrap().len(), 2);
        assert_eq!(result["slots"][0]["start"], "2027-01-05T08:00");
        assert_eq!(result["slots"][1]["start"], "2027-01-05T11:00");
        assert!(!result.to_string().contains("私密"));
        let mut without_self = args;
        without_self["exclude_task_id"] = preview["changes"][1]["task_id"].clone();
        let result = read(&source, "find_free_slots", &without_self);
        assert_eq!(result["slots"][0]["start"], "2027-01-04T10:00");
    }

    #[test]
    fn keeps_shared_dates_and_protects_completed_and_locked_sessions() {
        let (source, preview) = draft(&Snapshot::default(), &json!({
            "new_plan":{"name":"训练"},
            "operations":[
                {"op":"add_session","title":"早班","start":"2027-01-10T08:00","end":"2027-01-10T09:00"},
                {"op":"add_session","title":"午班","start":"2027-01-10T12:00","end":"2027-01-10T13:00"},
                {"op":"add_session","title":"晚班","start":"2027-01-10T18:00","end":"2027-01-10T19:00"},
            ]
        })).unwrap();
        let plan_id = &preview["plan_id"];
        let first = &preview["changes"][1]["task_id"];
        let second = &preview["changes"][2]["task_id"];
        let third = &preview["changes"][3]["task_id"];
        let old_day = &preview["changes"][3]["after"]["parent_id"];
        let (candidate, preview) = draft(&source, &json!({"plan_id":plan_id,"operations":[
            {"op":"update_plan","goal":"每周训练","allowed_weekdays":[7,1]},
            {"op":"complete","task_id":first},
            {"op":"set_locked","task_id":second,"locked":true},
            {"op":"reschedule","task_id":third,"start":"2027-01-11T18:00","end":"2027-01-11T19:00"},
            {"op":"skip","task_id":third,"reason":"出差"}
        ]})).unwrap();
        assert_ne!(preview["changes"][3]["after"]["parent_id"], *old_day);
        assert_eq!(
            candidate
                .task(old_day.as_str().unwrap())
                .unwrap()
                .children
                .len(),
            2
        );
        for (id, reason) in [(first, "已完成"), (second, "锁定")] {
            let error = draft(&candidate, &json!({"plan_id":plan_id,"operations":[
                {"op":"reschedule","task_id":id,"start":"2027-01-11T20:00","end":"2027-01-11T21:00"}
            ]})).unwrap_err();
            assert!(error.contains(reason));
        }
        let progress = read(&candidate, "get_progress", &json!({"plan_id":plan_id}));
        for status in ["completed", "skipped", "unrecorded", "rescheduled"] {
            assert_eq!(progress["counts"][status], 1);
        }
        assert!(progress["sessions"][0]["completion"]["actual_start"].is_null());
        assert!(progress["sessions"][0]["completion"]["recorded_at"].is_string());
        let result = read(
            &candidate,
            "find_free_slots",
            &json!({
                "from":"2027-01-11","through":"2027-01-11","daily_start":"18:00","daily_end":"19:00",
                "duration_minutes":60
            }),
        );
        assert_eq!(result["slots"][0]["start"], "2027-01-11T18:00");
    }
}
