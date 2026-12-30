use crate::model::{
    Grain, INKS, Plan, Range, Snapshot, Stored, Task, ancestry, clock, minute, month_end,
};
use chrono::{DateTime, Datelike, FixedOffset, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};
use std::fmt;

pub const IMPORT_FORMAT: &str = "super-timeline/timeline";
pub const IMPORT_VERSION: u32 = 1;
pub const MAX_ITEMS: usize = 1_000;
pub const MAX_DEPTH: usize = 12;
const ROOT_KEYS: &[&str] = &[
    "$schema",
    "format",
    "version",
    "plan",
    "under",
    "items",
    "generator",
    "generatedAt",
    "about",
    "sources",
];
const ITEM_KEYS: &[&str] = &[
    "title",
    "grain",
    "start",
    "end",
    "startTime",
    "endTime",
    "notes",
    "color",
    "completed",
    "cover",
    "children",
];
const INK_HINT: &str = "只能是 coral、sky、yellow、green、pink、blue、silver 之一";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRecord {
    pub id: String,
    pub imported_at: String,
    pub plan_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub created_plan: bool,
    #[serde(default)]
    pub item_count: usize,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub file_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub generator: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportProblem {
    pub path: String,
    pub message: String,
}

impl fmt::Display for ImportProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            f.write_str(&self.message)
        } else {
            write!(f, "{}：{}", self.path, self.message)
        }
    }
}

#[derive(Clone, Debug)]
pub struct ImportDocument {
    pub plan_title: String,
    pub plan_category: Option<String>,
    pub plan_color: Option<String>,
    pub under: Vec<String>,
    pub generator: String,
    pub about: String,
    items: Vec<ImportItem>,
}

impl ImportDocument {
    pub fn grain_counts(&self) -> [usize; 5] {
        let mut counts = [0; 5];
        let mut pending: Vec<_> = self.items.iter().collect();
        while let Some(item) = pending.pop() {
            counts[item.range.grain.index() as usize] += 1;
            pending.extend(&item.children);
        }
        counts
    }

    pub fn item_count(&self) -> usize {
        self.grain_counts().into_iter().sum()
    }
}

#[derive(Clone, Debug)]
struct ImportItem {
    path: String,
    title: String,
    range: Range,
    notes: String,
    color: Option<String>,
    completed: bool,
    cover: Value,
    children: Vec<ImportItem>,
}

pub fn decode_import(bytes: &[u8]) -> Result<ImportDocument, Vec<ImportProblem>> {
    decode(bytes, true)
}

/// File-only checker. A pasted reply can use `decode_import` instead.
pub fn decode_import_file(bytes: &[u8]) -> Result<ImportDocument, Vec<ImportProblem>> {
    decode(bytes, false)
}

fn clip_utf16(input: &str, max_units: usize) -> String {
    let cleaned = input
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let mut units = 0usize;
    let mut out = String::new();
    for ch in cleaned.chars() {
        let len = ch.len_utf16();
        if units + len > max_units {
            break;
        }
        units += len;
        out.push(ch);
    }
    out
}

fn export_task_v1(task: &Task, depth: usize) -> Value {
    let mut map = Map::new();
    let title = clip_utf16(&task.title, 60);
    map.insert(
        "title".into(),
        Value::String(if title.is_empty() {
            "未命名事项".into()
        } else {
            title.clone()
        }),
    );
    match task.range.grain {
        Grain::None => {
            map.insert("grain".into(), Value::String("none".into()));
        }
        Grain::Year => {
            if let Some(s) = task.range.start {
                map.insert("grain".into(), Value::String("year".into()));
                map.insert("start".into(), Value::String(format!("{:04}", s.year())));
            } else {
                map.insert("grain".into(), Value::String("none".into()));
            }
        }
        Grain::Month => {
            if let Some(s) = task.range.start {
                let e = task.range.end.unwrap_or(s);
                map.insert("grain".into(), Value::String("month".into()));
                map.insert(
                    "start".into(),
                    Value::String(format!("{:04}-{:02}", s.year(), s.month())),
                );
                map.insert(
                    "end".into(),
                    Value::String(format!("{:04}-{:02}", e.year(), e.month())),
                );
            } else {
                map.insert("grain".into(), Value::String("none".into()));
            }
        }
        Grain::Day => {
            if let Some(s) = task.range.start {
                let e = task.range.end.unwrap_or(s);
                map.insert("grain".into(), Value::String("day".into()));
                map.insert(
                    "start".into(),
                    Value::String(s.format("%Y-%m-%d").to_string()),
                );
                map.insert(
                    "end".into(),
                    Value::String(e.format("%Y-%m-%d").to_string()),
                );
            } else {
                map.insert("grain".into(), Value::String("none".into()));
            }
        }
        Grain::Time => {
            if let (Some(s), Some(st)) = (task.range.start, task.range.start_time.as_deref()) {
                map.insert("grain".into(), Value::String("time".into()));
                map.insert(
                    "start".into(),
                    Value::String(s.format("%Y-%m-%d").to_string()),
                );
                map.insert("startTime".into(), Value::String(st.to_owned()));
                if let Some(et) = task.range.end_time.as_deref() {
                    map.insert("endTime".into(), Value::String(et.to_owned()));
                }
            } else {
                map.insert("grain".into(), Value::String("none".into()));
            }
        }
    }
    let notes = clip_utf16(&task.notes, 200);
    if !notes.is_empty() {
        map.insert("notes".into(), Value::String(notes));
    }
    if let Some(color) = task
        .color
        .as_deref()
        .filter(|name| INKS.iter().any(|(k, _)| k == name))
    {
        map.insert("color".into(), Value::String(color.to_owned()));
    }
    if task.completed {
        map.insert("completed".into(), Value::Bool(true));
    }
    let cover = task
        .extra
        .get("cover")
        .and_then(Value::as_object)
        .and_then(|cover| {
            let mut out = Map::new();
            for key in ["title", "url", "sourceUrl", "sourceTitle", "kind"] {
                if let Some(value) = cover.get(key) {
                    out.insert(key.into(), value.clone());
                }
            }
            (!out.is_empty()).then_some(Value::Object(out))
        })
        .unwrap_or_else(|| json!({"title": title, "kind": "generated"}));
    map.insert("cover".into(), cover);
    if !task.children.is_empty() && depth < MAX_DEPTH {
        map.insert(
            "children".into(),
            Value::Array(
                task.children
                    .iter()
                    .map(|c| export_task_v1(c, depth + 1))
                    .collect(),
            ),
        );
    }
    Value::Object(map)
}

