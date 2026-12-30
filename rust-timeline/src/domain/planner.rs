mod changes;

use chrono::{Datelike, Days, Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Number, Value};
use std::collections::{BTreeMap, BTreeSet};

pub use changes::{PlannerError, ScheduleChange, ScheduleChangeScope, ScheduleDeleteScope};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimeCategory {
    Social,
    Rest,
    #[default]
    #[serde(rename = "self", other)]
    SelfTime,
}

impl TimeCategory {
    pub const ALL: [Self; 3] = [Self::SelfTime, Self::Social, Self::Rest];

    pub fn from_name(name: &str) -> Self {
        match name {
            "social" => Self::Social,
            "rest" => Self::Rest,
            _ => Self::SelfTime,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::SelfTime => "self",
            Self::Social => "social",
            Self::Rest => "rest",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SelfTime => "自我时间",
            Self::Social => "社会时间",
            Self::Rest => "休息时间",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScheduleSpan {
    Week,
    Month,
    Year,
    #[default]
    #[serde(other)]
    Day,
}

impl ScheduleSpan {
    pub fn label(self) -> &'static str {
        match self {
            Self::Day => "日",
            Self::Week => "周",
            Self::Month => "月",
            Self::Year => "年",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RepeatDayScope {
    Workdays,
    RestDays,
    #[default]
    #[serde(other)]
    AllDates,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScheduleTimePrecision {
    Hour,
    Month,
    #[default]
    #[serde(other)]
    Minute,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    #[serde(default)]
    pub id: String,
    #[serde(default = "default_schedule_title")]
    pub title: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    #[serde(default)]
    pub category: TimeCategory,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub span: ScheduleSpan,
    #[serde(default)]
    pub time_precision: ScheduleTimePrecision,
    #[serde(default)]
    pub repeats: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurrence_start: Option<NaiveDateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurrence_end: Option<NaiveDateTime>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weekdays: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub month_weeks: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub months: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excluded_dates: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub completed_dates: Vec<String>,
    #[serde(default)]
    pub repeat_day_scope: RepeatDayScope,
    #[serde(
        default,
        deserialize_with = "optional_color",
        skip_serializing_if = "Option::is_none"
    )]
    pub custom_color_value: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_image: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

fn default_schedule_title() -> String {
    "未命名日程".to_owned()
}

impl Schedule {
    pub fn new(
        id: String,
        title: String,
        start: NaiveDateTime,
        end: NaiveDateTime,
        category: TimeCategory,
    ) -> Self {
        Self {
            id,
            title,
            start,
            end,
            category,
            notes: String::new(),
            completed: false,
            span: ScheduleSpan::Day,
            time_precision: ScheduleTimePrecision::Minute,
            repeats: false,
            recurrence_start: None,
            recurrence_end: None,
            weekdays: Vec::new(),
            month_weeks: Vec::new(),
            months: Vec::new(),
            excluded_dates: Vec::new(),
            completed_dates: Vec::new(),
            repeat_day_scope: RepeatDayScope::AllDates,
            custom_color_value: None,
            background_image: None,
            extra: BTreeMap::new(),
        }
    }

    /// Written down but not on any day yet, so it takes up no time.
    pub fn is_pending(&self) -> bool {
        self.extra.get("pending").and_then(Value::as_bool) == Some(true)
    }

    pub fn is_series(&self) -> bool {
        self.repeats || self.span != ScheduleSpan::Day
    }

    fn rule_start(&self) -> NaiveDate {
        self.recurrence_start.unwrap_or(self.start).date()
    }

    fn rule_end(&self) -> NaiveDate {
        self.recurrence_end.map_or(NaiveDate::MAX, |end| end.date())
    }

    fn matches_rule(&self, date: NaiveDate, is_rest_day: &impl Fn(NaiveDate) -> bool) -> bool {
        let weekday = weekday_number(date);
        let anchor = self.start.date();
        let weekdays_match = if self.weekdays.is_empty() {
            weekday == weekday_number(anchor)
        } else {
            self.weekdays.contains(&weekday)
        };

        match self.span {
            ScheduleSpan::Day => match self.repeat_day_scope {
                RepeatDayScope::AllDates => true,
                RepeatDayScope::Workdays => !is_rest_day(date),
                RepeatDayScope::RestDays => is_rest_day(date),
            },
            ScheduleSpan::Week => {
                (self.repeats || start_of_week(date) == start_of_week(anchor)) && weekdays_match
            }
            ScheduleSpan::Month => {
                let bucket = month_week(date);
                let week_matches = if self.month_weeks.is_empty() {
                    bucket == month_week(anchor)
                } else {
                    self.month_weeks.contains(&bucket)
                };
                (self.repeats || (date.year(), date.month()) == (anchor.year(), anchor.month()))
                    && weekdays_match
                    && week_matches
            }
            ScheduleSpan::Year => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence<'a> {
    pub source: &'a Schedule,
    pub id: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub completed: bool,
}

impl<'a> Occurrence<'a> {
    fn single(source: &'a Schedule) -> Self {
        Self {
            id: source.id.clone(),
            start: source.start,
            end: source.end,
            completed: source.completed,
            source,
        }
    }

    fn series(source: &'a Schedule, start: NaiveDateTime, end: NaiveDateTime) -> Option<Self> {
        let date = start.date();
        let key = date.to_string();
        (date >= source.rule_start()
            && date <= source.rule_end()
            && !source.excluded_dates.contains(&key))
        .then(|| Self {
            id: format!("{}@{key}", source.id),
            start,
            end,
            completed: source.completed_dates.contains(&key),
            source,
        })
    }

    pub fn duration(&self) -> Duration {
        if self.source.span == ScheduleSpan::Year {
            Duration::zero()
        } else {
            (self.end - self.start).max(Duration::zero())
        }
    }
}

pub fn query_schedules<'a>(
    schedules: impl IntoIterator<Item = &'a Schedule>,
    start: NaiveDateTime,
    end: NaiveDateTime,
    span: Option<ScheduleSpan>,
    is_rest_day: impl Fn(NaiveDate) -> bool,
) -> Vec<Occurrence<'a>> {
    let mut result = Vec::new();
    if start >= end {
        return result;
    }

    for schedule in schedules {
        if schedule.id.starts_with("timeline:")
            || schedule.is_pending()
            || span.is_some_and(|span| span != schedule.span)
        {
            continue;
        }
        if schedule.span == ScheduleSpan::Year {
            if span == Some(ScheduleSpan::Year) {
                month_occurrences(schedule, start, end, &mut result);
            }
        } else if schedule.is_series() {
            timed_occurrences(schedule, start, end, &is_rest_day, &mut result);
        } else if overlaps(schedule.start, schedule.end, start, end) {
            result.push(Occurrence::single(schedule));
        }
    }
    result.sort_by_key(|occurrence| occurrence.start);
    result
}

pub fn schedules_for_day<'a>(
    schedules: impl IntoIterator<Item = &'a Schedule>,
    date: NaiveDate,
    is_rest_day: impl Fn(NaiveDate) -> bool,
) -> Vec<Occurrence<'a>> {
    let start = midnight(date);
    let end = date.succ_opt().map_or(NaiveDateTime::MAX, midnight);
    query_schedules(schedules, start, end, None, is_rest_day)
        .into_iter()
        .filter(|occurrence| occurrence.start.date() == date)
        .collect()
}

fn timed_occurrences<'a>(
    schedule: &'a Schedule,
    start: NaiveDateTime,
    end: NaiveDateTime,
    is_rest_day: &impl Fn(NaiveDate) -> bool,
    result: &mut Vec<Occurrence<'a>>,
) {
    let duration = schedule.end - schedule.start;
    let duration = if duration > Duration::zero() {
        duration
    } else {
        Duration::hours(1)
    };
    let first_possible = start
        .checked_sub_signed(duration)
        .map_or(NaiveDate::MIN, |v| v.date());
    let first_date = schedule.rule_start().max(first_possible);
    let last_date = schedule.rule_end().min(end.date());
    let time = minute_precision(schedule.start.time());

    for date in first_date.iter_days().take_while(|date| *date <= last_date) {
        let occurrence_start = date.and_time(time);
        let Some(occurrence_end) = occurrence_start.checked_add_signed(duration) else {
            continue;
        };
        if overlaps(occurrence_start, occurrence_end, start, end)
            && schedule.matches_rule(date, is_rest_day)
            && let Some(occurrence) = Occurrence::series(schedule, occurrence_start, occurrence_end)
        {
            result.push(occurrence);
        }
    }
}

fn month_occurrences<'a>(
    schedule: &'a Schedule,
    start: NaiveDateTime,
    end: NaiveDateTime,
    result: &mut Vec<Occurrence<'a>>,
) {
    let months = if schedule.months.is_empty() {
        BTreeSet::from([schedule.start.month()])
    } else {
        schedule.months.iter().copied().collect()
    };
    let first_year = start.year().max(schedule.rule_start().year());
    let last_year = end.year().min(schedule.rule_end().year());
    for year in first_year..=last_year {
        if !schedule.repeats && year != schedule.start.year() {
            continue;
        }
        for &month in &months {
            let Some(date) = NaiveDate::from_ymd_opt(year, month, 1) else {
                continue;
            };
            let month_start = midnight(date);
            let month_end = date
                .checked_add_months(chrono::Months::new(1))
                .map_or(NaiveDateTime::MAX, midnight);
            // It stands for the whole month, so the month it began in counts too.
            let key = date.to_string();
            if overlaps(month_start, month_end, start, end)
                && month_end > midnight(schedule.rule_start())
                && date <= schedule.rule_end()
                && !schedule.excluded_dates.contains(&key)
            {
                result.push(Occurrence {
                    id: format!("{}@{key}", schedule.id),
                    start: month_start,
                    end: month_end,
                    completed: schedule.completed_dates.contains(&key),
                    source: schedule,
                });
            }
        }
    }
}

pub fn totals_for_range(
    occurrences: &[Occurrence<'_>],
    start: NaiveDateTime,
    end: NaiveDateTime,
) -> BTreeMap<TimeCategory, i64> {
    let mut totals = BTreeMap::from(TimeCategory::ALL.map(|category| (category, 0_i64)));
    for item in occurrences {
        if item.source.span != ScheduleSpan::Year {
            let minutes = (item.end.min(end) - item.start.max(start))
                .num_minutes()
                .max(0);
            let total = totals.entry(item.source.category).or_default();
            *total = total.saturating_add(minutes);
        }
    }
    totals
}

pub fn midnight(date: NaiveDate) -> NaiveDateTime {
    date.and_time(NaiveTime::MIN)
}

pub fn start_of_week(date: NaiveDate) -> NaiveDate {
    date.checked_sub_days(Days::new(u64::from(date.weekday().num_days_from_monday())))
        .unwrap_or(NaiveDate::MIN)
}

pub fn month_week(date: NaiveDate) -> u32 {
    (date.day() - 1) / 7 + 1
}

pub fn overlaps(
    item_start: NaiveDateTime,
    item_end: NaiveDateTime,
    start: NaiveDateTime,
    end: NaiveDateTime,
) -> bool {
    start < end && item_start < item_end && item_start < end && item_end > start
}

fn weekday_number(date: NaiveDate) -> u32 {
    date.weekday().number_from_monday()
}

fn minute_precision(time: NaiveTime) -> NaiveTime {
    time.with_second(0)
        .and_then(|t| t.with_nanosecond(0))
        .unwrap_or(time)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogicalDayWindow {
    pub owner_date: NaiveDate,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
}

impl LogicalDayWindow {
    pub fn calendar_day(date: NaiveDate) -> Self {
        Self::from_start_owned(date, [])
    }

    pub fn from_start_owned(
        date: NaiveDate,
        starts: impl IntoIterator<Item = NaiveDateTime>,
    ) -> Self {
        let start = starts
            .into_iter()
            .filter(|start| start.date() == date)
            .min()
            .unwrap_or_else(|| midnight(date));
        let end = start
            .checked_add_days(Days::new(1))
            .unwrap_or(NaiveDateTime::MAX);
        Self {
            owner_date: date,
            start,
            end,
        }
    }

    pub fn contains(&self, value: NaiveDateTime) -> bool {
        self.start <= value && value < self.end
    }

    pub fn visible_duration(&self, start: NaiveDateTime, end: NaiveDateTime) -> Duration {
        (end.min(self.end) - start.max(self.start)).max(Duration::zero())
    }

    pub fn fraction_at(&self, value: NaiveDateTime) -> f64 {
        let duration = self.end - self.start;
        if duration <= Duration::zero() {
            0.0
        } else {
            (value - self.start).as_seconds_f64() / duration.as_seconds_f64()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FixedItem {
    #[serde(default)]
    pub id: String,
    #[serde(default = "default_fixed_name")]
    pub name: String,
    #[serde(default = "default_due_day", deserialize_with = "fixed_due_day")]
    pub due_day: u32,
    #[serde(default, deserialize_with = "fixed_amount")]
    pub amount_fen: i64,
    #[serde(
        default,
        deserialize_with = "optional_color",
        skip_serializing_if = "Option::is_none"
    )]
    pub color_value: Option<u32>,
    #[serde(
        default = "default_reminder_days",
        deserialize_with = "fixed_reminder_days"
    )]
    pub reminder_days: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paid_months: Vec<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

fn default_fixed_name() -> String {
    "未命名事项".to_owned()
}

fn default_due_day() -> u32 {
    1
}

fn default_reminder_days() -> u32 {
    2
}

fn optional_color<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u32>, D::Error> {
    Ok(Value::deserialize(deserializer)?
        .as_number()
        .and_then(number_to_i64)
        .and_then(|value| value.try_into().ok()))
}

fn number_to_i64(number: &Number) -> Option<i64> {
    number
        .as_i64()
        .or_else(|| number.as_f64().map(|value| value as i64))
}

fn fixed_due_day<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    Ok(Option::<Number>::deserialize(deserializer)?
        .as_ref()
        .and_then(number_to_i64)
        .unwrap_or(i64::from(default_due_day()))
        .clamp(1, 31) as u32)
}

fn fixed_amount<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    Ok(Option::<Number>::deserialize(deserializer)?
        .as_ref()
        .and_then(number_to_i64)
        .unwrap_or(0)
        .max(0))
}

fn fixed_reminder_days<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    Ok(Option::<Number>::deserialize(deserializer)?
        .as_ref()
        .and_then(number_to_i64)
        .unwrap_or(i64::from(default_reminder_days()))
        .clamp(0, 30) as u32)
}

