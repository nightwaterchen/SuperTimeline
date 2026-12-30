use super::{
    Schedule, ScheduleSpan, midnight, minute_precision, month_week, start_of_week, weekday_number,
};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};
use std::collections::BTreeSet;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleChangeScope {
    Occurrence,
    FromThisDate,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleDeleteScope {
    Occurrence,
    FromThisDate,
    All,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleChange {
    pub updated: Option<Schedule>,
    pub added: Option<Schedule>,
}

impl ScheduleChange {
    fn update(schedule: Schedule) -> Self {
        Self {
            updated: Some(schedule),
            added: None,
        }
    }

    fn remove() -> Self {
        Self {
            updated: None,
            added: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlannerError {
    InvalidId,
    EmptyTitle,
    InvalidTimeRange,
    InvalidRecurrence,
    MissingOccurrence,
    InvalidWeekRange,
}

impl fmt::Display for PlannerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidId => "日程编号为空或属于时间线事项",
            Self::EmptyTitle => "请填写日程标题",
            Self::InvalidTimeRange => "结束时刻必须晚于开始时刻",
            Self::InvalidRecurrence => "日程的重复规则无效",
            Self::MissingOccurrence => "此日程在选定日期已不存在",
            Self::InvalidWeekRange => "周日程范围必须位于同一周",
        };
        f.write_str(message)
    }
}

impl std::error::Error for PlannerError {}

impl Schedule {
    pub fn validate(&self) -> Result<(), PlannerError> {
        if self.id.trim().is_empty() || self.id.starts_with("timeline:") {
            return Err(PlannerError::InvalidId);
        }
        validate_edit(self)?;
        if self.weekdays.iter().any(|day| !(1..=7).contains(day))
            || self.month_weeks.iter().any(|week| !(1..=5).contains(week))
            || self.months.iter().any(|month| !(1..=12).contains(month))
            || self.rule_end() < self.rule_start()
        {
            return Err(PlannerError::InvalidRecurrence);
        }
        Ok(())
    }

    pub fn replace_occurrence(
        &self,
        date: NaiveDate,
        replacement: &Schedule,
        scope: ScheduleChangeScope,
    ) -> Result<ScheduleChange, PlannerError> {
        self.require_occurrence(date)?;
        validate_edit(replacement)?;
        if !self.is_series() {
            let mut updated = self.with_edit(replacement);
            updated.start = replacement.start;
            updated.end = replacement.end;
            updated.completed = replacement.completed;
            return Ok(ScheduleChange::update(updated));
        }
        if scope == ScheduleChangeScope::All {
            return self.replace_series(date, replacement);
        }
        if scope == ScheduleChangeScope::FromThisDate {
            if date <= self.rule_start() {
                return self.replace_series(date, replacement);
            }
            let mut source = self.clone();
            if let Some(cutoff) = date.pred_opt() {
                source.recurrence_end = Some(midnight(cutoff));
                let before_cutoff =
                    |key: &String| key.parse::<NaiveDate>().map_or(true, |saved| saved < date);
                source.excluded_dates.retain(before_cutoff);
                source.completed_dates.retain(before_cutoff);
            }
            let mut split = self.with_edit(replacement);
            split.id = format!("{}-from-{date}", self.id);
            split.start = replacement.start;
            split.end = replacement.end;
            split.repeats = replacement.repeats;
            split.span = replacement.span;
            split.repeat_day_scope = replacement.repeat_day_scope;
            split.weekdays =
                if replacement.weekdays != self.weekdays || replacement.span != self.span {
                    replacement.weekdays.clone()
                } else {
                    replace_selector(
                        &self.weekdays,
                        weekday_number(date),
                        weekday_number(replacement.start.date()),
                    )
                };
            split.month_weeks =
                if replacement.month_weeks != self.month_weeks || replacement.span != self.span {
                    replacement.month_weeks.clone()
                } else {
                    self.month_weeks.clone()
                };
            split.months = if replacement.months != self.months || replacement.span != self.span {
                replacement.months.clone()
            } else {
                self.months.clone()
            };
            split.recurrence_start = split.repeats.then(|| midnight(replacement.start.date()));
            split.recurrence_end = if split.repeats {
                self.recurrence_end
            } else {
                None
            };
            let from_cutoff =
                |key: &String| key.parse::<NaiveDate>().is_ok_and(|saved| saved >= date);
            split.excluded_dates.retain(from_cutoff);
            split.completed_dates.retain(from_cutoff);
            split.completed = replacement.completed;
            let day_key = replacement.start.date().to_string();
            if replacement.completed {
                if !split.completed_dates.contains(&day_key) {
                    split.completed_dates.push(day_key);
                }
            } else {
                split.completed_dates.retain(|k| k != &day_key);
            }
            split.extra.clone_from(&replacement.extra);
            return Ok(ScheduleChange {
                updated: Some(source),
                added: Some(split),
            });
        }

        let mut source = self.clone();
        add_date(&mut source.excluded_dates, date);
        let standalone = new_override(
            replacement,
            format!("{}@{date}", self.id),
            replacement.start,
            replacement.end,
        );
        Ok(ScheduleChange {
            updated: Some(source),
            added: Some(standalone),
        })
    }

    pub fn replace_range(
        &self,
        dates: &[NaiveDate],
        replacement: &Schedule,
        replacement_dates: &[NaiveDate],
        scope: ScheduleChangeScope,
    ) -> Result<ScheduleChange, PlannerError> {
        if dates.is_empty() {
            return Err(PlannerError::MissingOccurrence);
        }
        for &date in dates {
            self.require_occurrence(date)?;
        }
        validate_edit(replacement)?;

        let dates_to_use = replacement_dates.iter().copied().collect::<BTreeSet<_>>();
        let Some(&first) = dates_to_use.first() else {
            return Err(PlannerError::InvalidWeekRange);
        };
        if dates_to_use
            .iter()
            .any(|date| start_of_week(*date) != start_of_week(first))
        {
            return Err(PlannerError::InvalidWeekRange);
        }
        let weekdays = dates_to_use
            .into_iter()
            .map(weekday_number)
            .collect::<BTreeSet<_>>();
        let duration = replacement.end - replacement.start;
        let start = first.and_time(minute_precision(replacement.start.time()));
        let end = checked_end(start, duration)?;

        if !self.is_series() {
            let mut updated = self.with_edit(replacement);
            updated.start = start;
            updated.end = end;
            updated.completed = replacement.completed;
            if weekdays.len() > 1 {
                set_week_range(&mut updated, first, weekdays);
            }
            return Ok(ScheduleChange::update(updated));
        }

        if scope == ScheduleChangeScope::All {
            if self.span != ScheduleSpan::Week && weekdays.len() == 1 && dates.len() == 1 {
                let mut edit = replacement.clone();
                edit.start = start;
                edit.end = end;
                return self.replace_series(dates[0], &edit);
            }
            if self.span != ScheduleSpan::Week {
                return Err(PlannerError::InvalidWeekRange);
            }
            let original_weekdays = dates
                .iter()
                .copied()
                .map(weekday_number)
                .collect::<BTreeSet<_>>();
            let existing = if self.weekdays.is_empty() {
                vec![weekday_number(self.start.date())]
            } else {
                self.weekdays.clone()
            };
            let new_weekdays = existing
                .into_iter()
                .filter(|day| !original_weekdays.contains(day))
                .chain(weekdays)
                .collect::<BTreeSet<_>>();
            let mut updated = self.with_edit(replacement);
            updated.weekdays = new_weekdays.into_iter().collect();
            updated.start = if self.repeats {
                self.start.date().and_time(start.time())
            } else {
                start
            };
            updated.end = checked_end(updated.start, duration)?;
            if first < self.rule_start() {
                updated.recurrence_start = Some(midnight(first));
            }
            return Ok(ScheduleChange::update(updated));
        }

        let mut source = self.clone();
        for &date in dates {
            add_date(&mut source.excluded_dates, date);
        }
        let mut override_item = new_override(
            replacement,
            format!("{}-range-{first}", self.id),
            start,
            end,
        );
        if weekdays.len() > 1 {
            set_week_range(&mut override_item, first, weekdays);
        }
        Ok(ScheduleChange {
            updated: Some(source),
            added: Some(override_item),
        })
    }

    pub fn toggle_occurrence(&self, date: NaiveDate) -> Result<ScheduleChange, PlannerError> {
        self.require_occurrence(date)?;
        let mut updated = self.clone();
        if self.is_series() {
            let key = date.to_string();
            if updated.completed_dates.contains(&key) {
                updated
                    .completed_dates
                    .retain(|completed| completed != &key);
            } else {
                updated.completed_dates.push(key);
            }
        } else {
            updated.completed = !self.completed;
        }
        Ok(ScheduleChange::update(updated))
    }

    pub fn delete_occurrence(
        &self,
        date: NaiveDate,
        scope: ScheduleDeleteScope,
    ) -> Result<ScheduleChange, PlannerError> {
        self.require_occurrence(date)?;
        if !self.is_series() || scope == ScheduleDeleteScope::All {
            return Ok(ScheduleChange::remove());
        }

        let mut updated = self.clone();
        if scope == ScheduleDeleteScope::Occurrence {
            add_date(&mut updated.excluded_dates, date);
        } else if date <= self.rule_start() {
            return Ok(ScheduleChange::remove());
        } else if let Some(cutoff) = date.pred_opt() {
            updated.recurrence_end = Some(midnight(cutoff));
            let before_cutoff =
                |key: &String| key.parse::<NaiveDate>().map_or(true, |saved| saved < date);
            updated.excluded_dates.retain(before_cutoff);
            updated.completed_dates.retain(before_cutoff);
        }
        Ok(ScheduleChange::update(updated))
    }

    fn with_edit(&self, replacement: &Schedule) -> Self {
        let mut updated = self.clone();
        updated.title.clone_from(&replacement.title);
        updated.category = replacement.category;
        updated.notes.clone_from(&replacement.notes);
        updated.time_precision = replacement.time_precision;
        updated.custom_color_value = replacement.custom_color_value;
        updated
            .background_image
            .clone_from(&replacement.background_image);
        updated
    }

    fn replace_series(
        &self,
        date: NaiveDate,
        replacement: &Schedule,
    ) -> Result<ScheduleChange, PlannerError> {
        let mut updated = self.with_edit(replacement);
        let target = replacement.start.date();
        if matches!(self.span, ScheduleSpan::Week | ScheduleSpan::Month) {
            updated.weekdays =
                replace_selector(&self.weekdays, weekday_number(date), weekday_number(target));
        }
        if self.span == ScheduleSpan::Month {
            updated.month_weeks =
                replace_selector(&self.month_weeks, month_week(date), month_week(target));
        }
        if self.span == ScheduleSpan::Year {
            updated.months = replace_selector(&self.months, date.month(), target.month());
        }
        let anchor = if self.span == ScheduleSpan::Day && self.repeats {
            self.start.date()
        } else {
            target
        };
        updated.start = anchor.and_time(minute_precision(replacement.start.time()));
        updated.end = checked_end(updated.start, replacement.end - replacement.start)?;
        Ok(ScheduleChange::update(updated))
    }

    fn require_occurrence(&self, date: NaiveDate) -> Result<(), PlannerError> {
        if self.id.starts_with("timeline:") {
            return Err(PlannerError::InvalidId);
        }
        let occurs = if self.is_series() {
            let matches = match self.span {
                ScheduleSpan::Day => true,
                ScheduleSpan::Year => {
                    date.day() == 1
                        && (self.repeats || date.year() == self.start.year())
                        && if self.months.is_empty() {
                            date.month() == self.start.month()
                        } else {
                            self.months.contains(&date.month())
                        }
                }
                _ => self.matches_rule(date, &|_| false),
            };
            matches
                && date >= self.rule_start()
                && date <= self.rule_end()
                && !self.excluded_dates.contains(&date.to_string())
        } else {
            date == self.start.date()
        };
        if occurs {
            Ok(())
        } else {
            Err(PlannerError::MissingOccurrence)
        }
    }
}

fn validate_edit(schedule: &Schedule) -> Result<(), PlannerError> {
    if schedule.title.trim().is_empty() {
        return Err(PlannerError::EmptyTitle);
    }
    if schedule.end <= schedule.start {
        return Err(PlannerError::InvalidTimeRange);
    }
    Ok(())
}

fn replace_selector(values: &[u32], previous: u32, target: u32) -> Vec<u32> {
    values
        .iter()
        .copied()
        .filter(|value| *value != previous)
        .chain([target])
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn checked_end(start: NaiveDateTime, duration: Duration) -> Result<NaiveDateTime, PlannerError> {
    start
        .checked_add_signed(duration)
        .ok_or(PlannerError::InvalidTimeRange)
}

fn add_date(keys: &mut Vec<String>, date: NaiveDate) {
    let key = date.to_string();
    if !keys.contains(&key) {
        keys.push(key);
    }
}

fn new_override(edit: &Schedule, id: String, start: NaiveDateTime, end: NaiveDateTime) -> Schedule {
    let mut schedule = Schedule::new(id, edit.title.clone(), start, end, edit.category);
    schedule.notes.clone_from(&edit.notes);
    schedule.completed = edit.completed;
    schedule.time_precision = edit.time_precision;
    schedule.custom_color_value = edit.custom_color_value;
    schedule.background_image.clone_from(&edit.background_image);
    schedule
}

fn set_week_range(schedule: &mut Schedule, first: NaiveDate, weekdays: BTreeSet<u32>) {
    schedule.span = ScheduleSpan::Week;
    schedule.recurrence_start = Some(midnight(first));
    schedule.weekdays = weekdays.into_iter().collect();
}