pub fn export_plan_v1(
    plan: &Plan,
    under_task_id: Option<&str>,
    generated_at: DateTime<FixedOffset>,
) -> Result<String, String> {
    let (under_titles, source_items): (Vec<String>, &[Task]) =
        if let Some(target_id) = under_task_id {
            let mut chain = Vec::new();
            if !ancestry(&plan.tasks, target_id, &mut chain) {
                return Err("找不到指定导出分支".into());
            }
            let target = chain.last().copied().ok_or("找不到指定导出分支")?;
            let trail = chain
                .iter()
                .map(|t| {
                    let s = clip_utf16(&t.title, 60);
                    if s.is_empty() { "未命名".into() } else { s }
                })
                .collect();
            (trail, &target.children)
        } else {
            (Vec::new(), &plan.tasks)
        };
    if source_items.is_empty() {
        return Err("所选范围暂无子事项可导出（标准 v1 时间线至少包含 1 个事项）".into());
    }
    let mut plan_obj = Map::new();
    let p_title = clip_utf16(&plan.title, 60);
    plan_obj.insert(
        "title".into(),
        Value::String(if p_title.is_empty() {
            "未命名大类".into()
        } else {
            p_title
        }),
    );
    let cat = crate::domain::planner::TimeCategory::from_name(&plan.category).name();
    plan_obj.insert("category".into(), Value::String(cat.into()));
    if INKS.iter().any(|(k, _)| *k == plan.color) {
        plan_obj.insert("color".into(), Value::String(plan.color.clone()));
    }
    let mut root = Map::new();
    root.insert("format".into(), Value::String(IMPORT_FORMAT.into()));
    root.insert("version".into(), Value::from(IMPORT_VERSION));
    root.insert("generator".into(), Value::String("super-timeline".into()));
    root.insert(
        "generatedAt".into(),
        Value::String(generated_at.to_rfc3339()),
    );
    root.insert("plan".into(), Value::Object(plan_obj));
    if !under_titles.is_empty() {
        root.insert(
            "under".into(),
            Value::Array(under_titles.into_iter().map(Value::String).collect()),
        );
    }
    root.insert(
        "items".into(),
        Value::Array(source_items.iter().map(|t| export_task_v1(t, 1)).collect()),
    );
    serde_json::to_string_pretty(&Value::Object(root)).map_err(|e| e.to_string())
}

fn decode(bytes: &[u8], allow_reply: bool) -> Result<ImportDocument, Vec<ImportProblem>> {
    let source = std::str::from_utf8(bytes)
        .map_err(|_| single_problem("", "文件不是 UTF-8 编码，请另存为 UTF-8 后再导入"))?;
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    if source.trim().is_empty() {
        return Err(single_problem(
            "",
            "没有内容：请选择文件，或者把文件内容粘贴进来",
        ));
    }
    let candidate = if allow_reply {
        json_candidate(source)
    } else {
        source
    };
    let value = serde_json::from_str(candidate).map_err(|err| {
        let location = if candidate.len() < source.len() {
            "回复里的 JSON "
        } else {
            ""
        };
        single_problem(
            "",
            format!("{location}第 {} 行不是有效的 JSON：{err}", err.line()),
        )
    })?;
    parse_document(&value)
}

fn json_candidate(source: &str) -> &str {
    if source.trim_start().starts_with(['{', '[']) {
        return source;
    }
    let mut rest = source;
    while let Some((_, fence)) = rest.split_once("```") {
        let Some((language, body)) = fence.split_once('\n') else {
            break;
        };
        let language = language.trim_end_matches([' ', '\t', '\r']);
        if !language.bytes().all(|b| b.is_ascii_alphabetic()) {
            rest = fence;
            continue;
        }
        let Some((body, after)) = body.split_once("```") else {
            break;
        };
        if body.trim_start().starts_with('{') {
            return body;
        }
        rest = after;
    }
    match (source.find('{'), source.rfind('}')) {
        (Some(first), Some(last)) if last > first => &source[first..=last],
        _ => source,
    }
}

