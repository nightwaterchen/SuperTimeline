use crate::domain::{
    planner::{FixedItem, Schedule},
    timeline_import::ImportRecord,
};
use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grain {
    #[default]
    None,
    Year,
    Month,
    Day,
    Time,
}
impl Grain {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "不设时间",
            Self::Year => "年",
            Self::Month => "月份",
            Self::Day => "日期",
            Self::Time => "时刻",
        }
    }
    pub fn index(self) -> i32 {
        self as i32
    }
    pub fn from_index(i: i32) -> Self {
        [Self::None, Self::Year, Self::Month, Self::Day, Self::Time][i.clamp(0, 4) as usize]
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Range {
    #[serde(default)]
    pub grain: Grain,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<NaiveDate>,
    #[serde(default, rename = "startTime", skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
    #[serde(default, rename = "endTime", skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
    #[serde(
        default,
        rename = "viaWeek",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub via_week: bool,
}
pub fn minute(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
    (m < 60 && (h < 24 || h == 24 && m == 0)).then(|| h * 60 + m)
}
pub fn clock(m: u32) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}
pub fn month_end(d: NaiveDate) -> NaiveDate {
    if d.month() == 12 {
        NaiveDate::from_ymd_opt(d.year(), 12, 31).unwrap()
    } else {
        NaiveDate::from_ymd_opt(d.year(), d.month() + 1, 1)
            .unwrap()
            .pred_opt()
            .unwrap()
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Past,
    Now,
    Future,
    Plan,
}
impl Range {
    pub fn first_minute(&self) -> u32 {
        self.start_time.as_deref().and_then(minute).unwrap_or(0)
    }
    pub fn last_minute(&self) -> Option<u32> {
        self.end_time.as_deref().and_then(minute)
    }
    /// A one-day item with set times that ends on the following day.
    pub fn overnight(&self) -> bool {
        self.grain == Grain::Day
            && self.start_time.is_some()
            && self.last_minute().is_some_and(|m| m <= self.first_minute())
    }
    pub fn partial_month(&self) -> bool {
        self.grain == Grain::Month
            && (self.start.unwrap().day() != 1 || self.end.unwrap() != month_end(self.end.unwrap()))
    }
    pub fn has_end(&self) -> bool {
        match self.grain {
            Grain::None | Grain::Year => false,
            Grain::Time => self.end_time.is_some(),
            Grain::Month => {
                self.start.map(|d| (d.year(), d.month())) != self.end.map(|d| (d.year(), d.month()))
            }
            Grain::Day => self.start != self.end,
        }
    }
    pub fn phase(&self, now: NaiveDateTime) -> Phase {
        let Some(start) = self.start else {
            return Phase::Plan;
        };
        let end = self.end.unwrap();
        match self.grain {
            Grain::None => Phase::Plan,
            Grain::Year => {
                if start.year() < now.year() {
                    Phase::Past
                } else {
                    Phase::Future
                }
            }
            Grain::Month if !self.has_end() && !self.partial_month() => {
                if (start.year(), start.month()) < (now.year(), now.month()) {
                    Phase::Past
                } else {
                    Phase::Future
                }
            }
            Grain::Time => {
                if start < now.date() {
                    return Phase::Past;
                }
                if start > now.date() {
                    return Phase::Future;
                }
                let n = now.hour() * 60 + now.minute();
                match self.last_minute() {
                    Some(last) => {
                        if n < self.first_minute() {
                            Phase::Future
                        } else if n >= last {
                            Phase::Past
                        } else {
                            Phase::Now
                        }
                    }
                    None => {
                        if self.first_minute() < n {
                            Phase::Past
                        } else {
                            Phase::Future
                        }
                    }
                }
            }
            _ => {
                if end < now.date() {
                    Phase::Past
                } else if start > now.date() {
                    Phase::Future
                } else {
                    Phase::Now
                }
            }
        }
    }
    pub fn label(&self) -> String {
        let Some(a) = self.start else {
            return "未定".into();
        };
        let b = self.end.unwrap();
        match self.grain {
            Grain::None => "未定".into(),
            Grain::Year => a.year().to_string(),
            Grain::Time => match &self.end_time {
                Some(end) => format!("{}—{}", self.start_time.as_deref().unwrap(), end),
                None => self.start_time.clone().unwrap(),
            },
            Grain::Month if !self.partial_month() => {
                if !self.has_end() {
                    format!("{:02}月", a.month())
                } else if a.year() != b.year() {
                    format!("{}—{}", a.format("%Y.%m"), b.format("%Y.%m"))
                } else {
                    format!("{:02}—{:02}月", a.month(), b.month())
                }
            }
            _ => {
                if a == b {
                    a.format("%m.%d").to_string()
                } else if (a.year(), a.month()) == (b.year(), b.month()) {
                    format!("{}—{:02}", a.format("%m.%d"), b.day())
                } else {
                    format!("{}—{}", a.format("%m.%d"), b.format("%m.%d"))
                }
            }
        }
    }
    pub fn editable_label(&self, today: NaiveDate) -> String {
        if self.grain == Grain::None {
            return String::new();
        }
        if let Some((first, last)) = self.start.zip(self.end) {
            let cross_year_months =
                self.grain == Grain::Month && !self.partial_month() && first.year() != last.year();
            if matches!(self.grain, Grain::Day | Grain::Month)
                && first.year() != today.year()
                && !cross_year_months
            {
                return format!("{}.{}", first.year(), self.label());
            }
        }
        self.label()
    }

    pub fn input(&self) -> String {
        let Some(a) = self.start else {
            return String::new();
        };
        let b = self.end.unwrap();
        let value = match self.grain {
            Grain::None => String::new(),
            Grain::Year => a.year().to_string(),
            Grain::Time => self.label(),
            Grain::Month if !self.partial_month() => {
                if self.has_end() {
                    format!("{}—{}", a.format("%Y.%m"), b.format("%Y.%m"))
                } else {
                    a.format("%Y.%m").to_string()
                }
            }
            _ => {
                if a == b {
                    a.format("%Y.%m.%d").to_string()
                } else {
                    format!("{}—{}", a.format("%Y.%m.%d"), b.format("%Y.%m.%d"))
                }
            }
        };
        if self.grain == Grain::Day && self.via_week {
            format!("W{:02} {value}", a.iso_week().week())
        } else {
            value
        }
    }
    fn check(&mut self) -> Result<(), String> {
        if self.grain == Grain::None {
            *self = Self::default();
            return Ok(());
        }
        let a = self.start.ok_or("缺少开始日期")?;
        let b = self.end.unwrap_or_else(|| {
            if self.grain == Grain::Month {
                month_end(a)
            } else {
                a
            }
        });
        if !(1..=9999).contains(&a.year()) || !(1..=9999).contains(&b.year()) || b < a {
            return Err("日期范围无效".into());
        }
        self.end = Some(b);
        if self.grain == Grain::Year {
            self.start = NaiveDate::from_ymd_opt(a.year(), 1, 1);
            self.end = NaiveDate::from_ymd_opt(a.year(), 12, 31);
        }
        if self.grain == Grain::Day && self.start_time.is_some() {
            let valid = |s: &Option<String>| s.as_deref().is_none_or(|s| minute(s).is_some());
            if a != b {
                self.start_time = None;
                self.end_time = None;
            } else if !valid(&self.start_time) || !valid(&self.end_time) {
                return Err("时刻无效".into());
            }
        }
        if self.grain == Grain::Time {
            let first = self
                .start_time
                .as_deref()
                .and_then(minute)
                .ok_or("开始时刻无效")?;
            if first >= 1440 || a != b {
                return Err("时刻必须在同一天内".into());
            }
            if let Some(ref last) = self.end_time {
                let m = minute(last).ok_or("结束时刻无效")?;
                if m <= first {
                    return Err("结束时刻必须晚于开始".into());
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    #[serde(flatten)]
    pub range: Range,
    #[serde(default)]
    pub completed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub children: Vec<Task>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    pub id: String,
    pub title: String,
    pub color: String,
    #[serde(default)]
    pub position: i32,
    #[serde(default = "self_category")]
    pub category: String,
    #[serde(default)]
    pub tasks: Vec<Task>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
fn self_category() -> String {
    "self".into()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Stored<T> {
    Parsed(T),
    Opaque(Value),
}

impl<T> Stored<T> {
    pub fn parsed(&self) -> Option<&T> {
        match self {
            Self::Parsed(value) => Some(value),
            Self::Opaque(_) => None,
        }
    }

    pub fn parsed_mut(&mut self) -> Option<&mut T> {
        match self {
            Self::Parsed(value) => Some(value),
            Self::Opaque(_) => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u32,
    pub timelines: Vec<Plan>,
    #[serde(default)]
    pub schedules: Vec<Stored<Schedule>>,
    #[serde(default, rename = "fixedItems")]
    pub fixed_items: Vec<Stored<FixedItem>>,
    #[serde(default, rename = "timelineImports")]
    pub timeline_imports: Vec<Stored<ImportRecord>>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
impl Default for Snapshot {
    fn default() -> Self {
        Self {
            version: 6,
            timelines: Vec::new(),
            schedules: Vec::new(),
            fixed_items: Vec::new(),
            timeline_imports: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}
pub const INKS: [(&str, &str); 7] = [
    ("coral", "#ee5a3f"),
    ("sky", "#87bad9"),
    ("yellow", "#f2d020"),
    ("green", "#7eaa3a"),
    ("pink", "#ee9fc3"),
    ("blue", "#075297"),
    ("silver", "#c5cec9"),
];
pub fn ink(s: &str) -> &'static str {
    INKS.iter()
        .find(|v| v.0 == s)
        .map(|v| v.1)
        .unwrap_or(INKS[0].1)
}
pub fn sorted(tasks: &[Task]) -> Vec<&Task> {
    let mut v = tasks.iter().collect::<Vec<_>>();
    v.sort_by_cached_key(|task| task_sort_key(task));
    v
}
pub(crate) fn task_sort_key(task: &Task) -> (bool, i32, u32, u32, u32) {
    let range = &task.range;
    let Some(date) = range.start else {
        return (true, 0, 0, 0, 0);
    };
    let (month, day) = match range.grain {
        Grain::Year => (13, 32),
        Grain::Month if !range.partial_month() => (date.month(), 32),
        _ => (date.month(), date.day()),
    };
    let minute = if range.grain == Grain::Time {
        range.first_minute() + 1
    } else {
        0
    };
    (false, date.year(), month, day, minute)
}
pub fn find<'a>(tasks: &'a [Task], id: &str) -> Option<&'a Task> {
    for t in tasks {
        if t.id == id {
            return Some(t);
        }
        if let Some(t) = find(&t.children, id) {
            return Some(t);
        }
    }
    None
}
pub fn find_mut<'a>(tasks: &'a mut [Task], id: &str) -> Option<&'a mut Task> {
    for t in tasks {
        if t.id == id {
            return Some(t);
        }
        if let Some(t) = find_mut(&mut t.children, id) {
            return Some(t);
        }
    }
    None
}
pub fn ancestry<'a>(tasks: &'a [Task], id: &str, path: &mut Vec<&'a Task>) -> bool {
    for t in tasks {
        path.push(t);
        if t.id == id || ancestry(&t.children, id, path) {
            return true;
        }
        path.pop();
    }
    false
}
pub fn remove(tasks: &mut Vec<Task>, id: &str) -> bool {
    if let Some(i) = tasks.iter().position(|t| t.id == id) {
        tasks.remove(i);
        return true;
    }
    tasks.iter_mut().any(|t| remove(&mut t.children, id))
}
impl Snapshot {
    pub fn decode(text: &str) -> Result<Self, String> {
        let raw: Value =
            serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        let raw = if let Some(s) = raw
            .get("super_timeline.snapshot.v1")
            .or_else(|| raw.get("flutter.super_timeline.snapshot.v1"))
            .and_then(Value::as_str)
        {
            serde_json::from_str(s).map_err(|e| e.to_string())?
        } else {
            raw
        };
        let mut value: Self =
            serde_json::from_value(raw).map_err(|e| format!("无法读取快照：{e}"))?;
        if value.version != 6 {
            return Err("这个独立版本只读取 v6 快照，请保留源文件".into());
        }
        let mut plans = HashSet::new();
        let mut ids = HashSet::new();
        fn check_tasks(tasks: &mut [Task], ids: &mut HashSet<String>) -> Result<(), String> {
            for t in tasks {
                if t.id.is_empty() || !ids.insert(t.id.clone()) {
                    return Err("事项 ID 为空或重复".into());
                }
                t.range.check().map_err(|e| format!("{}：{e}", t.title))?;
                if t.color.as_ref().is_some_and(|s| {
                    let is_hex = s.len() == 7
                        && s.starts_with('#')
                        && s[1..].bytes().all(|b| b.is_ascii_hexdigit());
                    !is_hex && !INKS.iter().any(|i| i.0 == s)
                }) {
                    t.color = None;
                }
                check_tasks(&mut t.children, ids)?;
            }
            Ok(())
        }
        for p in &mut value.timelines {
            if p.id.is_empty() || !plans.insert(p.id.clone()) {
                return Err("大类 ID 为空或重复".into());
            }
            check_tasks(&mut p.tasks, &mut ids)?;
        }
        value.timelines.sort_by_key(|p| p.position);
        Ok(value)
    }
    pub fn plan_of(&self, id: &str) -> Option<usize> {
        self.timelines
            .iter()
            .position(|p| find(&p.tasks, id).is_some())
    }
    pub fn task(&self, id: &str) -> Option<&Task> {
        self.timelines.iter().find_map(|p| find(&p.tasks, id))
    }
    pub fn resolved_color(&self, plan: usize, id: &str) -> String {
        let p = &self.timelines[plan];
        let mut chain = Vec::new();
        ancestry(&p.tasks, id, &mut chain);
        chain
            .iter()
            .rev()
            .find_map(|t| t.color.clone())
            .unwrap_or_else(|| p.color.clone())
    }
    pub fn constraint(&self, plan: usize, parent: Option<&str>) -> Constraint {
        let mut chain = Vec::new();
        if let Some(id) = parent {
            ancestry(&self.timelines[plan].tasks, id, &mut chain);
        }
        let Some(anchor) = chain.iter().rev().find(|t| t.range.grain != Grain::None) else {
            return Constraint::default();
        };
        let r = &anchor.range;
        let grains = match r.grain {
            Grain::Year => vec![Grain::Month, Grain::Day],
            Grain::Month if r.has_end() && !r.partial_month() => vec![Grain::Month, Grain::Day],
            Grain::Month => vec![Grain::Day],
            Grain::Day if r.has_end() => {
                if (r.end.unwrap() - r.start.unwrap()).num_days() + 1 > 31 {
                    vec![Grain::Month, Grain::Day]
                } else {
                    vec![Grain::Day]
                }
            }
            _ => vec![Grain::Time],
        };
        let max = if r.grain == Grain::Time {
            r.last_minute()
                .unwrap_or_else(|| self.point_bound(plan, &anchor.id).0)
        } else {
            1440
        };
        Constraint {
            grains,
            start: r.start,
            end: r.end,
            min: if r.grain == Grain::Time {
                r.first_minute()
            } else {
                0
            },
            max,
        }
    }
    pub fn describe_constraint(&self, plan: usize, parent: &str, today: NaiveDate) -> String {
        let mut chain = Vec::new();
        ancestry(&self.timelines[plan].tasks, parent, &mut chain);
        let Some(anchor) = chain.iter().rev().find(|t| t.range.grain != Grain::None) else {
            return String::new();
        };
        let range = &anchor.range;
        if range.grain != Grain::Time {
            let when = if range.grain == Grain::Day && !range.has_end() {
                "当天"
            } else {
                "之内"
            };
            return format!("{} {when}", range.editable_label(today));
        }
        let start = clock(range.first_minute());
        if let Some(end) = range.last_minute() {
            return format!("{start}—{} 之内", clock(end));
        }
        let (end, bound) = self.point_bound(plan, &anchor.id);
        match bound {
            Some(PointBound::Next(task)) => {
                format!("{start} 之后，「{}」{} 之前", task.title, clock(end))
            }
            Some(PointBound::ParentEnd(task)) => {
                format!("{start} 之后，「{}」结束 {} 之前", task.title, clock(end))
            }
            None => format!("{start} 之后，当天之内"),
        }
    }

    fn point_bound(&self, plan: usize, id: &str) -> (u32, Option<PointBound<'_>>) {
        let p = &self.timelines[plan];
        let mut chain = Vec::new();
        ancestry(&p.tasks, id, &mut chain);
        for i in (0..chain.len()).rev() {
            let t = chain[i];
            let siblings = if i == 0 {
                &p.tasks
            } else {
                &chain[i - 1].children
            };
            if t.range.grain == Grain::Time
                && let Some(next) = siblings
                    .iter()
                    .filter(|s| {
                        s.id != t.id
                            && s.range.grain == Grain::Time
                            && s.range.start == t.range.start
                            && s.range.first_minute() > t.range.first_minute()
                    })
                    .min_by_key(|s| s.range.first_minute())
            {
                return (next.range.first_minute(), Some(PointBound::Next(next)));
            }
            if i == 0 {
                break;
            }
            let parent = chain[i - 1];
            let r = &parent.range;
            if r.grain == Grain::Time {
                if let Some(end) = r.last_minute() {
                    return (end, Some(PointBound::ParentEnd(parent)));
                }
            } else if r.grain != Grain::None {
                break;
            }
        }
        (1440, None)
    }
    pub fn save_task(
        &mut self,
        plan: usize,
        parent: Option<&str>,
        task: Task,
    ) -> Result<(), String> {
        self.save_task_at(plan, parent, task, chrono::Local::now().fixed_offset())
    }

    pub fn save_task_at(
        &mut self,
        plan: usize,
        parent: Option<&str>,
        mut task: Task,
        now: chrono::DateTime<chrono::FixedOffset>,
    ) -> Result<(), String> {
        if task.title.trim().is_empty() {
            return Err("请填写名称".into());
        }
        task.title = task.title.trim().into();
        let plan = self.plan_of(&task.id).unwrap_or(plan);
        let stored_plan = self.timelines.get(plan).ok_or("找不到大类")?;
        let mut chain = Vec::new();
        ancestry(&stored_plan.tasks, &task.id, &mut chain);
        let existing = chain.last().copied();
        let actual_parent = match existing {
            Some(_) => chain.iter().rev().nth(1).map(|t| t.id.as_str()),
            None => parent,
        };
        let time_changed = existing.is_none_or(|old| old.range != task.range);
        if time_changed {
            task.range.check()?;
        }
        if let Some(old) = existing {
            task.children = old.children.clone();
            task.extra = old.extra.clone();
        }
        task.extra
            .insert("updatedAt".into(), Value::String(now.to_rfc3339()));
        let task_id = task.id.clone();
        // Timeline constraints are local to a single plan.
        let mut proposed = Self {
            timelines: vec![stored_plan.clone()],
            ..Self::default()
        };
        let proposed_tasks = &mut proposed.timelines[0].tasks;
        if let Some(stored) = find_mut(proposed_tasks, &task_id) {
            *stored = task;
        } else if let Some(id) = actual_parent {
            find_mut(proposed_tasks, id)
                .ok_or("找不到上级事项")?
                .children
                .push(task);
        } else {
            proposed_tasks.push(task);
        }
        if time_changed {
            let saved = proposed.task(&task_id).ok_or("找不到事项")?;
            proposed.constraint(0, actual_parent).admits(&saved.range)?;
            let outside = children_outside(&proposed.constraint(0, Some(&task_id)), saved);
            if !outside.is_empty() {
                let names = outside
                    .iter()
                    .take(2)
                    .map(|child| child.title.as_str())
                    .collect::<Vec<_>>()
                    .join("、");
                let more = if outside.len() > 2 { " 等" } else { "" };
                return Err(format!(
                    "有 {} 个子项会超出新时间（{names}{more}），请先调整子项",
                    outside.len()
                ));
            }
            let before = self
                .squeezed_children(plan, &task_id)
                .into_iter()
                .map(|(anchor, child)| (anchor.id.as_str(), child.id.as_str()))
                .collect::<HashSet<_>>();
            if let Some((anchor, child)) = proposed
                .squeezed_children(0, &task_id)
                .into_iter()
                .find(|(anchor, child)| !before.contains(&(anchor.id.as_str(), child.id.as_str())))
            {
                return Err(format!(
                    "这个时间会让「{}」的子项「{}」超出范围，请先调整",
                    anchor.title, child.title
                ));
            }
        }
        self.timelines[plan] = proposed.timelines.remove(0);
        Ok(())
    }

    fn squeezed_children(&self, plan: usize, excluding: &str) -> Vec<(&Task, &Task)> {
        let mut pending: Vec<&Task> = self.timelines[plan].tasks.iter().rev().collect();
        let mut pairs = Vec::new();
        while let Some(task) = pending.pop() {
            if task.id != excluding
                && task.range.grain == Grain::Time
                && task.range.end_time.is_none()
                && !task.children.is_empty()
            {
                let constraint = self.constraint(plan, Some(&task.id));
                pairs.extend(
                    children_outside(&constraint, task)
                        .into_iter()
                        .filter(|child| child.id != excluding)
                        .map(|child| (task, child)),
                );
            }
            pending.extend(task.children.iter().rev());
        }
        pairs
    }
}

fn children_outside<'a>(constraint: &Constraint, parent: &'a Task) -> Vec<&'a Task> {
    let mut pending: Vec<&Task> = parent.children.iter().rev().collect();
    let mut outside = Vec::new();
    while let Some(task) = pending.pop() {
        if task.range.grain == Grain::None {
            pending.extend(task.children.iter().rev());
        } else if constraint.admits(&task.range).is_err() {
            outside.push(task);
        }
    }
    outside
}

enum PointBound<'a> {
    Next(&'a Task),
    ParentEnd(&'a Task),
}

#[derive(Clone, Debug)]
pub struct Constraint {
    pub grains: Vec<Grain>,
    pub start: Option<NaiveDate>,
    pub end: Option<NaiveDate>,
    pub min: u32,
    pub max: u32,
}
impl Default for Constraint {
    fn default() -> Self {
        Self {
            grains: vec![Grain::Year, Grain::Month, Grain::Day],
            start: None,
            end: None,
            min: 0,
            max: 1440,
        }
    }
}
impl Constraint {
    pub fn admits(&self, r: &Range) -> Result<(), String> {
        if r.grain == Grain::None {
            return Ok(());
        }
        if !self.grains.contains(&r.grain) {
            return Err(format!(
                "这一层只能选{}",
                self.grains
                    .iter()
                    .map(|g| g.label())
                    .collect::<Vec<_>>()
                    .join("、")
            ));
        }
        if self.start.is_some_and(|s| r.start.unwrap() < s)
            || self.end.is_some_and(|e| r.end.unwrap() > e)
        {
            return Err("超出了上级的日期范围".into());
        }
        if r.grain == Grain::Time
            && (r.first_minute() < self.min
                || r.first_minute() >= self.max
                || r.last_minute().is_some_and(|e| e > self.max))
        {
            return Err(format!(
                "需要在 {}—{} 之内",
                clock(self.min),
                clock(self.max)
            ));
        }
        Ok(())
    }
    pub fn label(&self) -> String {
        match (self.start, self.end) {
            (Some(a), Some(b)) => {
                if self.grains == [Grain::Time] {
                    format!("{}  {}—{}", a, clock(self.min), clock(self.max))
                } else {
                    format!("{} — {}", a, b)
                }
            }
            _ => "可规划年份、月份或日期".into(),
        }
    }
}

pub fn parse_input(
    grain: Grain,
    input: &str,
    c: &Constraint,
    today: NaiveDate,
) -> Result<Range, String> {
    if grain == Grain::None {
        return Ok(Range::default());
    }
    let mut input = input
        .trim()
        .replace(['～', '~', '至', '到', '–', '－'], "—")
        .replace('：', ":");
    if grain == Grain::Time {
        input = input.replace('-', "—");
    } else if !input.contains('—')
        && input.bytes().filter(|&byte| byte == b'-').count() == 1
        && let Some((first, _)) = input.split_once('-')
        && (first.contains(['.', '月', '/']) || (grain == Grain::Month && first.len() <= 2))
    {
        input = input.replace('-', "—");
    }
    let (input, via_week) = match input.split_once(char::is_whitespace) {
        Some((week, rest))
            if grain == Grain::Day
                && week.starts_with(['W', 'w'])
                && week[1..].parse::<u32>().is_ok() =>
        {
            (rest.trim_start(), true)
        }
        _ => (input.as_str(), false),
    };
    let mut parts = input.split('—');
    let first = parts.next().unwrap_or("").trim();
    let last = parts.next().map(str::trim);
    if parts.next().is_some() {
        return Err("请输入一个开始和一个结束".into());
    }
    let anchor = c.start.unwrap_or(today);
    let date = |s: &str, base: NaiveDate, g: Grain| -> Result<(NaiveDate, usize), String> {
        let clean = s.replace(['年', '月', '日', '号', '/', '-'], ".");
        let ns = clean
            .trim_matches('.')
            .split('.')
            .map(str::parse::<u32>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "时间格式无效")?;
        let (y, m, d) = match (g, ns.as_slice()) {
            (Grain::Year, [y]) => (*y as i32, 1, 1),
            (Grain::Year, _) => return Err("这里需要一个年份".into()),
            (Grain::Month, [m]) => (base.year(), *m, 1),
            (Grain::Month, [y, m]) => (*y as i32, *m, 1),
            (_, [d]) => (base.year(), base.month(), *d),
            (_, [m, d]) => (base.year(), *m, *d),
            (_, [y, m, d]) => (*y as i32, *m, *d),
            _ => return Err("请输入 年.月.日、月.日 或月份".into()),
        };
        if !(1..=9999).contains(&y) {
            return Err("年份需要在 1—9999 之间".into());
        }
        NaiveDate::from_ymd_opt(y, m, d)
            .map(|date| (date, ns.len()))
            .ok_or("日期不存在".into())
    };
    let mut r = Range {
        grain,
        ..Default::default()
    };
    if grain == Grain::Time {
        r.start = Some(anchor);
        r.end = r.start;
        r.start_time = Some(clock(minute(first).ok_or("请按 14:00—16:30 输入时刻")?));
        r.end_time = last
            .filter(|v| !v.is_empty())
            .map(|v| minute(v).map(clock).ok_or("结束时刻无效".to_string()))
            .transpose()?;
    } else {
        let (a, _) = date(first, anchor, grain)?;
        let (mut b, end_precision) = last
            .filter(|v| !v.is_empty())
            .map(|s| date(s, a, grain))
            .transpose()?
            .unwrap_or((a, 0));
        if grain == Grain::Year && end_precision != 0 {
            return Err("年份只选一个年份".into());
        }
        if b < a
            && ((grain == Grain::Day && end_precision == 2)
                || (grain == Grain::Month && end_precision == 1))
        {
            b = b.with_year(b.year() + 1).ok_or("结束日期不存在")?;
        }
        if b < a {
            return Err("结束要晚于开始".into());
        }
        if grain == Grain::Month {
            if end_precision != 3 {
                b = month_end(b);
            }
            let start = c.start.map_or(a, |bound| a.max(bound));
            let end = c.end.map_or(b, |bound| b.min(bound));
            if end < start {
                return Err("超出了上级的日期范围".into());
            }
            r.start = Some(start);
            r.end = Some(end);
        } else {
            r.start = Some(a);
            r.end = Some(b);
            r.via_week = via_week;
        }
    }
    r.check()?;
    c.admits(&r)?;
    Ok(r)
}

pub fn quick_ranges(
    grain: Grain,
    constraint: &Constraint,
    now: NaiveDateTime,
    sun: Option<(u32, u32)>,
) -> Vec<(String, Range)> {
    let mut options = Vec::new();
    let mut push = |label: String, mut range: Range| {
        if matches!(range.grain, Grain::Day | Grain::Month) {
            range.start = range
                .start
                .map(|date| constraint.start.map_or(date, |low| date.max(low)));
            range.end = range
                .end
                .map(|date| constraint.end.map_or(date, |high| date.min(high)));
        }
        if range.check().is_ok() && constraint.admits(&range).is_ok() {
            options.push((label, range));
        }
    };
    let today = now.date();
    match grain {
        Grain::None => {}
        Grain::Day => {
            let monday =
                today - chrono::Duration::days(i64::from(today.weekday().num_days_from_monday()));
            for (label, date, offset, via_week) in [
                ("今天", today, 0, false),
                ("明天", today + chrono::Duration::days(1), 0, false),
                ("本周末", monday + chrono::Duration::days(5), 1, false),
                ("本周", monday, 6, true),
                ("下周", monday + chrono::Duration::days(7), 6, true),
                ("接下来 7 天", today, 6, false),
            ] {
                push(
                    label.into(),
                    Range {
                        grain,
                        start: Some(date),
                        end: Some(date + chrono::Duration::days(offset)),
                        via_week,
                        ..Range::default()
                    },
                );
            }
        }
        Grain::Month => {
            let first = today.with_day(1).unwrap();
            let next = first.checked_add_months(chrono::Months::new(1)).unwrap();
            let quarter = first.with_month(today.month0() / 3 * 3 + 1).unwrap();
            let quarter_end =
                month_end(quarter.checked_add_months(chrono::Months::new(2)).unwrap());
            for (label, start, end) in [
                ("本月", first, month_end(first)),
                ("下月", next, month_end(next)),
                ("本季度", quarter, quarter_end),
            ] {
                push(
                    label.into(),
                    Range {
                        grain,
                        start: Some(start),
                        end: Some(end),
                        ..Range::default()
                    },
                );
            }
        }
        Grain::Year => {
            for (label, year) in [("今年", today.year()), ("明年", today.year() + 1)] {
                push(
                    label.into(),
                    Range {
                        grain,
                        start: NaiveDate::from_ymd_opt(year, 1, 1),
                        end: NaiveDate::from_ymd_opt(year, 12, 31),
                        ..Range::default()
                    },
                );
            }
        }
        Grain::Time => {
            let Some(day) = constraint.start else {
                return options;
            };
            let mut point = |label: &str, first: u32, last: Option<u32>| {
                let start = clock(first);
                let label = last.map_or_else(
                    || format!("{label} {start}"),
                    |end| format!("{label} {start}—{}", clock(end)),
                );
                push(
                    label,
                    Range {
                        grain,
                        start: Some(day),
                        end: Some(day),
                        start_time: Some(start),
                        end_time: last.map(clock),
                        ..Range::default()
                    },
                );
            };
            let (min, max) = (constraint.min, constraint.max);
            if min == 0 && max == 1440 {
                if today == day {
                    point("下一个整点", (now.hour() + 1).min(23) * 60, None);
                }
                point("上午", 540, Some(720));
                point("下午", 840, Some(1080));
                point("晚上", 1140, Some(1320));
                if let Some((sunrise, sunset)) = sun {
                    point("日出", sunrise, None);
                    point("日落", sunset, None);
                }
            } else if min < max {
                let end = if max == 1440 {
                    (min + 120).min(max)
                } else {
                    max
                };
                let middle = (min + end + 15) / 30 * 15;
                point("整段", min, Some(end));
                if min < middle && middle < end {
                    point("前半", min, Some(middle));
                    point("后半", middle, Some(end));
                }
            }
        }
    }
    options
}

#[cfg(test)]
mod range_input_tests {
    use super::*;

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn clipped_month_input_preserves_partial_endpoints() {
        let start = date("2026-09-20");
        let end = date("2026-11-04");
        let constraint = Constraint {
            grains: vec![Grain::Month, Grain::Day],
            start: Some(start),
            end: Some(end),
            ..Constraint::default()
        };
        for input in ["09—11月", "2026.09.20—2026.11.04"] {
            let parsed = parse_input(Grain::Month, input, &constraint, start).unwrap();
            assert_eq!(parsed.start, Some(start));
            assert_eq!(parsed.end, Some(end));
            assert!(parsed.partial_month());
        }
    }

    #[test]
    fn compact_inputs_preserve_midnight_week_marker_and_cross_year_end() {
        let today = date("2026-09-24");
        let base = Constraint::default();
        let day = parse_input(Grain::Day, "2026.12.28—01.03", &base, today).unwrap();
        assert_eq!(day.end, Some(date("2027-01-03")));
        assert!(parse_input(Grain::Day, "2026-12-28", &base, today).is_ok());
        let week = parse_input(Grain::Day, "W39 09.21-27", &base, today).unwrap();
        assert_eq!(week.end, Some(date("2026-09-27")));
        assert!(week.via_week);
        let constraint = Constraint {
            grains: vec![Grain::Time],
            start: Some(today),
            end: Some(today),
            ..Constraint::default()
        };
        let time = parse_input(Grain::Time, "23：45-24：00", &constraint, today).unwrap();
        assert_eq!(time.last_minute(), Some(1440));
    }

    #[test]
    fn quick_choices_clip_dates_and_keep_local_solar_times() {
        let today = date("2026-09-24");
        let now = today.and_hms_opt(13, 10, 0).unwrap();
        let constraint = Constraint {
            grains: vec![Grain::Day],
            start: Some(today),
            end: Some(date("2026-09-27")),
            ..Constraint::default()
        };
        let dates = quick_ranges(Grain::Day, &constraint, now, None);
        let week = &dates.iter().find(|(label, _)| label == "本周").unwrap().1;
        assert_eq!(week.start, Some(today));
        assert_eq!(week.end, constraint.end);
        assert!(week.via_week);
        assert!(dates.iter().all(|(label, _)| label != "下周"));

        let time = Constraint {
            grains: vec![Grain::Time],
            start: Some(today),
            end: Some(today),
            ..Constraint::default()
        };
        let slots = quick_ranges(Grain::Time, &time, now, Some((370, 1070)));
        assert!(
            slots
                .iter()
                .any(|(label, range)| label == "日出 06:10" && range.first_minute() == 370)
        );
        assert!(
            slots
                .iter()
                .any(|(label, range)| label == "下一个整点 14:00" && range.last_minute().is_none())
        );
    }
}