impl FixedItem {
    pub fn new(id: String, name: String, due_day: u32, amount_fen: i64) -> Self {
        Self {
            id,
            name,
            due_day: due_day.clamp(1, 31),
            amount_fen: amount_fen.max(0),
            color_value: None,
            reminder_days: default_reminder_days(),
            notes: String::new(),
            paid_months: Vec::new(),
            extra: BTreeMap::new(),
        }
    }

    pub fn due_date(&self, month: NaiveDate) -> NaiveDate {
        let first = month
            .with_day(1)
            .expect("every calendar month starts on day 1");
        let last = first
            .checked_add_months(chrono::Months::new(1))
            .and_then(|next| next.pred_opt())
            .unwrap_or(NaiveDate::MAX);
        first
            .with_day(self.due_day.clamp(1, last.day()))
            .unwrap_or(first)
    }

    pub fn is_paid(&self, month: NaiveDate) -> bool {
        self.paid_months
            .contains(&month.format("%Y-%m").to_string())
    }

    pub fn toggle_paid(&mut self, month: NaiveDate) {
        let key = month.format("%Y-%m").to_string();
        if self.paid_months.contains(&key) {
            self.paid_months.retain(|paid| paid != &key);
        } else {
            self.paid_months.push(key);
        }
    }

    pub fn is_due_soon(&self, month: NaiveDate, reference: NaiveDate) -> bool {
        !self.is_paid(month)
            && (self.due_date(month) - reference).num_days() <= i64::from(self.reminder_days)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BillingSummary<'a> {
    pub total_fen: i64,
    pub paid_fen: i64,
    pub paid_count: usize,
    pub pending_count: usize,
    pub next: Option<&'a FixedItem>,
}

pub fn billing_summary<'a>(
    items: impl IntoIterator<Item = &'a FixedItem>,
    month: NaiveDate,
    reference: NaiveDate,
) -> BillingSummary<'a> {
    let mut summary = BillingSummary::default();
    for item in items {
        summary.total_fen = summary.total_fen.saturating_add(item.amount_fen);
        if item.is_paid(month) {
            summary.paid_fen = summary.paid_fen.saturating_add(item.amount_fen);
            summary.paid_count += 1;
        } else {
            summary.pending_count += 1;
            let due = item.due_date(month);
            if due >= reference && summary.next.is_none_or(|next| due < next.due_date(month)) {
                summary.next = Some(item);
            }
        }
    }
    summary
}

#[cfg(test)]
mod tests;