fn problem(problems: &mut Vec<ImportProblem>, path: impl Into<String>, message: impl Into<String>) {
    problems.push(ImportProblem {
        path: path.into(),
        message: message.into(),
    });
}

fn single_problem(path: &str, message: impl Into<String>) -> Vec<ImportProblem> {
    let mut problems = Vec::new();
    problem(&mut problems, path, message);
    problems
}

fn known_fields(
    object: &Map<String, Value>,
    keys: &[&str],
    prefix: &str,
    problems: &mut Vec<ImportProblem>,
) {
    for key in object.keys().filter(|key| !keys.contains(&key.as_str())) {
        problem(
            problems,
            format!("{prefix}{key}"),
            "不认识这个字段，请删掉或改成标准字段名",
        );
    }
}

fn text(
    raw: &Value,
    path: &str,
    required: bool,
    limit: usize,
    problems: &mut Vec<ImportProblem>,
) -> String {
    if raw.is_null() && !required {
        return String::new();
    }
    let Some(s) = raw.as_str() else {
        problem(
            problems,
            path,
            if required {
                "必须是非空文字"
            } else {
                "必须是文字"
            },
        );
        return String::new();
    };
    let cleaned = s
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    if required && cleaned.is_empty() {
        problem(problems, path, "不能为空");
    }
    if cleaned.encode_utf16().count() > limit {
        problem(problems, path, format!("不能超过 {limit} 个字符"));
    }
    cleaned
}

