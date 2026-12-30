//! An item's own dates determine where it can appear. Its planning level
//! decides where to schedule it, even when coarser views also show it.
//! Category rules decide what is still needed to put it on a day.
use super::*;
use style::{CategoryDef, CategoryRules};

pub(super) const FUZZY_SLOTS: [(&str, u32); 4] = [
    ("上午", 9 * 60),
    ("中午", 12 * 60),
    ("下午", 14 * 60),
    ("晚上", 19 * 60),
];
const PENDING: &str = "pending";

fn anchor(slot: &str) -> u32 {
    FUZZY_SLOTS
        .iter()
        .find(|(name, _)| *name == slot)
        .map_or(14 * 60, |(_, m)| *m)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Home {
    pub page: Page,
    pub pending: bool,
    /// Inclusive bounds of this task, never borrowed from an ancestor.
    pub start: NaiveDate,
    pub end: NaiveDate,
}

impl Home {
    pub fn overlaps(self, first: NaiveDate, end: NaiveDate) -> bool {
        self.start < end && self.end >= first
    }
}

/// No date means no calendar entry, even in the waiting area.
pub(super) fn home(task: &Task, rules: CategoryRules) -> Option<Home> {
    let (a, b) = task.range.start.zip(task.range.end)?;
    let leaf = task.children.is_empty();
    let on = |page, pending| {
        Some(Home {
            page,
            pending,
            start: a,
            end: b,
        })
    };
    let two_months = a
        .checked_add_months(chrono::Months::new(2))
        .is_none_or(|limit| b < limit);
    match task.range.grain {
        Grain::None => None,
        Grain::Year => on(Page::Year, leaf),
        Grain::Month if two_months => on(Page::Month, leaf && !task.range.has_end()),
        Grain::Month => on(Page::Year, false),
        Grain::Time => on(Page::Day, !settled(task, rules)),
        Grain::Day => match (b - a).num_days() + 1 {
            n if task.range.via_week => on(Page::Week, leaf && n <= 7),
            1 => on(Page::Day, leaf && !settled(task, rules)),
            2..=14 => on(Page::Week, false),
            _ if two_months => on(Page::Month, false),
            _ => on(Page::Year, false),
        },
    }
}

/// Whether a one-day item meets what its category asks of a scheduled item.
fn settled(task: &Task, rules: CategoryRules) -> bool {
    let r = &task.range;
    let fuzzy = task.extra.contains_key("fuzzySlot");
    if rules.strict_time {
        !fuzzy && r.start_time.is_some() && r.end_time.is_some()
    } else if rules.fuzzy_slots {
        r.start_time.is_some()
    } else if rules.overnight_guard {
        r.start_time.is_some() && r.end_time.is_some()
    } else {
        true
    }
}

pub(super) fn plan_category(cats: &[CategoryDef], plan: &Plan) -> usize {
    let id = plan
        .extra
        .get("categoryId")
        .and_then(|v| v.as_str())
        .unwrap_or(&plan.category);
    style::find_category_index(cats, id, TimeCategory::from_name(&plan.category))
}

pub(super) struct Placed<'a> {
    pub task: &'a Task,
    pub plan: &'a Plan,
    pub home: Home,
    pub cat: usize,
}

pub(super) fn all<'a>(snap: &'a Snapshot, cats: &[CategoryDef]) -> Vec<Placed<'a>> {
    fn descend<'a>(
        tasks: &'a [Task],
        plan: &'a Plan,
        rules: CategoryRules,
        cat: usize,
        out: &mut Vec<Placed<'a>>,
    ) {
        for task in tasks {
            if let Some(home) = home(task, rules) {
                out.push(Placed {
                    task,
                    plan,
                    home,
                    cat,
                });
            }
            // A child with an explicit date is independent of its parent's precision.
            descend(&task.children, plan, rules, cat, out);
        }
    }
    let mut out = Vec::new();
    for plan in &snap.timelines {
        let cat = plan_category(cats, plan);
        descend(&plan.tasks, plan, cats[cat].rules, cat, &mut out);
    }
    out
}

/// The times an item takes on its day.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Slot {
    pub fuzzy: Option<String>,
    pub from: String,
    pub to: String,
    pub pomo: Option<u32>,
}

