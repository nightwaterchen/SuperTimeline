use crate::domain::planner::TimeCategory;
use crate::model::{Grain, Plan, Range, Snapshot, Task, clock, month_end, remove};
use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, NaiveDateTime, TimeDelta, Timelike};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectionLayer {
    Timed,
    AllDay,
    Months,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScheduleTimelineLink {
    pub task_id: String,
    pub plan_id: String,
    pub plan_title: String,
    pub path: Vec<String>,
    pub range: Range,
    pub ink: String,
    pub descendant_count: usize,
}

/// A read-model entry. The authoritative task stays in `Snapshot::timelines`.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectedSchedule {
    pub id: String,
    pub title: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub category: TimeCategory,
    pub notes: String,
    pub completed: bool,
    pub layer: ProjectionLayer,
    pub link: ScheduleTimelineLink,
}

impl ProjectedSchedule {
    pub fn minutes_in(&self, start: NaiveDateTime, end: NaiveDateTime) -> i64 {
        if self.layer == ProjectionLayer::Timed && self.link.range.last_minute().is_some() {
            (self.end.min(end) - self.start.max(start))
                .num_minutes()
                .max(0)
        } else {
            0
        }
    }
}

pub fn project_range(
    plans: &[Plan],
    start: NaiveDateTime,
    end: NaiveDateTime,
    layers: &[ProjectionLayer],
) -> Vec<ProjectedSchedule> {
    if end <= start || layers.is_empty() {
        return Vec::new();
    }
    let mut output = Vec::new();
    let first_day = start.date();
    let last_day = (end - TimeDelta::nanoseconds(1)).date();
    visit(plans, |node| {
        let range = &node.task.range;
        let (Some(first), Some(last)) = (range.start, range.end) else {
            return;
        };
        let until = if range.overnight() {
            last.succ_opt().unwrap_or(last)
        } else {
            last
        };
        if first > last_day || until < first_day {
            return;
        }
        match range.grain {
            Grain::Day if range.start_time.is_some() => {
                if !layers.contains(&ProjectionLayer::Timed) {
                    return;
                }
                let Some(from) = at(first, range.first_minute()) else {
                    return;
                };
                let to = range
                    .last_minute()
                    .and_then(|m| at(until, m))
                    .unwrap_or(from);
                if (from == to && start <= from && from < end) || (from < end && start < to) {
                    output.push(node.project(from, to, ProjectionLayer::Timed));
                }
            }
            Grain::Time if layers.contains(&ProjectionLayer::Timed) => {
                let Some(from) = at(first, range.first_minute()) else {
                    return;
                };
                let to = match range.last_minute() {
                    Some(minute) => at(first, minute).unwrap_or(from),
                    None => from,
                };
                let overlaps = if from == to {
                    start <= from && from < end
                } else {
                    from < end && start < to
                };
                if overlaps {
                    output.push(node.project(from, to, ProjectionLayer::Timed));
                }
            }
            Grain::Day if layers.contains(&ProjectionLayer::AllDay) => {
                if let Some((from, to)) = day_interval(first, last)
                    && from < end
                    && start < to
                {
                    output.push(node.project(from, to, ProjectionLayer::AllDay));
                }
            }
            Grain::Month if layers.contains(&ProjectionLayer::Months) => {
                let Some(mut month) = first.max(first_day).with_day(1) else {
                    return;
                };
                let last = last.min(last_day);
                let template = node.project(start, end, ProjectionLayer::Months);
                while month <= last {
                    let Some((from, to)) = day_interval(month, month_end(month)) else {
                        break;
                    };
                    if from < end && start < to {
                        let mut item = template.clone();
                        item.id = format!("{}@{}", item.id, month.format("%Y-%m"));
                        item.start = from;
                        item.end = to;
                        output.push(item);
                    }
                    month = to.date();
                }
            }
            _ => {}
        }
    });
    output.sort_by_key(|item| item.start);
    output
}

/// Month grid cells show date and month ranges at their first day.
pub fn project_month_cell(plans: &[Plan], date: NaiveDate) -> Vec<ProjectedSchedule> {
    let mut output = Vec::new();
    visit(plans, |node| {
        let range = &node.task.range;
        let layer = match range.grain {
            Grain::Day => ProjectionLayer::AllDay,
            Grain::Month => ProjectionLayer::Months,
            _ => return,
        };
        if range.start == Some(date)
            && let Some((from, to)) = range.end.and_then(|last| day_interval(date, last))
        {
            output.push(node.project(from, to, layer));
        }
    });
    output
}