fn parse_document(value: &Value) -> Result<ImportDocument, Vec<ImportProblem>> {
    let Some(root) = value.as_object() else {
        return Err(single_problem("", "文件最外层必须是一个 JSON 对象"));
    };
    let mut problems = Vec::new();
    known_fields(root, ROOT_KEYS, "", &mut problems);
    if value["format"].as_str() != Some(IMPORT_FORMAT) {
        problem(
            &mut problems,
            "format",
            format!("必须是 \"{IMPORT_FORMAT}\""),
        );
    }
    if value["version"].as_f64() != Some(f64::from(IMPORT_VERSION)) {
        problem(&mut problems, "version", format!("必须是 {IMPORT_VERSION}"));
    }
    let mut plan_title = String::new();
    let mut plan_category = None;
    let mut plan_color = None;
    let plan = &value["plan"];
    if let Some(fields) = plan.as_object() {
        known_fields(
            fields,
            &["title", "category", "color"],
            "plan.",
            &mut problems,
        );
        plan_title = text(&plan["title"], "plan.title", true, 60, &mut problems);
        if !plan["category"].is_null() {
            plan_category = match plan["category"].as_str() {
                Some("self" | "自我" | "自我时间") => Some("self"),
                Some("social" | "社会" | "社会时间") => Some("social"),
                Some("rest" | "休息" | "休息时间") => Some("rest"),
                _ => None,
            }
            .map(str::to_owned);
            if plan_category.is_none() {
                problem(
                    &mut problems,
                    "plan.category",
                    "只能是 self、social 或 rest",
                );
            }
        }
        plan_color = parse_ink(&plan["color"], "plan.color", false, &mut problems);
    } else {
        problem(&mut problems, "plan", "缺少大类：{\"title\": \"大类名称\"}");
    }
    let mut under = Vec::new();
    if let Some(path) = value["under"].as_array() {
        for (i, title) in path.iter().enumerate() {
            under.push(text(title, &format!("under[{i}]"), true, 60, &mut problems));
        }
    } else if !value["under"].is_null() {
        problem(
            &mut problems,
            "under",
            "必须是事项标题的数组，例如 [\"乌兰布统\", \"野鸭湖\"]",
        );
    }
    let mut count = 0;
    let items = if let Some(items) = value["items"].as_array().filter(|items| !items.is_empty()) {
        items
            .iter()
            .enumerate()
            .filter_map(|(i, value)| {
                parse_item(value, format!("items[{i}]"), 1, &mut count, &mut problems)
            })
            .collect()
    } else {
        problem(&mut problems, "items", "至少要有一个事项");
        Vec::new()
    };
    if count > MAX_ITEMS {
        problem(
            &mut problems,
            "items",
            format!("一个文件最多 {MAX_ITEMS} 项，现在有 {count} 项"),
        );
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let metadata = |key| value[key].as_str().unwrap_or_default().trim().to_owned();
    Ok(ImportDocument {
        plan_title,
        plan_category,
        plan_color,
        under,
        items,
        generator: metadata("generator"),
        about: metadata("about"),
    })
}

fn parse_ink(
    raw: &Value,
    path: &str,
    allow_auto: bool,
    problems: &mut Vec<ImportProblem>,
) -> Option<String> {
    if raw.is_null() || (allow_auto && raw.as_str() == Some("auto")) {
        return None;
    }
    let ink = raw
        .as_str()
        .filter(|name| INKS.iter().any(|(key, _)| key == name));
    if ink.is_none() {
        let suffix = if allow_auto {
            "，或者省略表示跟随上级"
        } else {
            ""
        };
        problem(problems, path, format!("{INK_HINT}{suffix}"));
    }
    ink.map(str::to_owned)
}

fn parse_item(
    value: &Value,
    path: String,
    depth: usize,
    count: &mut usize,
    problems: &mut Vec<ImportProblem>,
) -> Option<ImportItem> {
    *count += 1;
    let Some(object) = value.as_object() else {
        problem(problems, &path, "每个事项必须是一个 JSON 对象");
        return None;
    };
    let before = problems.len();
    known_fields(object, ITEM_KEYS, &format!("{path}."), problems);
    let title = text(
        &value["title"],
        &format!("{path}.title"),
        true,
        60,
        problems,
    );
    let label = if title.is_empty() {
        path.clone()
    } else {
        format!("{path}「{title}」")
    };
    let range = parse_range(value, &label, problems);
    let notes = text(
        &value["notes"],
        &format!("{label}.notes"),
        false,
        200,
        problems,
    );
    let color = parse_ink(&value["color"], &format!("{label}.color"), true, problems);
    let completed = value["completed"].as_bool().unwrap_or(false);
    if !value["completed"].is_null() && !value["completed"].is_boolean() {
        problem(
            problems,
            format!("{label}.completed"),
            "只能是 true 或 false",
        );
    }
    let cover = parse_cover(&value["cover"], &label, &title, problems);
    let mut children = Vec::new();
    match value["children"].as_array() {
        Some(items) if !items.is_empty() && depth >= MAX_DEPTH => {
            problem(
                problems,
                format!("{label}.children"),
                format!("最多 {MAX_DEPTH} 层"),
            );
        }
        Some(items) => {
            for (i, child) in items.iter().enumerate() {
                if let Some(item) = parse_item(
                    child,
                    format!("{path}.children[{i}]"),
                    depth + 1,
                    count,
                    problems,
                ) {
                    children.push(item);
                }
            }
        }
        None if !value["children"].is_null() => {
            problem(problems, format!("{label}.children"), "必须是事项数组");
        }
        None => {}
    }
    let range = range?;
    (problems.len() == before).then_some(ImportItem {
        path,
        title,
        range,
        notes,
        color,
        completed,
        cover,
        children,
    })
}

fn parse_cover(
    value: &Value,
    label: &str,
    title: &str,
    problems: &mut Vec<ImportProblem>,
) -> Value {
    let Some(object) = value.as_object() else {
        if value.is_null() {
            return json!({"title": title, "kind": "generated"});
        }
        problem(problems, format!("{label}.cover"), "必须是对象");
        return json!({"title": title, "kind": "generated"});
    };
    known_fields(
        object,
        &["title", "url", "sourceUrl", "sourceTitle", "kind"],
        &format!("{label}.cover."),
        problems,
    );
    let cover_title = text(
        &value["title"],
        &format!("{label}.cover.title"),
        true,
        80,
        problems,
    );
    let mut out = Map::new();
    out.insert(
        "title".into(),
        Value::String(if cover_title.is_empty() {
            title.to_owned()
        } else {
            cover_title
        }),
    );
    for key in ["url", "sourceUrl", "sourceTitle", "kind"] {
        if let Some(raw) = value.get(key).and_then(Value::as_str) {
            let clipped = clip_utf16(raw, 2048);
            if !clipped.is_empty() {
                out.insert(key.into(), Value::String(clipped));
            }
        } else if !value[key].is_null() {
            problem(problems, format!("{label}.cover.{key}"), "只能是字符串");
        }
    }
    Value::Object(out)
}

fn parse_range(value: &Value, path: &str, problems: &mut Vec<ImportProblem>) -> Option<Range> {
    let (grain, allowed) = match value["grain"].as_str() {
        Some("none") => (Grain::None, &[][..]),
        Some("year") => (Grain::Year, &["start"][..]),
        Some("month") => (Grain::Month, &["start", "end"][..]),
        Some("day") => (Grain::Day, &["start", "end"][..]),
        Some("time") => (Grain::Time, &["start", "startTime", "endTime"][..]),
        _ => {
            problem(
                problems,
                format!("{path}.grain"),
                "必须是 none、year、month、day、time 之一",
            );
            return None;
        }
    };
    let before = problems.len();
    for key in ["start", "end", "startTime", "endTime"] {
        if !value[key].is_null() && !allowed.contains(&key) {
            problem(
                problems,
                format!("{path}.{key}"),
                format!("{}事项不写 {key}", grain.label()),
            );
        }
    }
    let mut range = Range {
        grain,
        ..Range::default()
    };
    if grain == Grain::None {
        return (problems.len() == before).then_some(range);
    }
    let day = match grain {
        Grain::Year => parse_year(&value["start"]),
        Grain::Month => parse_date(&value["start"], true),
        _ => parse_date(&value["start"], false),
    };
    let Some(day) = day else {
        let hint = match grain {
            Grain::Year => "年份写成 \"2027\"",
            Grain::Month => "月份写成 \"2026-10\"",
            Grain::Time => "时刻所在的日期写成 \"2026-10-03\"",
            _ => "日期写成 \"2026-10-03\"，并且要是真实存在的日期",
        };
        problem(problems, format!("{path}.start"), hint);
        return None;
    };
    range.start = Some(day);
    range.end = Some(day);
    match grain {
        Grain::Year => {
            range.end = day.with_month(12).and_then(|date| date.with_day(31));
        }
        Grain::Month | Grain::Day => {
            let is_month = grain == Grain::Month;
            let last = if value["end"].is_null() {
                day
            } else {
                let Some(last) = parse_date(&value["end"], is_month) else {
                    let hint = if is_month {
                        "月份写成 \"2026-12\"，或者省略表示只有这一个月"
                    } else {
                        "日期写成 \"2026-10-07\"，或者省略表示只有这一天"
                    };
                    problem(problems, format!("{path}.end"), hint);
                    return None;
                };
                if last < day {
                    problem(problems, format!("{path}.end"), "结束不能早于开始");
                    return None;
                }
                last
            };
            range.end = Some(if is_month { month_end(last) } else { last });
        }
        Grain::Time => {
            let Some(first) = parse_minute(&value["startTime"]).filter(|time| *time < 1440) else {
                problem(
                    problems,
                    format!("{path}.startTime"),
                    "开始时刻写成 \"14:00\"（00:00—23:59）",
                );
                return None;
            };
            range.start_time = Some(clock(first));
            if !value["endTime"].is_null() {
                let Some(last) = parse_minute(&value["endTime"]) else {
                    problem(
                        problems,
                        format!("{path}.endTime"),
                        "结束时刻写成 \"16:30\"（最晚 24:00），或者省略表示只有开始时刻",
                    );
                    return None;
                };
                if last <= first {
                    problem(
                        problems,
                        format!("{path}.endTime"),
                        "结束时刻要晚于开始时刻，不能跨过午夜",
                    );
                    return None;
                }
                range.end_time = Some(clock(last));
            }
        }
        Grain::None => unreachable!(),
    }
    (problems.len() == before).then_some(range)
}

fn parse_year(value: &Value) -> Option<NaiveDate> {
    let year = match value.as_str().map(str::trim) {
        Some(s) if s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()) => s.parse().ok()?,
        _ => i32::try_from(value.as_i64()?)
            .ok()
            .filter(|y| (1000..=9999).contains(y))?,
    };
    (year > 0)
        .then(|| NaiveDate::from_ymd_opt(year, 1, 1))
        .flatten()
}