impl Slot {
    pub fn suggested(rules: CategoryRules) -> Self {
        let (from, to) = if rules.overnight_guard {
            ("22:30", "07:00")
        } else {
            ("09:00", "10:00")
        };
        Self {
            fuzzy: rules.fuzzy_slots.then(|| "上午".into()),
            from: from.into(),
            to: to.into(),
            pomo: None,
        }
    }
    pub fn of_task(task: &Task) -> Option<Self> {
        let from = task.range.start_time.clone()?;
        Some(Self {
            fuzzy: fuzzy(&task.extra),
            to: task.range.end_time.clone().unwrap_or_default(),
            from,
            pomo: pomodoro(&task.extra),
        })
    }
    /// Start and end minute, or none when the category lets an item take the whole day.
    /// An end at or before the start is on the next day.
    pub fn resolve(&self, cat: &CategoryDef) -> Result<Option<(u32, u32)>, String> {
        let rules = cat.rules;
        if !needs_time(rules) {
            return Ok(None);
        }
        if let Some(slot) = self.fuzzy.as_deref().filter(|_| rules.fuzzy_slots) {
            let from = anchor(slot);
            return Ok(Some((from, from + self.pomo.unwrap_or(30))));
        }
        let read = |s: &str| model::minute(&s.trim().replace('：', ":"));
        let (Some(from), Some(to)) = (read(&self.from).filter(|m| *m < 1440), read(&self.to))
        else {
            return Err(format!("「{}」要定好开始和结束时刻才能进日程", cat.name));
        };
        if to <= from && !rules.overnight_guard {
            return Err(format!("「{}」不能跨夜，结束要晚于开始", cat.name));
        }
        Ok(Some((from, to)))
    }
    pub fn fields(&mut self, ui: &mut Ui, t: Theme, cat: &CategoryDef) {
        let rules = cat.rules;
        let accent = cat.base_color(t.scheme);
        if !needs_time(rules) {
            ui.small("这个类别没有时间要求，排进去就是全天。");
            return;
        }
        if rules.fuzzy_slots {
            let mut shown = self.fuzzy.clone();
            if let Some(picked) = widgets::cute_fuzzy_slot_cards(ui, t, &mut shown, accent) {
                self.fuzzy = picked.map(str::to_owned);
            }
            ui.add_space(6.);
        }
        if rules.pomodoro {
            if let Some(mins) = widgets::cute_pomodoro_pills(ui, t, self.pomo, accent) {
                self.pomo = Some(mins);
                if let Some(from) = model::minute(self.from.trim()) {
                    self.to = model::clock((from + mins).min(1440));
                }
            }
            ui.add_space(6.);
        }
        if self.fuzzy.is_some() && rules.fuzzy_slots {
            return;
        }
        let from = model::minute(self.from.trim()).unwrap_or(540) as i32;
        let to = model::minute(self.to.trim()).unwrap_or(600) as i32;
        let night = rules.overnight_guard && to <= from;
        if let Some((a, b)) = widgets::cute_day_sky_bar(ui, t, from, to, night, accent, "place-sky")
        {
            self.from = model::clock(a as u32);
            self.to = model::clock(b as u32);
        }
        ui.add_space(4.);
        ui.horizontal(|ui| {
            for (label, value) in [("开始", &mut self.from), ("结束", &mut self.to)] {
                ui.label(egui::RichText::new(label).size(12.0).color(t.muted));
                ui.add(
                    egui::TextEdit::singleline(value)
                        .margin(egui::Margin::symmetric(7, 5))
                        .desired_width(58.),
                );
            }
            if night {
                ui.label(egui::RichText::new("到第二天").size(12.0).color(t.muted));
            }
        });
    }
    /// Writes the times into a one-day timeline item.
    pub fn write(&self, task: &mut Task, cat: &CategoryDef) -> Result<(), String> {
        let times = self.resolve(cat)?;
        task.range.start_time = times.map(|(from, _)| model::clock(from));
        task.range.end_time = times.map(|(_, to)| model::clock(to));
        Ok(())
    }
    /// Written after saving, which keeps the stored extras.
    pub fn write_extra(slot: Option<&Self>, extra: &mut Extra, rules: CategoryRules) {
        extra.remove("fuzzySlot");
        extra.remove("pomodoroMinutes");
        let Some(slot) = slot else { return };
        if let Some(name) = slot.fuzzy.as_ref().filter(|_| rules.fuzzy_slots) {
            extra.insert("fuzzySlot".into(), name.clone().into());
        }
        if let Some(mins) = slot.pomo.filter(|_| rules.pomodoro) {
            extra.insert("pomodoroMinutes".into(), mins.into());
        }
    }
    /// The named part of the day still matches the start time that was typed.
    pub fn still_fuzzy(&self, first: u32) -> bool {
        self.fuzzy
            .as_deref()
            .is_some_and(|slot| anchor(slot) == first)
    }
}

