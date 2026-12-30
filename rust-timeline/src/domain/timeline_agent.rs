use crate::domain::planner::TimeCategory;
use crate::domain::timeline_import::{IMPORT_FORMAT, IMPORT_VERSION};
use crate::model::{Constraint, Grain, Plan, Snapshot, Task, ancestry, sorted};
use chrono::{DateTime, Datelike, FixedOffset, NaiveDate};
use serde_json::{Value, json};
use std::fmt::Write;

pub const AGENT_RULES: &str = include_str!("../../../assets/agent/timeline-rules.md");
const EXISTING_LIMIT: usize = 40;

#[derive(Clone, Debug)]
pub enum AgentTarget {
    NewPlan {
        title: String,
        category: TimeCategory,
        color: String,
    },
    Plan(String),
    Item(String),
}

#[derive(Clone, Debug)]
pub struct AgentBrief {
    pub scope: String,
    pub header: Value,
    pub window: String,
    pub grains: Vec<Grain>,
    pub existing: Vec<String>,
    pub existing_total: usize,
    pub file_stem: String,
    pub problems: Vec<String>,
}

impl AgentBrief {
    pub fn ready(&self) -> bool {
        self.problems.is_empty()
    }

    pub fn file_name(&self) -> String {
        format!("{}-时间线-任务.md", sanitized_stem(&self.file_stem))
    }
}

pub fn agent_brief(
    snapshot: &Snapshot,
    target: &AgentTarget,
    today: NaiveDate,
) -> Option<AgentBrief> {
    let mut brief = AgentBrief {
        scope: String::new(),
        header: json!({"format": IMPORT_FORMAT, "version": IMPORT_VERSION, "generator": ""}),
        window: String::new(),
        grains: Constraint::default().grains,
        existing: Vec::new(),
        existing_total: 0,
        file_stem: String::new(),
        problems: Vec::new(),
    };
    match target {
        AgentTarget::NewPlan {
            title,
            category,
            color,
        } => {
            let name = title.trim();
            if name.is_empty() {
                brief.problems.push("请给新大类起一个名称".into());
            }
            check_plan_title(&snapshot.timelines, name, true, &mut brief.problems);
            let color_label = match color.as_str() {
                "coral" => "珊瑚红",
                "sky" => "天蓝",
                "yellow" => "明黄",
                "green" => "草绿",
                "pink" => "柔粉",
                "blue" => "深蓝",
                "silver" => "银灰",
                _ => {
                    brief.problems.push("请选择七种时间线颜色之一".into());
                    color
                }
            };
            brief.header["plan"] = json!({
                "title": name,
                "category": category.name(),
                "color": color,
            });
            brief.scope = format!(
                "新建大类「{name}」（{} · {color_label}），内容作为它的一级事项",
                category.label()
            );
            brief.file_stem = name.into();
        }
        AgentTarget::Plan(id) => {
            let plan = snapshot.timelines.iter().find(|plan| plan.id == *id)?;
            let name = plan.title.trim();
            check_plan_title(&snapshot.timelines, name, false, &mut brief.problems);
            brief.header["plan"] = json!({ "title": name });
            brief.scope = format!("细化大类「{name}」，内容作为它的一级事项");
            brief.file_stem = name.into();
            brief.existing = describe_tasks(&plan.tasks, today);
            brief.existing_total = plan.tasks.len();
        }
        AgentTarget::Item(id) => {
            let plan_index = snapshot.plan_of(id)?;
            let plan = &snapshot.timelines[plan_index];
            let name = plan.title.trim();
            check_plan_title(&snapshot.timelines, name, false, &mut brief.problems);
            let mut chain = Vec::new();
            ancestry(&plan.tasks, id, &mut chain);
            let task = chain.last()?;
            let mut siblings = plan.tasks.as_slice();
            let mut titles = Vec::with_capacity(chain.len());
            for step in &chain {
                let title = step.title.trim();
                check_import_title(title, "事项", &mut brief.problems);
                let twins = siblings
                    .iter()
                    .filter(|task| task.title.trim() == title)
                    .count();
                if twins > 1 {
                    brief.problems.push(format!(
                        "「{title}」和同一层的 {} 个事项重名，导入时分不清，请先改名",
                        twins - 1
                    ));
                }
                titles.push(title);
                siblings = &step.children;
            }
            brief.header["plan"] = json!({ "title": name });
            brief.header["under"] = json!(titles);
            brief.scope = format!("细化「{name} › {}」，内容作为它的子项", titles.join(" › "));
            let window = snapshot.describe_constraint(plan_index, id, today);
            if !window.is_empty() {
                brief.window = format!("需要在 {window}");
            }
            brief.grains = snapshot.constraint(plan_index, Some(id)).grains;
            brief.file_stem = task.title.trim().into();
            brief.existing = describe_tasks(&task.children, today);
            brief.existing_total = task.children.len();
        }
    }
    Some(brief)
}