fn parse_date(value: &Value, is_month: bool) -> Option<NaiveDate> {
    let s = value.as_str()?.trim();
    let shape: &[u8] = if is_month { b"0000-00" } else { b"0000-00-00" };
    if !matches_shape(s, shape) {
        return None;
    }
    let year = s[..4].parse().ok().filter(|year| *year > 0)?;
    let month = s[5..7].parse().ok()?;
    let day = if is_month { 1 } else { s[8..].parse().ok()? };
    NaiveDate::from_ymd_opt(year, month, day)
}

fn parse_minute(value: &Value) -> Option<u32> {
    let s = value.as_str()?.trim();
    matches_shape(s, b"00:00").then(|| minute(s)).flatten()
}

fn matches_shape(s: &str, shape: &[u8]) -> bool {
    s.len() == shape.len()
        && s.bytes().zip(shape).all(|(c, expected)| {
            if *expected == b'0' {
                c.is_ascii_digit()
            } else {
                c == *expected
            }
        })
}

#[derive(Clone, Debug)]
pub struct PreparedImport {
    pub plan_title: String,
    pub parent_trail: Vec<String>,
    pub record: ImportRecord,
    original_plan: Option<Vec<u8>>,
    replacement: Plan,
}

impl PreparedImport {
    pub fn set_imported_at(&mut self, now: DateTime<FixedOffset>) {
        let stamp = now.to_rfc3339();
        self.record.imported_at.clone_from(&stamp);
        let mut pending: Vec<_> = self.replacement.tasks.iter_mut().collect();
        while let Some(task) = pending.pop() {
            if task.extra.get("importId").and_then(Value::as_str) == Some(self.record.id.as_str()) {
                task.extra
                    .insert("updatedAt".into(), Value::String(stamp.clone()));
            }
            pending.extend(&mut task.children);
        }
    }

    /// Apply to a candidate snapshot in the application transaction.
    pub fn apply(self, snapshot: &mut Snapshot) -> Result<(), String> {
        let changed = "导入预览后时间线已有修改，请重新预览";
        let mut matches = snapshot
            .timelines
            .iter()
            .enumerate()
            .filter(|(_, plan)| plan.title.trim() == self.plan_title.trim());
        let existing = matches.next();
        if matches.next().is_some()
            || snapshot.timeline_imports.iter().any(|stored| {
                stored
                    .parsed()
                    .is_some_and(|record| record.id == self.record.id)
            })
        {
            return Err(changed.into());
        }
        match (existing, self.original_plan) {
            (Some((i, existing)), Some(before))
                if serde_json::to_vec(existing).is_ok_and(|current| current == before) =>
            {
                snapshot.timelines[i] = self.replacement;
            }
            (None, None) => {
                let mut plan = self.replacement;
                plan.position = snapshot.timelines.len() as i32;
                snapshot.timelines.push(plan);
            }
            _ => return Err(changed.into()),
        }
        snapshot.timeline_imports.push(Stored::Parsed(self.record));
        Ok(())
    }
}