fn at(day: NaiveDate, minute: u32) -> Option<NaiveDateTime> {
    if minute == 1440 {
        day.succ_opt()?.and_hms_opt(0, 0, 0)
    } else {
        day.and_hms_opt(minute / 60, minute % 60, 0)
    }
}

fn day_interval(first: NaiveDate, last: NaiveDate) -> Option<(NaiveDateTime, NaiveDateTime)> {
    Some((at(first, 0)?, at(last, 1440)?))
}

struct Node<'a> {
    plan: &'a Plan,
    task: &'a Task,
    ancestors: &'a [&'a str],
    ink: &'a str,
}

impl Node<'_> {
    fn project(
        &self,
        start: NaiveDateTime,
        end: NaiveDateTime,
        layer: ProjectionLayer,
    ) -> ProjectedSchedule {
        ProjectedSchedule {
            id: format!("timeline:{}", self.task.id),
            title: self.task.title.clone(),
            start,
            end,
            category: TimeCategory::from_name(&self.plan.category),
            notes: self.task.notes.clone(),
            completed: self.task.completed,
            layer,
            link: ScheduleTimelineLink {
                task_id: self.task.id.clone(),
                plan_id: self.plan.id.clone(),
                plan_title: self.plan.title.clone(),
                path: self.ancestors.iter().map(|title| (*title).into()).collect(),
                range: self.task.range.clone(),
                ink: self.ink.into(),
                descendant_count: count_descendants(self.task),
            },
        }
    }
}

fn count_descendants(task: &Task) -> usize {
    task.children
        .iter()
        .map(|child| 1 + count_descendants(child))
        .sum()
}