type Extra = std::collections::BTreeMap<String, serde_json::Value>;

pub(super) fn needs_time(rules: CategoryRules) -> bool {
    rules.strict_time || rules.fuzzy_slots || rules.overnight_guard
}
pub(super) fn fuzzy(extra: &Extra) -> Option<String> {
    extra
        .get("fuzzySlot")
        .and_then(|v| v.as_str())
        .map(str::to_owned)
}
pub(super) fn pomodoro(extra: &Extra) -> Option<u32> {
    extra
        .get("pomodoroMinutes")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
}

/// The page a stand-alone pending item waits on, told by the stretch it covers.
pub(super) fn pending_page(s: &Schedule) -> Page {
    match (s.end - s.start).num_days() {
        ..=1 => Page::Day,
        2..=7 => Page::Week,
        8..=31 => Page::Month,
        _ => Page::Year,
    }
}

/// Stand-alone pending items: a schedule that covers its week or month and is marked as
/// pending, which keeps it out of every occurrence query.
pub(super) fn pending_schedules<'a>(
    snap: &'a Snapshot,
    cats: &'a [CategoryDef],
) -> impl Iterator<Item = (&'a Schedule, usize)> {
    snap.schedules
        .iter()
        .filter_map(Stored::parsed)
        .filter(|s| s.is_pending())
        .map(|s| {
            let id = s
                .extra
                .get("categoryId")
                .and_then(|v| v.as_str())
                .unwrap_or_else(|| s.category.name());
            (s, style::find_category_index(cats, id, s.category))
        })
}

/// Fixed expenses recorded before they had a category sit with 自我.
pub(super) fn bill_category(cats: &[CategoryDef], bill: &FixedItem) -> usize {
    let id = bill.extra.get("categoryId").and_then(|v| v.as_str());
    style::find_category_index(cats, id.unwrap_or("self"), TimeCategory::SelfTime)
}

fn parent_of<'a>(tasks: &'a [Task], id: &str) -> Option<&'a Task> {
    tasks.iter().find_map(|t| {
        if t.children.iter().any(|c| c.id == id) {
            Some(t)
        } else {
            parent_of(&t.children, id)
        }
    })
}

/// Where a pending item goes: a day, or just a week of its month, or a month of its year.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Goes {
    Day(NaiveDate),
    Week(NaiveDate),
    Month(NaiveDate),
}

/// Creates or edits a pending item, and is the gate it passes to get onto a day.
#[derive(Debug)]
pub(super) struct Form {
    pub key: Option<Source>,
    pub title: String,
    notes: String,
    cats: Vec<CategoryDef>,
    cat: usize,
    /// The page it waits on, and the first day of that week, month or year.
    page: Page,
    from: NaiveDate,
    goes: Option<Goes>,
    /// The first day on the ruler, which goes to the month or year dropped into.
    shown: NaiveDate,
    today: NaiveDate,
    pub slot: Slot,
}