pub fn preview_import(
    snapshot: &Snapshot,
    document: &ImportDocument,
    now: DateTime<FixedOffset>,
    file_name: &str,
) -> Result<PreparedImport, Vec<ImportProblem>> {
    let mut matches = snapshot
        .timelines
        .iter()
        .filter(|plan| plan.title.trim() == document.plan_title);
    let existing = matches.next();
    if matches.next().is_some() {
        return Err(single_problem(
            "plan.title",
            format!(
                "有多个大类都叫「{}」，请先在时间线里改名",
                document.plan_title
            ),
        ));
    }
    if existing.is_none() && !document.under.is_empty() {
        return Err(single_problem(
            "under",
            format!(
                "大类「{}」还不存在，不能挂到「{}」下面",
                document.plan_title,
                document.under.join(" › ")
            ),
        ));
    }
    let mut ids = reserved_ids(snapshot);
    let mut serial = 0usize;
    let stamp = now.timestamp_micros();
    let mut new_id = |prefix: &str| loop {
        serial += 1;
        let id = format!("{prefix}-{stamp}-{serial}");
        if ids.insert(id.clone()) {
            break id;
        }
    };
    let import_id = new_id("import");
    let plan = existing.cloned().unwrap_or_else(|| Plan {
        id: new_id("timeline"),
        title: document.plan_title.clone(),
        color: document
            .plan_color
            .clone()
            .unwrap_or_else(|| free_ink(&snapshot.timelines)),
        position: snapshot.timelines.len() as i32,
        category: document
            .plan_category
            .clone()
            .unwrap_or_else(|| "self".into()),
        tasks: Vec::new(),
        extra: BTreeMap::new(),
    });
    let mut siblings = plan.tasks.as_slice();
    let mut parent_id = None;
    for (i, title) in document.under.iter().enumerate() {
        let mut found = siblings.iter().filter(|task| task.title.trim() == title);
        let parent = found.next();
        let location = if i == 0 {
            &plan.title
        } else {
            &document.under[i - 1]
        };
        if found.next().is_some() {
            return Err(single_problem(
                &format!("under[{i}]"),
                format!("在「{location}」下面有多个「{title}」，请先改名"),
            ));
        }
        let Some(parent) = parent else {
            return Err(single_problem(
                &format!("under[{i}]"),
                format!("在「{location}」下面找不到「{title}」"),
            ));
        };
        parent_id = Some(parent.id.clone());
        siblings = &parent.children;
    }
    let mut scratch = Snapshot {
        timelines: vec![plan],
        ..Snapshot::default()
    };
    let mut problems = Vec::new();
    let batch = ImportBatch {
        id: &import_id,
        now,
    };
    for item in &document.items {
        batch.insert(
            &mut scratch,
            item,
            parent_id.as_deref(),
            &mut new_id,
            &mut problems,
        );
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let replacement = scratch.timelines.remove(0);
    let mut parent_trail = Vec::new();
    if let Some(parent_id) = &parent_id {
        let mut path = Vec::new();
        ancestry(&replacement.tasks, parent_id, &mut path);
        parent_trail.extend(path.into_iter().map(|task| task.title.clone()));
    }
    let original_plan = existing
        .map(serde_json::to_vec)
        .transpose()
        .map_err(|err| single_problem("plan", err.to_string()))?;
    Ok(PreparedImport {
        plan_title: replacement.title.clone(),
        parent_trail,
        record: ImportRecord {
            id: import_id,
            imported_at: now.to_rfc3339(),
            plan_id: replacement.id.clone(),
            parent_id,
            created_plan: existing.is_none(),
            item_count: document.item_count(),
            file_name: file_name.into(),
            generator: document.generator.clone(),
            extra: BTreeMap::new(),
        },
        original_plan,
        replacement,
    })
}

fn reserved_ids(snapshot: &Snapshot) -> HashSet<String> {
    let mut ids = HashSet::new();
    for plan in &snapshot.timelines {
        ids.insert(plan.id.clone());
        let mut pending: Vec<_> = plan.tasks.iter().collect();
        while let Some(task) = pending.pop() {
            ids.insert(task.id.clone());
            pending.extend(&task.children);
        }
    }
    ids.extend(
        snapshot
            .timeline_imports
            .iter()
            .filter_map(Stored::parsed)
            .map(|r| r.id.clone()),
    );
    ids
}

fn free_ink(plans: &[Plan]) -> String {
    let used: HashSet<&str> = plans.iter().map(|plan| plan.color.as_str()).collect();
    INKS.iter()
        .find(|(name, _)| !used.contains(name))
        .unwrap_or(&INKS[plans.len() % INKS.len()])
        .0
        .into()
}

struct ImportBatch<'a> {
    id: &'a str,
    now: DateTime<FixedOffset>,
}