fn visit(plans: &[Plan], mut accept: impl FnMut(Node<'_>)) {
    fn descend<'a>(
        plan: &'a Plan,
        tasks: &'a [Task],
        ancestors: &mut Vec<&'a str>,
        inherited_ink: &'a str,
        accept: &mut impl FnMut(Node<'_>),
    ) {
        for task in tasks {
            let ink = task.color.as_deref().unwrap_or(inherited_ink);
            accept(Node {
                plan,
                task,
                ancestors,
                ink,
            });
            ancestors.push(&task.title);
            descend(plan, &task.children, ancestors, ink, accept);
            ancestors.pop();
        }
    }
    let mut ancestors = Vec::new();
    for plan in plans {
        descend(plan, &plan.tasks, &mut ancestors, &plan.color, &mut accept);
    }
}

#[derive(Clone, Debug)]
pub struct ProjectionEdit {
    pub title: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub notes: String,
    pub category: TimeCategory,
}

impl From<&ProjectedSchedule> for ProjectionEdit {
    fn from(item: &ProjectedSchedule) -> Self {
        Self {
            title: item.title.clone(),
            start: item.start,
            end: item.end,
            notes: item.notes.clone(),
            category: item.category,
        }
    }
}

pub fn edit_projection(
    snapshot: &mut Snapshot,
    link: &ScheduleTimelineLink,
    edit: ProjectionEdit,
    now: DateTime<FixedOffset>,
) -> Result<(), String> {
    let plan = projection_plan(snapshot, link)?;
    let category = TimeCategory::from_name(&snapshot.timelines[plan].category);
    if edit.category != category {
        return Err(format!(
            "时间线事项的类别跟随大类「{}」，请在时间线里修改大类",
            snapshot.timelines[plan].title
        ));
    }
    let mut task = snapshot
        .task(&link.task_id)
        .ok_or("找不到时间线事项")?
        .clone();
    task.range = range_from_edit(&task.range, edit.start, edit.end)?;
    task.title = edit.title;
    task.notes = edit.notes;
    snapshot.save_task_at(plan, None, task, now)
}

/// The horizontal extent of a timed week-grid card must remain one day.
pub fn edit_projection_week_range(
    snapshot: &mut Snapshot,
    link: &ScheduleTimelineLink,
    edit: ProjectionEdit,
    dates: &[NaiveDate],
    now: DateTime<FixedOffset>,
) -> Result<(), String> {
    if dates.len() != 1 || dates[0] != edit.start.date() {
        return Err("时间线事项只在一天之内，不能拆到多天".into());
    }
    edit_projection(snapshot, link, edit, now)
}

pub fn set_projection_completed(
    snapshot: &mut Snapshot,
    link: &ScheduleTimelineLink,
    completed: bool,
    now: DateTime<FixedOffset>,
) -> Result<(), String> {
    let plan = projection_plan(snapshot, link)?;
    let mut task = snapshot
        .task(&link.task_id)
        .ok_or("找不到时间线事项")?
        .clone();
    task.completed = completed;
    snapshot.save_task_at(plan, None, task, now)
}

pub fn delete_projection(
    snapshot: &mut Snapshot,
    link: &ScheduleTimelineLink,
) -> Result<(), String> {
    let plan = projection_plan(snapshot, link)?;
    remove(&mut snapshot.timelines[plan].tasks, &link.task_id)
        .then_some(())
        .ok_or_else(|| "找不到时间线事项".into())
}

fn projection_plan(snapshot: &Snapshot, link: &ScheduleTimelineLink) -> Result<usize, String> {
    snapshot
        .plan_of(&link.task_id)
        .filter(|i| snapshot.timelines[*i].id == link.plan_id)
        .ok_or_else(|| "找不到时间线事项".into())
}

fn range_from_edit(
    original: &Range,
    start: NaiveDateTime,
    end: NaiveDateTime,
) -> Result<Range, String> {
    let first = start.date();
    match original.grain {
        Grain::Time => {
            let start_time = clock(start.hour() * 60 + start.minute());
            let end_time = if end <= start {
                None
            } else if end.date() == first {
                Some(clock(end.hour() * 60 + end.minute()))
            } else if Some(end.date()) == first.succ_opt() && end.time() == chrono::NaiveTime::MIN {
                Some(clock(1440))
            } else {
                return Err("时间线事项的时刻不能跨过午夜".into());
            };
            Ok(Range {
                grain: Grain::Time,
                start: Some(first),
                end: Some(first),
                start_time: Some(start_time),
                end_time,
                via_week: false,
            })
        }
        Grain::Day if original.start_time.is_some() => {
            if end - start > TimeDelta::days(1) {
                return Err("时间线事项的时刻不能超过一天".into());
            }
            Ok(Range {
                grain: Grain::Day,
                start: Some(first),
                end: Some(first),
                start_time: Some(clock(start.hour() * 60 + start.minute())),
                end_time: (end > start).then(|| {
                    let m = end.hour() * 60 + end.minute();
                    clock(if m == 0 { 1440 } else { m })
                }),
                via_week: false,
            })
        }
        Grain::Day => {
            let last = if end > start {
                (end - TimeDelta::nanoseconds(1)).date()
            } else {
                first
            };
            if original.start == Some(first) && original.end == Some(last) {
                return Ok(original.clone());
            }
            Ok(Range {
                grain: Grain::Day,
                start: Some(first),
                end: Some(last),
                ..Range::default()
            })
        }
        _ => Ok(original.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::timeline_import::{decode_import, preview_import};

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn local(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    fn now() -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339("2026-09-24T13:10:00+08:00").unwrap()
    }

    fn source() -> Snapshot {
        let doc = decode_import(r#"{
          "format":"super-timeline/timeline","version":1,
          "plan":{"title":"出行","category":"rest","color":"sky"},
          "items":[
            {"title":"季度","grain":"month","start":"2026-10","end":"2026-12"},
            {"title":"休假","grain":"day","start":"2026-09-23","end":"2026-09-27","children":[
              {"title":"单日","grain":"day","start":"2026-09-24","color":"blue","children":[
                {"title":"夜游","grain":"time","start":"2026-09-24","startTime":"23:00","endTime":"24:00"},
                {"title":"出发","grain":"time","start":"2026-09-24","startTime":"22:30"}
              ]}
            ]},
            {"title":"仅年份","grain":"year","start":"2026"},
            {"title":"未定","grain":"none"}
          ]
        }"#.as_bytes()).unwrap();
        let mut snapshot = Snapshot::default();
        preview_import(&snapshot, &doc, now(), "")
            .unwrap()
            .apply(&mut snapshot)
            .unwrap();
        snapshot
    }

    #[test]
    fn projections_cover_half_open_layers_and_only_timed_ranges_count() {
        let snapshot = source();
        let start = local("2026-09-24 00:00");
        let end = local("2026-09-25 00:00");
        let items = project_range(&snapshot.timelines, start, end, &[ProjectionLayer::Timed]);
        assert_eq!(
            items
                .iter()
                .map(|item| item.title.as_str())
                .collect::<Vec<_>>(),
            ["出发", "夜游"]
        );
        assert_eq!(items[0].minutes_in(start, end), 0);
        assert_eq!(items[1].minutes_in(local("2026-09-24 23:20"), end), 40);
        assert_eq!(items[1].end, end);
        assert_eq!(items[1].link.ink, "blue");
        assert_eq!(items[1].category, TimeCategory::Rest);
        assert_eq!(items[1].link.path, ["休假", "单日"]);
        assert!(
            project_range(
                &snapshot.timelines,
                end,
                end + TimeDelta::days(1),
                &[ProjectionLayer::Timed]
            )
            .is_empty()
        );
        let all_day = project_range(&snapshot.timelines, start, end, &[ProjectionLayer::AllDay]);
        assert_eq!(all_day.len(), 2);
        assert_eq!(all_day[0].end, local("2026-09-28 00:00"));
        assert_eq!(all_day[0].minutes_in(start, end), 0);
        assert_eq!(
            project_month_cell(&snapshot.timelines, date("2026-09-24"))[0].title,
            "单日"
        );
        assert!(project_month_cell(&snapshot.timelines, date("2026-09-25")).is_empty());
        assert_eq!(
            project_month_cell(&snapshot.timelines, date("2026-10-01"))[0].title,
            "季度"
        );
    }

    #[test]
    fn months_have_distinct_ids_and_edit_the_same_task() {
        let mut snapshot = source();
        let start = local("2026-01-01 00:00");
        let end = local("2027-01-01 00:00");
        let months = project_range(&snapshot.timelines, start, end, &[ProjectionLayer::Months]);
        assert_eq!(months.len(), 3);
        assert!(months[0].id.ends_with("@2026-10"));
        assert!(months[1].id.ends_with("@2026-11"));
        assert_eq!(months[0].link.task_id, months[1].link.task_id);
        let mut edit = ProjectionEdit::from(&months[1]);
        edit.title = "改名".into();
        edit.start = start;
        edit.end = end;
        edit_projection(&mut snapshot, &months[1].link, edit, now()).unwrap();
        let changed = project_range(&snapshot.timelines, start, end, &[ProjectionLayer::Months]);
        assert_eq!(changed.len(), 3);
        assert!(changed.iter().all(|item| item.title == "改名"));
        assert!(snapshot.schedules.is_empty());
    }

    #[test]
    fn invalid_edits_do_not_write_and_completion_and_deletion_target_the_original() {
        let mut snapshot = source();
        let start = local("2026-09-24 00:00");
        let end = local("2026-09-25 00:00");
        let timed = project_range(&snapshot.timelines, start, end, &[ProjectionLayer::Timed]);
        let point = &timed[1];
        let before = serde_json::to_value(&snapshot).unwrap();
        let mut edit = ProjectionEdit::from(point);
        edit.end += TimeDelta::minutes(1);
        assert!(edit_projection(&mut snapshot, &point.link, edit, now()).is_err());
        let mut edit = ProjectionEdit::from(point);
        edit.category = TimeCategory::Social;
        assert!(edit_projection(&mut snapshot, &point.link, edit, now()).is_err());
        assert!(
            edit_projection_week_range(
                &mut snapshot,
                &point.link,
                ProjectionEdit::from(point),
                &[start.date(), end.date()],
                now(),
            )
            .is_err()
        );
        assert_eq!(serde_json::to_value(&snapshot).unwrap(), before);
        let mut edit = ProjectionEdit::from(point);
        edit.start = local("2026-09-24 23:15");
        edit_projection(&mut snapshot, &point.link, edit, now()).unwrap();
        assert_eq!(
            snapshot
                .task(&point.link.task_id)
                .unwrap()
                .range
                .first_minute(),
            23 * 60 + 15
        );
        set_projection_completed(&mut snapshot, &point.link, true, now()).unwrap();
        assert!(snapshot.task(&point.link.task_id).unwrap().completed);
        delete_projection(&mut snapshot, &point.link).unwrap();
        assert!(snapshot.task(&point.link.task_id).is_none());
        assert!(snapshot.schedules.is_empty());
    }
}