fn check_plan_title(plans: &[Plan], title: &str, creating: bool, problems: &mut Vec<String>) {
    if !creating || !title.is_empty() {
        check_import_title(title, "大类", problems);
    }
    let same = plans
        .iter()
        .filter(|plan| plan.title.trim() == title)
        .count();
    if creating && same == 1 {
        problems.push(format!(
            "已经有叫「{title}」的大类，导入时会并入它；想新建请换一个名称"
        ));
    } else if same > 1 {
        problems.push(format!(
            "有 {same} 个大类都叫「{title}」，导入时分不清，请先在时间线里改名"
        ));
    }
}

fn check_import_title(title: &str, object: &str, problems: &mut Vec<String>) {
    if title.is_empty() || title.encode_utf16().count() > 60 || title.contains(['\r', '\n']) {
        problems.push(format!(
            "{object}标题「{title}」需要为不超过 60 字符的单行文字，请先改名"
        ));
    }
}

fn describe_tasks(tasks: &[Task], today: NaiveDate) -> Vec<String> {
    sorted(tasks)
        .into_iter()
        .take(EXISTING_LIMIT)
        .map(|task| {
            let when = if task.range.grain == Grain::None {
                "未定".into()
            } else {
                task.range.editable_label(today)
            };
            let mut label = format!("{when}  {}", task.title);
            if !task.children.is_empty() {
                write!(label, "（{} 个子项）", count_descendants(&task.children)).unwrap();
            }
            label
        })
        .collect()
}

fn count_descendants(tasks: &[Task]) -> usize {
    tasks.len()
        + tasks
            .iter()
            .map(|task| count_descendants(&task.children))
            .sum::<usize>()
}

pub fn agent_task(brief: &AgentBrief, request: &str, now: DateTime<FixedOffset>) -> String {
    let mut starter = brief.header.clone();
    starter["items"] = json!([]);
    let starter = serde_json::to_string_pretty(&starter).expect("a JSON value is serializable");
    let grains = brief
        .grains
        .iter()
        .map(|grain| grain.label())
        .chain(["不设时间"])
        .collect::<Vec<_>>()
        .join("、");
    let mut task = format!(
        "# 超级时间线 · 生成任务\n\n我在用「超级时间线」规划时间。请按本文后半部分的《时间线生成规则》，为我生成一个可以直接导入的时间线文件（JSON）。每个事项都必须有 cover 对象，至少填写 cover.title。只有已核实的具体作品、地点或活动才配图，核对版本、季集和场次。填写原图直链 cover.url、出处页 cover.sourceUrl 和来源名 cover.sourceTitle。日常、工作或无法核实时仅填写标题，不用生成图、通用图或搜索缩略图。\n\n## 我要规划的内容\n\n{}\n\n## 放在哪里\n\n- {}。\n",
        request.trim(),
        brief.scope
    );
    if brief.window.is_empty() {
        writeln!(
            task,
            "- 这一层的事项可以是：{grains}（一级事项不能是时刻）。"
        )
        .unwrap();
    } else {
        writeln!(
            task,
            "- 时间范围：{}；这一层的事项可以是：{grains}。",
            brief.window
        )
        .unwrap();
    }
    if brief.existing.is_empty() {
        task.push_str("- 这里现在还没有事项。\n");
    } else {
        task.push_str("- 已有的事项（不要重复，可以围绕它们补充）：\n");
        for item in &brief.existing {
            writeln!(task, "  - {item}").unwrap();
        }
        if brief.existing_total > brief.existing.len() {
            writeln!(
                task,
                "  - ……另有 {} 项",
                brief.existing_total - brief.existing.len()
            )
            .unwrap();
        }
    }
    let date = now.date_naive();
    let weekdays = ["一", "二", "三", "四", "五", "六", "日"];
    let weekday = weekdays[date.weekday().num_days_from_monday() as usize];
    let offset = utc_offset(now.offset());
    let stem = sanitized_stem(&brief.file_stem);
    writeln!(
        task,
        "- 今天是 {date}（星期{weekday}），时区 {offset}。说到“下周”“明年”这类时间时以今天为准。日期和时刻都按这个时区写。\n\n## 文件开头（原样照抄，只填 generator 和 items）\n\n```json\n{starter}\n```\n\n## 交付\n\n- 能写文件时，保存为「{stem}-时间线.json」（UTF-8），并告诉我路径。不能写文件时，回复里只放一个 json 代码块。\n- 另外用几行文字告诉我一共几项、哪些信息还没确认、主要来源。\n- 我会在超级时间线的「导入」里选择这个文件，或者把你的回复粘贴进去。\n\n---\n\n{}",
        AGENT_RULES.trim()
    ).unwrap();
    task
}