impl ImportBatch<'_> {
    fn insert(
        &self,
        scratch: &mut Snapshot,
        item: &ImportItem,
        parent: Option<&str>,
        new_id: &mut impl FnMut(&str) -> String,
        problems: &mut Vec<ImportProblem>,
    ) {
        let id = new_id("task");
        let task = Task {
            id: id.clone(),
            title: item.title.clone(),
            range: item.range.clone(),
            completed: item.completed,
            color: item.color.clone(),
            notes: item.notes.clone(),
            children: Vec::new(),
            extra: BTreeMap::from([
                ("importId".into(), Value::String(self.id.into())),
                ("cover".into(), item.cover.clone()),
            ]),
        };
        if let Err(message) = scratch.save_task_at(0, parent, task, self.now) {
            problem(
                problems,
                format!("{}「{}」", item.path, item.title),
                message,
            );
            return;
        }
        for child in &item.children {
            self.insert(scratch, child, Some(&id), new_id, problems);
        }
    }
}

pub fn undo_import(snapshot: &mut Snapshot, import_id: &str) -> bool {
    let Some(index) = snapshot
        .timeline_imports
        .iter()
        .position(|stored| stored.parsed().is_some_and(|record| record.id == import_id))
    else {
        return false;
    };
    let Stored::Parsed(record) = snapshot.timeline_imports.remove(index) else {
        unreachable!("only a parsed record matches the import ID");
    };
    if let Some(index) = snapshot
        .timelines
        .iter()
        .position(|plan| plan.id == record.plan_id)
    {
        let plan = &mut snapshot.timelines[index];
        remove_imported_tasks(&mut plan.tasks, import_id);
        if record.created_plan && plan.tasks.is_empty() {
            snapshot.timelines.remove(index);
        }
    }
    true
}

fn remove_imported_tasks(tasks: &mut Vec<Task>, import_id: &str) {
    tasks.retain_mut(|task| {
        if task.extra.get("importId").and_then(Value::as_str) == Some(import_id) {
            return false;
        }
        remove_imported_tasks(&mut task.children, import_id);
        true
    });
}