impl Form {
    pub fn open(
        snap: &Snapshot,
        look: &Look,
        page: Page,
        key: Option<Source>,
        from: NaiveDate,
        unit: Option<NaiveDate>,
        today: NaiveDate,
    ) -> Result<Self, String> {
        let cats = style::read_categories(snap, look);
        let (title, notes, cat) = match &key {
            Some(Source::Bill(..)) => return Err("请在固定事项中修改到期日".into()),
            None => (String::new(), String::new(), 0),
            Some(Source::Task(id)) => {
                let plan = snap.plan_of(id).ok_or("找不到时间线事项")?;
                let task = snap.task(id).ok_or("找不到时间线事项")?;
                (
                    task.title.clone(),
                    task.notes.clone(),
                    plan_category(&cats, &snap.timelines[plan]),
                )
            }
            Some(Source::Schedule(id, _)) => {
                let s = data::schedule(snap, id)?;
                let raw = s
                    .extra
                    .get("categoryId")
                    .and_then(|v| v.as_str())
                    .unwrap_or_else(|| s.category.name());
                (
                    s.title.clone(),
                    s.notes.clone(),
                    style::find_category_index(&cats, raw, s.category),
                )
            }
        };
        Ok(Self {
            slot: Slot::suggested(cats[cat].rules),
            title,
            notes,
            cats,
            cat,
            page,
            from,
            goes: match unit {
                Some(d) if page == Page::Year => Some(Goes::Month(d)),
                // Opened on its day, all it lacks is the time.
                None if page == Page::Day && key.is_some() => Some(Goes::Day(from)),
                _ => unit.map(Goes::Day),
            },
            shown: match unit {
                Some(day) if !matches!(page, Page::Day | Page::Week) => {
                    data::interval(page, day).0.date()
                }
                _ if page == Page::Day => planner::start_of_week(from),
                _ => from,
            },
            today,
            key,
        })
    }
    pub fn is_new(&self) -> bool {
        self.key.is_none()
    }
    pub fn can_delete(&self) -> bool {
        matches!(self.key, Some(Source::Schedule(..)))
    }
    /// Nothing left to ask: a dropped item goes straight in.
    pub fn ready(&self) -> bool {
        self.key.is_some() && self.goes.is_some() && !self.asks_time()
    }
    /// A week is still pending on the week page, so only a day has to meet the rule.
    fn asks_time(&self) -> bool {
        matches!(self.goes, Some(Goes::Day(_))) && needs_time(self.cats[self.cat].rules)
    }
    /// Tall enough for the times under the ruler to be in view.
    pub fn height(&self) -> f32 {
        if self.page == Page::Month {
            646.
        } else if self.page == Page::Year {
            496.
        } else {
            622.
        }
    }
    pub fn fields(&mut self, ui: &mut Ui, t: Theme) {
        editor::name_input(ui, "名称", &mut self.title);
        ui.add_space(8.);
        ui.label(egui::RichText::new("类别").size(12.).color(t.muted));
        if matches!(self.key, Some(Source::Task(_))) {
            ui.label(format!("{}（跟随时间线大类）", self.cats[self.cat].name));
        } else {
            ui.horizontal_wrapped(|ui| {
                for i in 0..self.cats.len() {
                    let color = self.cats[i].base_color(t.scheme);
                    let name = self.cats[i].name.clone();
                    if widgets::pill_chip(ui, t, &name, self.cat == i, Some(color), color).clicked()
                    {
                        self.cat = i;
                        self.slot = Slot::suggested(self.cats[i].rules);
                    }
                }
            });
        }
        ui.label(
            egui::RichText::new(self.cats[self.cat].rules.describe())
                .size(12.)
                .color(t.muted),
        );
        ui.add_space(8.);
        let accent = self.cats[self.cat].base_color(t.scheme);
        // One day is picked within its week.
        let ruler = if self.page == Page::Day {
            Page::Week
        } else {
            self.page
        };
        let to = data::interval(ruler, self.shown).1.date();
        ui.horizontal(|ui| {
            let label = match self.page {
                Page::Year => "哪个月",
                Page::Month => "哪一天，或只定到某一周",
                _ => "哪一天",
            };
            ui.label(egui::RichText::new(label).size(12.).color(t.muted));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::pill_chip(ui, t, "先待定", self.goes.is_none(), None, accent).clicked()
                {
                    self.goes = None;
                }
            });
        });
        let picked = self.goes.map(|goes| match goes {
            Goes::Day(d) => (d, d),
            Goes::Week(monday) => (monday, monday + Duration::days(6)),
            Goes::Month(first) => (first, model::month_end(first)),
        });
        if let Some((a, b)) =
            widgets::date_ruler(ui, t, ruler, (self.shown, to), picked, self.today, accent)
        {
            self.goes = Some(match self.page {
                Page::Year => Goes::Month(a),
                _ if a == b => Goes::Day(a),
                _ => Goes::Week(a),
            });
        }
        ui.add_space(8.);
        if matches!(self.goes, Some(Goes::Day(_))) {
            self.slot.fields(ui, t, &self.cats[self.cat]);
            ui.add_space(8.);
        }
        editor::notes(ui, &mut self.notes);
    }
    pub fn save(&self, snap: &mut Snapshot, delete: bool) -> Result<(), String> {
        let cat = &self.cats[self.cat];
        if delete {
            if let Some(Source::Schedule(id, _)) = &self.key {
                snap.schedules
                    .retain(|s| s.parsed().is_none_or(|s| s.id != *id));
            }
            return Ok(());
        }
        let title = self.title.trim();
        if title.is_empty() {
            return Err("请填写名称".into());
        }
        if let Some(Source::Task(id)) = &self.key {
            let plan = snap.plan_of(id).ok_or("找不到时间线事项")?;
            let mut task = snap.task(id).ok_or("找不到时间线事项")?.clone();
            task.title = title.into();
            task.notes = self.notes.clone();
            if let Some(Goes::Week(week)) = self.goes {
                let mut days = (week, week + Duration::days(6));
                // The first and last week may reach past the item above.
                if let Some((a, b)) = parent_of(&snap.timelines[plan].tasks, id)
                    .and_then(|p| p.range.start.zip(p.range.end))
                    .filter(|(a, b)| *a <= days.1 && *b >= days.0)
                {
                    days = (days.0.max(a), days.1.min(b));
                }
                task.range = model::Range {
                    grain: Grain::Day,
                    start: Some(days.0),
                    end: Some(days.1),
                    via_week: true,
                    ..Default::default()
                };
            } else if let Some(Goes::Month(first)) = self.goes {
                task.range = model::Range {
                    grain: Grain::Month,
                    start: Some(first),
                    end: Some(model::month_end(first)),
                    ..Default::default()
                };
            } else if let Some(Goes::Day(day)) = self.goes {
                task.range = model::Range {
                    grain: Grain::Day,
                    start: Some(day),
                    end: Some(day),
                    ..Default::default()
                };
                self.slot.write(&mut task, cat)?;
            }
            snap.save_task(plan, None, task)?;
            if matches!(self.goes, Some(Goes::Day(_)))
                && let Some(saved) = model::find_mut(&mut snap.timelines[plan].tasks, id)
            {
                Slot::write_extra(Some(&self.slot), &mut saved.extra, cat.rules);
            }
            return Ok(());
        }
        // Pending on this page, or in the week or month it was given.
        let (from, to) = match self.goes {
            Some(Goes::Week(week)) => data::interval(Page::Week, week),
            Some(Goes::Month(first)) => data::interval(Page::Month, first),
            _ => data::interval(self.page, self.from),
        };
        let mut item = match &self.key {
            Some(Source::Schedule(id, _)) => data::schedule(snap, id)?.clone(),
            _ => Schedule::new(
                uuid::Uuid::new_v4().to_string(),
                String::new(),
                from,
                to,
                cat.legacy(),
            ),
        };
        item.title = title.into();
        item.notes = self.notes.clone();
        item.category = cat.legacy();
        item.extra
            .insert("categoryId".into(), cat.id.clone().into());
        if let Some(Goes::Day(day)) = self.goes {
            let times = self.slot.resolve(cat)?;
            let (from, to) = times.unwrap_or((0, 1440));
            item.start = planner::midnight(day) + Duration::minutes(from.into());
            item.end = planner::midnight(day) + Duration::minutes(to.into());
            if to <= from {
                item.end += Duration::days(1);
            }
            item.extra.remove(PENDING);
            item.extra.remove("allDay");
            if times.is_none() {
                item.extra.insert("allDay".into(), true.into());
            }
            Slot::write_extra(Some(&self.slot), &mut item.extra, cat.rules);
        } else {
            item.start = from;
            item.end = to;
            item.extra.insert(PENDING.into(), true.into());
        }
        item.validate().map_err(|e| e.to_string())?;
        snap.schedules
            .retain(|s| s.parsed().is_none_or(|s| s.id != item.id));
        snap.schedules.push(Stored::Parsed(item));
        Ok(())
    }
}
