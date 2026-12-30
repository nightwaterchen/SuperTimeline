use super::*;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Page {
    Timeline,
    Day,
    Week,
    Month,
    Year,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Source {
    Task(String),
    Schedule(String, NaiveDate),
    Bill(String, NaiveDate),
}
#[derive(Clone, Debug)]
pub(super) struct EventItem {
    pub source: Source,
    pub title: String,
    pub cat: TimeCategory,
    pub cat_idx: usize,
    pub sub_label: Option<String>,
    pub color: Option<Color32>,
    pub pattern: Option<usize>,
    pub fuzzy_slot: Option<String>,
    pub pomo_minutes: Option<u32>,
    pub is_prep: bool,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub all_day: bool,
    pub done: bool,
    pub point: bool,
    pub sleep: bool,
    pub repeat: Option<ScheduleSpan>,
}
#[derive(Clone, Copy)]
pub(super) struct Theme {
    pub dark: bool,
    pub scheme: style::Scheme,
    pub paper: Color32,
    pub panel: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub hair: Color32,
    pub today: Color32,
    pub cats: [Color32; 3],
    pub mono: Option<Color32>,
}
#[cfg(test)]
impl Theme {
    pub fn cat(self, cat: TimeCategory) -> Color32 {
        self.cats[cat_index(cat)]
    }
    pub fn card(self, cat: TimeCategory) -> Color32 {
        self.mono.unwrap_or_else(|| self.cat(cat))
    }
}
pub(super) fn cat_index(cat: TimeCategory) -> usize {
    match cat {
        TimeCategory::SelfTime => 0,
        TimeCategory::Social => 1,
        TimeCategory::Rest => 2,
    }
}
pub(super) struct View<'a> {
    pub page: Page,
    pub snap: &'a Snapshot,
    pub date: NaiveDate,
    pub now: NaiveDateTime,
    pub theme: Theme,
    pub cats: &'a [style::CategoryDef],
    pub events: &'a [EventItem],
    pub totals: [i64; 3],
    pub cat_totals: &'a [i64],
    pub parts: &'a [Vec<(usize, i64)>],
    pub patterns: [usize; 3],
    pub reduced: bool,
    pub prep_minutes: i64,
    pub can_undo: bool,
    pub prefs: &'a Preferences,
    pub locale: Option<&'a str>,
    pub feed_alerts: &'a std::collections::BTreeMap<String, String>,
}
impl<'a> View<'a> {
    pub fn is_rest_day(&self, date: NaiveDate) -> bool {
        let region = self.prefs.rest_day_settings.region_code(self.locale);
        let cached = self
            .prefs
            .holiday_cache
            .values()
            .find(|r| r.year == date.year() && r.region_code == region);
        self.prefs
            .rest_day_settings
            .is_rest_day(date, &region, cached)
    }
    pub fn cat_color(&self, idx: usize) -> Color32 {
        self.cats
            .get(idx)
            .map(|c| c.base_color(self.theme.scheme))
            .unwrap_or_else(|| self.theme.cats[idx.min(2)])
    }
    pub fn card_color(&self, event: &EventItem) -> Color32 {
        self.theme
            .mono
            .or(event.color)
            .unwrap_or_else(|| self.source_color(&event.source, event.cat_idx))
    }
    /// The colour of what `source` names. The year is laid out by the plans of the timeline
    /// and takes their colours; the other pages go by category.
    pub fn source_color(&self, source: &Source, cat: usize) -> Color32 {
        let plan = match source {
            Source::Task(id) if self.page == Page::Year => {
                self.snap.plan_of(id).map(|plan| (plan, id))
            }
            _ => None,
        };
        match (self.theme.mono, plan) {
            (Some(color), _) => color,
            (None, Some((plan, id))) => {
                style::ink(&self.snap.resolved_color(plan, id), self.theme.scheme)
            }
            (None, None) => self.cat_color(cat),
        }
    }
    pub fn card_pattern(&self, event: &EventItem) -> usize {
        event.pattern.unwrap_or_else(|| {
            self.cats
                .get(event.cat_idx)
                .map(|c| c.pattern)
                .unwrap_or_else(|| self.patterns[event.cat_idx.min(2)])
        }) % super::waves::PATTERN_COUNT
    }
}
#[derive(Debug, Clone)]
pub(super) enum Action {
    Go(Page, NaiveDate),
    Edit(Source),
    Toggle(Source),
    NewSchedule(NaiveDate, TimeCategory, u32, u32),
    NewScheduleIn(NaiveDate, String, u32, u32),
    MoveTo(Source, NaiveDateTime, NaiveDateTime, String, bool),
    ToggleSleepConfirm(NaiveDate, bool),
    SetPrepMinutes(NaiveDate, i64),
    NewTask(String, Option<String>),
    /// A pending item (new when there is no source), the week or month page it waits on,
    /// that page's first day, and the day or week it goes to.
    Place(Page, Option<Source>, NaiveDate, Option<NaiveDate>),
    Locate(String),
    NewPlan,
    NewYearPlan,
    ManagePlans,
    Categories,
    Import,
    Agent(Option<String>),
    Settings,
    ToggleDark(Pos2),
    SwitchDemo,
    Undo,
    /// Write what the time panel beside an opened card holds.
    SaveTime,
    EditBill(String),
    Pay(String, NaiveDate),
}