/// Verify tree rules without touching application data. An existing target path
/// has no time constraints in the checker and must be validated again in-app.
pub fn check_import(
    document: &ImportDocument,
    now: DateTime<FixedOffset>,
) -> Result<PreparedImport, Vec<ImportProblem>> {
    let mut snapshot = Snapshot::default();
    if !document.under.is_empty() {
        let mut tasks = Vec::new();
        for (i, title) in document.under.iter().enumerate().rev() {
            tasks = vec![Task {
                id: format!("scaffold-{i}"),
                title: title.clone(),
                range: Range::default(),
                completed: false,
                color: None,
                notes: String::new(),
                children: tasks,
                extra: BTreeMap::new(),
            }];
        }
        snapshot.timelines.push(Plan {
            id: "scaffold-plan".into(),
            title: document.plan_title.clone(),
            color: "coral".into(),
            position: 0,
            category: "self".into(),
            tasks,
            extra: BTreeMap::new(),
        });
    }
    preview_import(&snapshot, document, now, "")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn now() -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339("2026-09-24T13:10:00+08:00").unwrap()
    }

    fn import_value(items: Vec<Value>) -> Value {
        json!({
            "format": IMPORT_FORMAT,
            "version": IMPORT_VERSION,
            "plan": { "title": "出行", "category": "rest" },
            "items": items,
            "generator": "示例",
        })
    }

    #[test]
    fn every_imported_item_gets_a_cover_fallback() {
        let value = import_value(vec![json!({
            "title": "回顾一件事",
            "grain": "day",
            "start": "2026-09-24",
            "end": "2026-09-24"
        })]);
        let document = decode_import_file(value.to_string().as_bytes()).unwrap();
        let prepared = check_import(&document, now()).unwrap();
        assert_eq!(
            prepared.replacement.tasks[0].extra["cover"]["title"],
            "回顾一件事"
        );
        assert_eq!(
            prepared.replacement.tasks[0].extra["cover"]["kind"],
            "generated"
        );
    }

    #[test]
    fn dart_examples_and_agent_reply_pass_same_validation() {
        let trip = include_bytes!("../../../docs/import-export/examples/timeline-trip.json");
        let under = include_bytes!("../../../docs/import-export/examples/timeline-under.json");
        for bytes in [trip.as_slice(), under.as_slice()] {
            let plain = decode_import_file(bytes).unwrap();
            let reply = format!(
                "\u{feff}已整理。\n```json\n{}\n```\n可直接导入。",
                std::str::from_utf8(bytes).unwrap()
            );
            assert_eq!(
                decode_import(reply.as_bytes()).unwrap().item_count(),
                plain.item_count()
            );
            assert_eq!(
                check_import(&plain, now()).unwrap().record.item_count,
                plain.item_count()
            );
        }
    }

    #[test]
    fn reports_paths_and_enforces_import_count_and_depth_boundaries() {
        let items = vec![json!({"title":"准备","grain":"none"}); MAX_ITEMS];
        let mut full = import_value(items);
        assert_eq!(parse_document(&full).unwrap().item_count(), MAX_ITEMS);
        full["items"]
            .as_array_mut()
            .unwrap()
            .push(json!({"title":"另一项","grain":"none"}));
        assert!(
            parse_document(&full)
                .unwrap_err()
                .iter()
                .any(|p| p.path == "items")
        );

        fn depth(levels: usize) -> Value {
            (1..levels).fold(
                json!({"title":"末项", "grain":"none"}),
                |child, _| json!({"title":"上级", "grain":"none", "children":[child]}),
            )
        }
        assert!(parse_document(&import_value(vec![depth(MAX_DEPTH)])).is_ok());
        assert!(
            parse_document(&import_value(vec![depth(MAX_DEPTH + 1)]))
                .unwrap_err()
                .iter()
                .any(|p| p.message == "最多 12 层")
        );
        let errors = parse_document(&import_value(vec![
            json!({"title":"未定","grain":"none","start":"2027","typo":true}),
            json!({"title":"时刻","grain":"time","start":"2026-09-24","startTime":"24:00"}),
            json!({"title":"🕒".repeat(31),"grain":"none"}),
        ]))
        .unwrap_err();
        assert!(errors.iter().any(|p| p.path == "items[0].typo"));
        assert!(errors.iter().any(|p| p.path == "items[0]「未定」.start"));
        assert!(
            errors
                .iter()
                .any(|p| p.path == "items[1]「时刻」.startTime")
        );
        assert!(errors.iter().any(|p| p.path == "items[2].title"));
    }

    #[test]
    fn preview_is_atomic_and_undo_follows_import_ids_after_edit() {
        let mut state = Snapshot::default();
        let valid = json!({"title":"夜游","grain":"day","start":"2026-09-24","children":[
            {"title":"夜景","grain":"time","start":"2026-09-24","startTime":"23:00","endTime":"24:00"}
        ]});
        let invalid =
            json!({"title":"一级时刻","grain":"time","start":"2026-09-24","startTime":"23:00"});
        let doc = parse_document(&import_value(vec![valid.clone(), invalid])).unwrap();
        let failure = preview_import(&state, &doc, now(), "中文.json").unwrap_err();
        assert!(failure[0].path.starts_with("items[1]"));
        assert!(state.timelines.is_empty());
        assert!(state.timeline_imports.is_empty());

        let doc = parse_document(&import_value(vec![valid])).unwrap();
        let prepared = preview_import(&state, &doc, now(), "中文.json").unwrap();
        let stale = preview_import(&state, &doc, now(), "中文.json").unwrap();
        let import_id = prepared.record.id.clone();
        let record_time = prepared.record.imported_at.clone();
        prepared.apply(&mut state).unwrap();
        assert!(stale.apply(&mut state).is_err());
        assert_eq!(
            state.timeline_imports[0].parsed().unwrap().file_name,
            "中文.json"
        );
        assert_eq!(
            state.timeline_imports[0].parsed().unwrap().generator,
            "示例"
        );
        let mut imported = state.timelines[0].tasks[0].clone();
        let import_root = imported.id.clone();
        assert_eq!(imported.extra["updatedAt"], record_time);
        imported.title = "改名后".into();
        state.save_task_at(0, None, imported, now()).unwrap();
        let plain = |id: &str| Task {
            id: id.into(),
            title: id.into(),
            range: Range::default(),
            completed: false,
            color: None,
            notes: String::new(),
            children: Vec::new(),
            extra: BTreeMap::new(),
        };
        state
            .save_task_at(0, Some(&import_root), plain("后来添加的子项"), now())
            .unwrap();
        state
            .save_task_at(0, None, plain("其他根事项"), now())
            .unwrap();
        assert!(undo_import(&mut state, &import_id));
        assert!(state.task(&import_root).is_none());
        assert!(state.task("后来添加的子项").is_none());
        assert!(state.task("其他根事项").is_some());
        assert!(state.timeline_imports.is_empty());
        assert!(!undo_import(&mut state, &import_id));
    }

    #[test]
    fn exported_v1_timeline_passes_strict_file_validation_and_roundtrips() {
        let mut state = Snapshot::default();
        let tree = json!({
            "title": "年度创作",
            "grain": "year",
            "start": "2026",
            "notes": "第一行\n第二行",
            "color": "sky",
            "children": [{
                "title": "九月冲刺",
                "grain": "month",
                "start": "2026-09",
                "end": "2026-10",
                "children": [{
                    "title": "截稿日",
                    "grain": "day",
                    "start": "2026-09-24",
                    "end": "2026-09-24",
                    "children": [{
                        "title": "终审",
                        "grain": "time",
                        "start": "2026-09-24",
                        "startTime": "14:00",
                        "endTime": "16:00",
                        "completed": true
                    }]
                }]
            }]
        });
        let doc = parse_document(&import_value(vec![tree])).unwrap();
        preview_import(&state, &doc, now(), "init.json")
            .unwrap()
            .apply(&mut state)
            .unwrap();
        let json_out = super::export_plan_v1(&state.timelines[0], None, now()).unwrap();
        let reparsed = super::decode_import_file(json_out.as_bytes()).unwrap();
        let fresh = Snapshot::default();
        let checked = preview_import(&fresh, &reparsed, now(), "exported.json").unwrap();
        assert_eq!(checked.record.item_count, 4);
    }
}