fn utc_offset(offset: &FixedOffset) -> String {
    let seconds = offset.local_minus_utc();
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.abs() / 60;
    if minutes % 60 == 0 {
        format!("UTC{sign}{}", minutes / 60)
    } else {
        format!("UTC{sign}{}:{:02}", minutes / 60, minutes % 60)
    }
}

fn sanitized_stem(stem: &str) -> String {
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() {
        "时间线".into()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::timeline_import::{decode_import, preview_import};

    fn now() -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339("2026-09-24T13:10:00+08:00").unwrap()
    }

    fn sample() -> Snapshot {
        Snapshot::decode(include_str!("../../fixtures/d5-v6.json")).unwrap()
    }

    fn fill_starter(text: &str, item: Value) -> Vec<u8> {
        let starter = text
            .split_once("```json\n")
            .unwrap()
            .1
            .split_once("\n```")
            .unwrap()
            .0;
        let mut document: Value = serde_json::from_str(starter).unwrap();
        document["items"] = json!([item]);
        serde_json::to_vec(&document).unwrap()
    }

    #[test]
    fn all_three_targets_generate_importable_headers() {
        let snapshot = sample();
        let now = now();
        let cases = [
            (
                AgentTarget::NewPlan {
                    title: "2027 旅行".into(),
                    category: TimeCategory::Rest,
                    color: "pink".into(),
                },
                json!({"title":"四日旅行","grain":"day","start":"2027-04-02","end":"2027-04-05"}),
            ),
            (
                AgentTarget::Plan("c4".into()),
                json!({"title":"山地旅行","grain":"month","start":"2027-06"}),
            ),
            (
                AgentTarget::Item("day6".into()),
                json!({"title":"马术表演","grain":"time","start":"2026-09-25","startTime":"14:00","endTime":"15:30"}),
            ),
        ];
        for (target, item) in cases {
            let brief = agent_brief(&snapshot, &target, now.date_naive()).unwrap();
            assert!(brief.ready(), "{:?}", brief.problems);
            let text = agent_task(&brief, "  规划行程  ", now);
            assert!(text.contains("## 我要规划的内容\n\n规划行程\n"));
            assert!(text.contains("今天是 2026-09-24（星期四），时区 UTC+8"));
            assert!(text.ends_with(&format!("{}\n", AGENT_RULES.trim())));
            assert!(brief.file_name().ends_with("-时间线-任务.md"));
            let doc = decode_import(&fill_starter(&text, item)).unwrap();
            let result = preview_import(&snapshot, &doc, now, "").unwrap();
            assert_eq!(result.record.item_count, 1);
            assert_eq!(
                result.record.created_plan,
                matches!(target, AgentTarget::NewPlan { .. })
            );
        }
    }

    #[test]
    fn point_bounds_and_ambiguous_titles_have_context() {
        let mut snapshot = sample();
        let today = now().date_naive();
        let brief = agent_brief(&snapshot, &AgentTarget::Item("sunset".into()), today).unwrap();
        assert_eq!(brief.window, "需要在 18:07 之后，「篝火晚会」20:30 之前");
        assert_eq!(brief.grains, [Grain::Time]);
        assert_eq!(
            brief.header["under"],
            json!(["近江八景", "濑田桥 · 琵琶湖", "濑田桥日落"])
        );
        let duplicate = snapshot.timelines[3].clone();
        snapshot.timelines.push(duplicate);
        let brief = agent_brief(&snapshot, &AgentTarget::Plan("c4".into()), today).unwrap();
        assert!(!brief.ready());
        assert!(brief.problems[0].contains("有 2 个大类"));
    }
}
