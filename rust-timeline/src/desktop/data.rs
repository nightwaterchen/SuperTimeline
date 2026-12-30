use super::*;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
};
use super_timeline_rust::application::Repository;
use super_timeline_rust::domain::timeline_projection::{self as projection, ProjectionLayer};
use super_timeline_rust::storage::{DirectoryRepository, Workspace};

#[derive(Default)]
pub(super) struct Store {
    root: Option<PathBuf>,
    /// Only set for an on-disk demo. All reads, writes and feed paths use root.
    user_root: Option<PathBuf>,
    pub touring: bool,
    pub show_exit_hint: bool,
    baseline: RefCell<Vec<u8>>,
    /// The file as it was when last compared with the baseline.
    stamp: Cell<Stamp>,
    /// When it was last looked at.
    looked: Cell<f64>,
}
type Stamp = Option<(std::time::SystemTime, u64)>;

fn stamp(root: &std::path::Path) -> Stamp {
    let meta = std::fs::metadata(root.join("workspace.json")).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

fn encode(workspace: &Workspace) -> Result<Vec<u8>, String> {
    serde_json::to_vec(workspace).map_err(|e| e.to_string())
}
impl Store {
    pub fn open(root: Option<PathBuf>) -> Result<(Self, AppState), String> {
        Self::load(root, None)
    }

    /// Only the explicitly supplied snapshot may enter a tour. Keep no path
    /// through which forms, feed helpers or saves could reach the original.
    pub fn tour(root: Option<&std::path::Path>) -> Result<(Self, AppState), String> {
        let ws = if let Some(path) = root {
            if !path.is_absolute() {
                return Err("工作区必须使用绝对路径".into());
            }
            DirectoryRepository::read_snapshot(&path.join("workspace.json"))?.unwrap_or_default()
        } else {
            demo()?
        };
        Ok((
            Self {
                touring: true,
                ..Self::default()
            },
            AppState::new(ws),
        ))
    }

    /// First launch seeds a separate workspace. Later launches go straight to
    /// the user's data, and re-entering the demo loads the last saved edits.
    pub fn launch(user: PathBuf, force_demo: bool) -> Result<(Self, AppState), String> {
        let path = user.join("demo");
        if force_demo
            || !path
                .join("workspace.json")
                .try_exists()
                .map_err(|e| e.to_string())?
        {
            Self::load(Some(path), Some(user))
        } else {
            Self::open(Some(user))
        }
    }

    fn load(root: Option<PathBuf>, user_root: Option<PathBuf>) -> Result<(Self, AppState), String> {
        let mut show_exit_hint = false;
        let ws = if let Some(path) = &root {
            if !path.is_absolute() {
                return Err("工作区必须使用绝对路径".into());
            }
            let repo = DirectoryRepository::open(path.clone())?;
            match repo.load()? {
                Some(mut ws) => {
                    if user_root.is_some() && classify_demo_plans(&mut ws.snapshot) {
                        repo.save(&ws)?;
                    }
                    ws
                }
                None if user_root.is_some() => {
                    let ws = demo()?;
                    repo.save(&ws)?;
                    show_exit_hint = true;
                    ws
                }
                None => Workspace::default(),
            }
        } else {
            demo()?
        };
        let baseline = RefCell::new(encode(&ws)?);
        Ok((
            Self {
                root,
                user_root,
                show_exit_hint,
                baseline,
                ..Self::default()
            },
            AppState::new(ws),
        ))
    }

    pub fn switch_mode(&self) -> Result<(Self, AppState), String> {
        if let Some(user) = &self.user_root {
            Self::open(Some(user.clone()))
        } else {
            Self::launch(self.root.clone().ok_or("临时预览没有关联工作区")?, true)
        }
    }

    pub fn demo(&self) -> bool {
        self.user_root.is_some() || (self.root.is_none() && !self.touring)
    }

    pub fn title(&self) -> &'static str {
        if self.touring {
            "超级时间线  ·  临时巡检"
        } else if self.root.is_none() {
            "超级时间线  ·  临时演示"
        } else if self.demo() {
            "超级时间线  ·  演示模式"
        } else {
            "超级时间线"
        }
    }

    pub fn root(&self) -> Option<&std::path::Path> {
        self.root.as_deref()
    }
    pub fn reload(&self) -> Result<AppState, String> {
        let (next, state) = Self::load(self.root.clone(), self.user_root.clone())?;
        self.baseline.replace(next.baseline.into_inner());
        Ok(state)
    }
    /// Whether it is time to look at the file again.
    pub fn due(&self, time: f64) -> bool {
        let due = time - self.looked.get() >= 1.;
        if due {
            self.looked.set(time);
        }
        due
    }
    /// What another program has written since this one last read or saved.
    pub fn outside(&self) -> Result<Option<Workspace>, String> {
        let Some(root) = &self.root else {
            return Ok(None);
        };
        let now = stamp(root);
        if now == self.stamp.get() {
            return Ok(None);
        }
        // A file that is gone is not an empty workspace: keep what is on screen.
        let Some(found) = DirectoryRepository::open(root.clone())?.load()? else {
            return Ok(None);
        };
        if encode(&found)? == *self.baseline.borrow() {
            self.stamp.set(now);
            return Ok(None);
        }
        Ok(Some(found))
    }
    /// Goes on from what `outside` found.
    pub fn adopt(&self, found: Workspace) -> Result<AppState, String> {
        self.baseline.replace(encode(&found)?);
        Ok(AppState::new(found))
    }
}
impl Repository for Store {
    fn save(&self, candidate: &Workspace) -> Result<(), String> {
        // Hold the backend lock only for the read/compare/write, so CLI clients can still run.
        if let Some(root) = &self.root {
            let repo = DirectoryRepository::open(root.clone())?;
            let current = repo.load()?.unwrap_or_default();
            if encode(&current)? != *self.baseline.borrow() {
                return Err(
                    "工作区刚在别处更新，这次没有写入。请再试一次，仍不行就从设置重新载入。".into(),
                );
            }
            let encoded = encode(candidate)?;
            repo.save(candidate)?;
            self.baseline.replace(encoded);
            self.stamp.set(stamp(root));
        }
        Ok(())
    }
}

// The old demo put every plan under "self". Keep explicit edits (categoryId)
// and never apply these sample defaults to a personal workspace.
fn classify_demo_plans(snap: &mut Snapshot) -> bool {
    let mut changed = false;
    for plan in &mut snap.timelines {
        if plan.category != "self" || plan.extra.contains_key("categoryId") {
            continue;
        }
        let category = match (plan.id.as_str(), plan.title.as_str()) {
            ("c4", "旅行计划") => "rest",
            ("c6", "工作项目") | ("c7", "家庭与生活") => "social",
            _ => continue,
        };
        plan.category = category.into();
        changed = true;
    }
    changed
}

fn demo() -> Result<Workspace, String> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Extra {
        annual: Vec<String>,
        plan: String,
        week: Task,
        schedules: Vec<Schedule>,
        fixed_items: Vec<FixedItem>,
    }
    let x: Extra = serde_json::from_str(include_str!("../../fixtures/desktop-demo.json"))
        .map_err(|e| e.to_string())?;
    let mut snapshot = Snapshot::decode(include_str!("../../fixtures/d5-v6.json"))?;
    classify_demo_plans(&mut snapshot);
    for plan in &mut snapshot.timelines {
        for task in &mut plan.tasks {
            if x.annual.contains(&task.id) {
                task.extra.insert("annualFocus".into(), true.into());
            }
        }
    }
    snapshot
        .timelines
        .iter_mut()
        .find(|p| p.id == x.plan)
        .ok_or("演示计划缺失")?
        .tasks
        .push(x.week);
    snapshot.schedules = x.schedules.into_iter().map(Stored::Parsed).collect();
    snapshot.fixed_items = x.fixed_items.into_iter().map(Stored::Parsed).collect();
    Ok(Workspace {
        snapshot,
        preferences: Preferences {
            dark: true,
            ..Default::default()
        },
        ..Default::default()
    })
}

pub(super) fn interval(page: Page, date: NaiveDate) -> (NaiveDateTime, NaiveDateTime) {
    let first = match page {
        Page::Week => planner::start_of_week(date),
        Page::Month => date.with_day(1).unwrap(),
        Page::Year => date.with_ordinal(1).unwrap(),
        _ => date,
    };
    let next = match page {
        Page::Week => first + Duration::days(7),
        Page::Month => first + chrono::Months::new(1),
        Page::Year => first + chrono::Months::new(12),
        _ => first + Duration::days(1),
    };
    (planner::midnight(first), planner::midnight(next))
}
#[derive(Default)]
pub(super) struct Events {
    key: Option<(Page, NaiveDateTime, u64, style::Scheme, i64)>,
    pub cats: Vec<style::CategoryDef>,
    pub all: Vec<EventItem>,
    pub totals: [i64; 3],
    pub cat_totals: Vec<i64>,
    /// Per category, indices into `all` and the minutes they actually contributed.
    pub parts: Vec<Vec<(usize, i64)>>,
    links: Vec<projection::ProjectedSchedule>,
    pub feed_alerts: std::collections::BTreeMap<String, String>,
    feed_mtime: Option<std::time::SystemTime>,
    pub feeds_dirty: bool,
    feed_checked: bool,
}

pub(super) const DEFAULT_SLEEP_ID: &str = "__default_sleep__";

pub(super) fn materialize_default_sleep(
    snap: &mut Snapshot,
    anchor: NaiveDate,
    cat_id: &str,
) -> String {
    if let Some(existing) = snap
        .schedules
        .iter()
        .filter_map(Stored::parsed)
        .find(|s| s.id == "sleep-main")
    {
        return existing.id.clone();
    }
    let base = anchor - Duration::days(30);
    let mut item = Schedule::new(
        "sleep-main".into(),
        "睡眠".into(),
        planner::midnight(base) + Duration::minutes(22 * 60 + 30),
        planner::midnight(base + Duration::days(1)) + Duration::minutes(7 * 60),
        TimeCategory::Rest,
    );
    item.repeats = true;
    item.span = ScheduleSpan::Day;
    item.recurrence_start = Some(planner::midnight(base));
    item.extra.insert("sleep".into(), true.into());
    item.extra.insert("categoryId".into(), cat_id.into());
    snap.schedules.push(Stored::Parsed(item));
    "sleep-main".into()
}

pub(super) fn planned_main_sleep_minutes(
    snap: &Snapshot,
    date: NaiveDate,
    is_rest: impl Fn(NaiveDate) -> bool,
) -> i64 {
    let from = planner::midnight(date - Duration::days(1));
    let to = planner::midnight(date + Duration::days(2));
    let schedules = snap.schedules.iter().filter_map(Stored::parsed);
    let occ = planner::query_schedules(schedules, from, to, None, is_rest);
    // Prefer tonight's planned overnight sleep starting on `date` evening or early `date + 1` post-midnight;
    // fall back to previous night's overnight sleep ending on `date` morning.
    let mut tonight = 0i64;
    let mut last_night = 0i64;
    for o in occ {
        let is_sleep = o
            .source
            .extra
            .get("sleep")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let dur = (o.end - o.start).num_minutes();
        if !is_sleep || dur < 180 {
            continue;
        }
        if (o.start.date() == date && o.start.hour() >= 18)
            || (o.start.date() == date + Duration::days(1) && o.start.hour() < 6)
        {
            tonight += dur;
        } else if o.end.date() == date && o.end.hour() <= 13 {
            last_night += dur;
        }
    }
    match (last_night > 0, tonight > 0) {
        (true, true) => last_night.min(tonight),
        (false, true) => tonight,
        (true, false) => last_night,
        (false, false) => 510,
    }
}

/// If a non-sleep daytime event starts after last night's sleep onset and before
/// that morning's scheduled wake-up time, push that morning's wake-up earlier to `at`.
pub(super) fn push_wake_earlier_if_needed(
    snap: &mut Snapshot,
    at: NaiveDateTime,
) -> Result<bool, String> {
    if at.hour() >= 13 {
        return Ok(false);
    }
    let day = at.date();
    let from = planner::midnight(day - Duration::days(1)) + Duration::hours(12);
    let to = planner::midnight(day) + Duration::hours(14);
    let candidates: Vec<(String, NaiveDate, NaiveDateTime, NaiveDateTime, bool)> =
        planner::query_schedules(
            snap.schedules.iter().filter_map(Stored::parsed),
            from,
            to,
            None,
            |_| false,
        )
        .into_iter()
        .filter(|o| {
            let is_sleep = o
                .source
                .extra
                .get("sleep")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            is_sleep
                && (o.end - o.start).num_minutes() >= 180
                && o.end.date() == day
                && o.end.hour() <= 13
                && at > o.start + Duration::minutes(60)
                && at < o.end
        })
        .map(|o| {
            (
                o.source.id.clone(),
                o.start.date(),
                o.start,
                o.end,
                o.source.is_series(),
            )
        })
        .collect();

    if candidates.is_empty() {
        return Ok(false);
    }
    for (id, occ_date, st, _, is_series) in candidates {
        let src = schedule(snap, &id)?.clone();
        let mut updated = src.clone();
        updated.start = st;
        updated.end = at;
        let mut change = if is_series {
            src.replace_occurrence(occ_date, &updated, planner::ScheduleChangeScope::Occurrence)
                .map_err(|e| e.to_string())?
        } else {
            planner::ScheduleChange {
                updated: Some(updated.clone()),
                added: None,
            }
        };
        if let Some(one) = &mut change.added {
            one.extra.clone_from(&updated.extra);
        } else if let Some(u) = &mut change.updated {
            u.extra.clone_from(&updated.extra);
        }
        change_schedule(snap, &id, change)?;
    }
    style::mark_sleep_adjusted(snap, day);
    Ok(true)
}

impl Events {
    pub fn refresh_feeds(&mut self, root: Option<&std::path::Path>, force_check: bool) {
        let Some(dir) = root else {
            return;
        };
        if !self.feeds_dirty && self.feed_checked && !force_check {
            return;
        }
        self.feed_checked = true;
        let mtime = std::fs::metadata(dir.join("feeds.json"))
            .and_then(|m| m.modified())
            .ok();
        if self.feeds_dirty || mtime != self.feed_mtime {
            self.feed_mtime = mtime;
            self.feeds_dirty = false;
            self.feed_alerts = assistant_ui::read_feed_alerts(Some(dir));
        }
    }

    pub fn update(&mut self, state: &AppState, look: &Look, page: Page, date: NaiveDate) {
        let (start, end) = interval(page, date);
        let scheme = look.scheme(state.preferences().dark);
        let prep_cfg = style::prep_minutes_on(state.snapshot(), date, look.prep_minutes);
        let key = Some((page, start, state.revision(), scheme, prep_cfg));
        if self.key == key {
            return;
        }
        self.key = key;
        let snap = state.snapshot();
        self.cats = style::read_categories(snap, look);
        self.all.clear();
        self.totals = [0; 3];
        self.cat_totals = vec![0; self.cats.len()];
        self.parts = vec![Vec::new(); self.cats.len()];
        self.links.clear();
        if page == Page::Timeline {
            return;
        }
        let whole = (start, end);
        let (start, end) = match page {
            Page::Day => (start, end + Duration::days(1)),
            // Week scrolling needs enough days on either side for a two-week range.
            Page::Week => (start - Duration::days(14), end + Duration::days(14)),
            _ => (start, end),
        };
        let p = state.preferences();
        let sys_locale = super_timeline_rust::platform::system_locale();
        let region = p.rest_day_settings.region_code(sys_locale.as_deref());
        let is_rest = |d: NaiveDate| {
            p.rest_day_settings.is_rest_day(
                d,
                &region,
                p.holiday_cache
                    .values()
                    .find(|r| r.year == d.year() && r.region_code == region),
            )
        };
        let schedules = snap.schedules.iter().filter_map(Stored::parsed);
        // The year page lists yearly schedules only. Don't expand a year's worth
        // of daily routines that its rows never display.
        let span = (page == Page::Year).then_some(ScheduleSpan::Year);
        let occ = planner::query_schedules(schedules, start, end, span, is_rest);
        for item in occ {
            let s = item.source;
            let raw_cat = s
                .extra
                .get("categoryId")
                .and_then(|v| v.as_str())
                .unwrap_or_else(|| s.category.name());
            let cat_idx = style::find_category_index(&self.cats, raw_cat, s.category);
            let cat_def = &self.cats[cat_idx];
            let sub_id = s.extra.get("subCategoryId").and_then(|v| v.as_str());
            let sub = sub_id.and_then(|id| cat_def.subs.iter().find(|x| x.id == id));
            let custom_rgb = s.custom_color_value.or_else(|| {
                s.extra
                    .get("customRgb")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32)
            });
            let shade = s
                .extra
                .get("shade")
                .and_then(|v| v.as_u64())
                .map(|v| v as usize);
            let color = if let Some(raw) = custom_rgb {
                Some(style::adapt_color(raw, scheme.dark))
            } else if let Some(sub) = sub {
                Some(cat_def.sub_color(sub, scheme))
            } else if let Some(sh) = shade {
                let fam = cat_def.family(scheme);
                Some(fam[sh % fam.len()])
            } else {
                None
            };
            let pattern = s
                .extra
                .get("pattern")
                .and_then(|v| v.as_u64())
                .map(|v| v as usize % super::waves::PATTERN_COUNT)
                .or_else(|| sub.map(|x| x.pattern));
            let fuzzy_slot = s
                .extra
                .get("fuzzySlot")
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned);
            let pomo_minutes = s
                .extra
                .get("pomodoroMinutes")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32);
            self.all.push(EventItem {
                source: Source::Schedule(s.id.clone(), item.start.date()),
                title: s.title.clone(),
                cat: cat_def.legacy(),
                cat_idx,
                sub_label: sub.map(|x| x.name.clone()),
                color,
                pattern,
                fuzzy_slot,
                pomo_minutes,
                is_prep: false,
                start: item.start,
                end: item.end,
                done: item.completed,
                sleep: s
                    .extra
                    .get("sleep")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                all_day: s.span == ScheduleSpan::Year
                    || s.extra
                        .get("allDay")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                point: false,
                repeat: s.is_series().then_some(s.span),
            });
        }

        // Month and year build their own timeline rows from placed tasks and
        // count those rows. Only day and week need timed projections and minutes.
        if matches!(page, Page::Month | Page::Year) {
            return;
        }

        // Guarantee cross-night main sleep segments exist in Day view for overnight_guard categories,
        // and attach floating bedtime preparation blocks right ahead of overnight sleep.
        if page == Page::Day
            && let Some((guard_idx, guard_cat)) = self
                .cats
                .iter()
                .enumerate()
                .find(|(_, c)| c.rules.overnight_guard)
        {
            let has_wake = self.all.iter().any(|e| {
                e.cat_idx == guard_idx
                    && e.sleep
                    && (e.end - e.start).num_minutes() >= 180
                    && e.start < planner::midnight(date) + Duration::hours(6)
                    && e.end > planner::midnight(date)
            });
            let has_tonight = self.all.iter().any(|e| {
                e.cat_idx == guard_idx
                    && e.sleep
                    && (e.end - e.start).num_minutes() >= 180
                    && e.start >= planner::midnight(date) + Duration::hours(18)
            });
            if !has_wake {
                let d0 = date - Duration::days(1);
                self.all.push(EventItem {
                    source: Source::Schedule(DEFAULT_SLEEP_ID.into(), d0),
                    title: "睡眠".into(),
                    cat: guard_cat.legacy(),
                    cat_idx: guard_idx,
                    sub_label: None,
                    color: None,
                    pattern: None,
                    fuzzy_slot: None,
                    pomo_minutes: None,
                    is_prep: false,
                    start: planner::midnight(d0) + Duration::minutes(22 * 60 + 30),
                    end: planner::midnight(date) + Duration::minutes(7 * 60),
                    done: false,
                    sleep: true,
                    all_day: false,
                    point: false,
                    repeat: Some(ScheduleSpan::Day),
                });
            }
            if !has_tonight {
                self.all.push(EventItem {
                    source: Source::Schedule(DEFAULT_SLEEP_ID.into(), date),
                    title: "睡眠".into(),
                    cat: guard_cat.legacy(),
                    cat_idx: guard_idx,
                    sub_label: None,
                    color: None,
                    pattern: None,
                    fuzzy_slot: None,
                    pomo_minutes: None,
                    is_prep: false,
                    start: planner::midnight(date) + Duration::minutes(22 * 60 + 30),
                    end: planner::midnight(date + Duration::days(1)) + Duration::minutes(7 * 60),
                    done: false,
                    sleep: true,
                    all_day: false,
                    point: false,
                    repeat: Some(ScheduleSpan::Day),
                });
            }
        }

        if matches!(page, Page::Day | Page::Week) {
            let mut preps = Vec::new();
            for e in &self.all {
                let guard = self
                    .cats
                    .get(e.cat_idx)
                    .is_some_and(|c| c.rules.overnight_guard);
                let dur = (e.end - e.start).num_minutes();
                let evening_or_cross = e.start.hour() >= 18 || e.start.hour() < 5;
                if guard && e.sleep && dur >= 180 && evening_or_cross {
                    // On Day view, only attach floating prep to tonight's sleep (not yesterday's wake card)
                    if page == Page::Day && e.end <= planner::midnight(date) + Duration::hours(13) {
                        continue;
                    }
                    let logical_day = if e.start.hour() < 6 {
                        e.start.date() - Duration::days(1)
                    } else {
                        e.start.date()
                    };
                    let prep_m = style::prep_minutes_on(snap, logical_day, look.prep_minutes);
                    preps.push(EventItem {
                        source: e.source.clone(),
                        title: "睡前准备".into(),
                        cat: e.cat,
                        cat_idx: e.cat_idx,
                        sub_label: None,
                        color: e.color,
                        pattern: e.pattern,
                        fuzzy_slot: None,
                        pomo_minutes: None,
                        is_prep: true,
                        start: e.start - Duration::minutes(prep_m),
                        end: e.start,
                        all_day: false,
                        done: e.done,
                        point: false,
                        sleep: false,
                        repeat: e.repeat,
                    });
                }
            }
            self.all.extend(preps);
        }

        self.links = projection::project_range(
            &snap.timelines,
            start,
            end,
            &[ProjectionLayer::Timed, ProjectionLayer::AllDay],
        );
        for item in &self.links {
            let plan = snap.timelines.iter().find(|p| p.id == item.link.plan_id);
            let task = plan.and_then(|p| model::find(&p.tasks, &item.link.task_id));
            let raw_cat = plan
                .and_then(|p| {
                    p.extra
                        .get("categoryId")
                        .and_then(|v| v.as_str())
                        .or(Some(p.category.as_str()))
                })
                .unwrap_or_else(|| item.category.name());
            let cat_idx = style::find_category_index(&self.cats, raw_cat, item.category);
            let cat_def = &self.cats[cat_idx];
            let plan_pattern = plan
                .and_then(|p| p.extra.get("pattern"))
                .and_then(|v| v.as_u64())
                .map(|v| v as usize % super::waves::PATTERN_COUNT);
            self.all.push(EventItem {
                source: Source::Task(item.link.task_id.clone()),
                title: item.title.clone(),
                cat: cat_def.legacy(),
                cat_idx,
                sub_label: None,
                color: None,
                pattern: plan_pattern,
                fuzzy_slot: task.and_then(|t| super::place::fuzzy(&t.extra)),
                pomo_minutes: task.and_then(|t| super::place::pomodoro(&t.extra)),
                is_prep: false,
                start: item.start,
                end: item.end,
                all_day: item.layer != ProjectionLayer::Timed,
                point: item.start == item.end,
                done: item.completed,
                sleep: false,
                repeat: None,
            });
        }
        // A fixed expense has a date, no clock time. Project it only on that date
        // and keep the original id so both calendar views edit the same payment.
        if page == Page::Day {
            for bill in snap
                .fixed_items
                .iter()
                .filter_map(Stored::parsed)
                .filter(|b| b.due_date(date) == date)
            {
                let cat_idx = super::place::bill_category(&self.cats, bill);
                self.all.push(EventItem {
                    source: Source::Bill(bill.id.clone(), date),
                    title: format!("{}  {}", bill.name, super::month::yuan(bill.amount_fen)),
                    cat: self.cats[cat_idx].legacy(),
                    cat_idx,
                    start: whole.0,
                    end: whole.1,
                    all_day: true,
                    done: bill.is_paid(date),
                    point: false,
                    sleep: false,
                    is_prep: false,
                    repeat: Some(ScheduleSpan::Month),
                    sub_label: None,
                    color: None,
                    pattern: None,
                    fuzzy_slot: None,
                    pomo_minutes: None,
                });
            }
        }
        // Push morning wake-up time earlier if any daytime activity starts before scheduled wake-up.
        if page == Page::Day {
            let earliest_activity = self
                .all
                .iter()
                .filter(|e| {
                    !e.all_day
                        && !e.sleep
                        && !e.is_prep
                        && e.start.date() == date
                        && e.start.hour() < 13
                })
                .map(|e| e.start)
                .min();
            if let Some(early) = earliest_activity {
                for e in &mut self.all {
                    if e.sleep
                        && (e.end - e.start).num_minutes() >= 180
                        && e.end.date() == date
                        && e.end.hour() <= 13
                        && early > e.start + Duration::minutes(60)
                        && early < e.end
                    {
                        e.end = early;
                    }
                }
            }
        }
        self.all.sort_by_key(|e| (e.start, !e.is_prep));
        let (stat_start, stat_end) = if page == Page::Day {
            let first = self
                .all
                .iter()
                .filter(|e| !e.all_day && !e.sleep && !e.is_prep && e.start.date() == date)
                .map(|e| e.start.hour())
                .min()
                .unwrap_or(6);
            let anchor = start + Duration::hours(i64::from(first));
            (anchor, anchor + Duration::days(1))
        } else {
            whole
        };
        // Sorted by start, so what a category has covered so far ends at one point.
        let mut until = vec![stat_start; self.cat_totals.len()];
        let mut until_kind = [stat_start; 3];
        let mut recurring = std::collections::HashMap::new();
        for (index, e) in self.all.iter().enumerate() {
            if matches!(&e.source, Source::Schedule(id, _) if id == DEFAULT_SLEEP_ID) {
                continue;
            }
            if !e.all_day && !e.point {
                let end = e.end.min(stat_end);
                // Time shared by overlapping items counts once.
                let add = |total: &mut i64, until: &mut NaiveDateTime| {
                    *total += (end - e.start.max(*until)).num_minutes().max(0);
                    *until = end.max(*until);
                };
                if let Some(slot) = self.cat_totals.get_mut(e.cat_idx) {
                    let before = *slot;
                    add(slot, &mut until[e.cat_idx]);
                    if *slot > before {
                        let parts = &mut self.parts[e.cat_idx];
                        let minutes = *slot - before;
                        // One slice for all occurrences of the same schedule in the period.
                        if page != Page::Day
                            && let Source::Schedule(id, _) = &e.source
                        {
                            let n =
                                *recurring
                                    .entry((e.cat_idx, id, e.is_prep))
                                    .or_insert_with(|| {
                                        parts.push((index, 0));
                                        parts.len() - 1
                                    });
                            parts[n].1 += minutes;
                        } else {
                            parts.push((index, minutes));
                        }
                    }
                }
                let kind = cat_index(e.cat);
                add(&mut self.totals[kind], &mut until_kind[kind]);
            }
        }
        for parts in &mut self.parts {
            parts.sort_by_key(|&(_, minutes)| std::cmp::Reverse(minutes));
        }
    }
    #[cfg(test)]
    pub fn move_item(
        &self,
        snap: &mut Snapshot,
        key: &Source,
        start: NaiveDateTime,
        end: NaiveDateTime,
        cat: TimeCategory,
    ) -> Result<(), String> {
        self.move_item_to(snap, key, start, end, cat.name(), false)
    }
    pub fn move_item_to(
        &self,
        snap: &mut Snapshot,
        key: &Source,
        start: NaiveDateTime,
        end: NaiveDateTime,
        cat_id: &str,
        clear_fuzzy: bool,
    ) -> Result<(), String> {
        if end < start {
            return Err("结束不能早于开始".into());
        }
        let cat_def = self.cats.iter().find(|c| c.id == cat_id);
        let legacy = cat_def.map_or_else(|| TimeCategory::from_name(cat_id), |c| c.legacy());
        match key {
            Source::Bill(..) => Err("请在固定事项中修改到期日".into()),
            Source::Task(id) => {
                let source = self
                    .links
                    .iter()
                    .find(|e| e.link.task_id == *id)
                    .ok_or("找不到时间线投影")?;
                let edit = projection::ProjectionEdit {
                    start,
                    end,
                    category: legacy,
                    ..source.into()
                };
                projection::edit_projection(
                    snap,
                    &source.link,
                    edit,
                    chrono::Local::now().fixed_offset(),
                )?;
                if let Some(plan) = snap
                    .timelines
                    .iter_mut()
                    .find(|p| p.id == source.link.plan_id)
                {
                    plan.category = legacy.name().into();
                    plan.extra.insert("categoryId".into(), cat_id.into());
                    if clear_fuzzy && let Some(task) = model::find_mut(&mut plan.tasks, id) {
                        task.extra.remove("fuzzySlot");
                    }
                }
                Ok(())
            }
            Source::Schedule(id, date) => {
                let real_id = if id == DEFAULT_SLEEP_ID {
                    materialize_default_sleep(snap, *date, cat_id)
                } else {
                    id.clone()
                };
                let src = schedule(snap, &real_id)?;
                let mut item = src.clone();
                item.start = start;
                item.end = end;
                item.category = legacy;
                item.extra.insert("categoryId".into(), cat_id.into());
                if clear_fuzzy {
                    item.extra.remove("fuzzySlot");
                }
                let is_sleep = item
                    .extra
                    .get("sleep")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                item.completed = self
                    .all
                    .iter()
                    .any(|e| e.source == *key && !e.is_prep && e.done);
                let mut change = src
                    .replace_occurrence(*date, &item, planner::ScheduleChangeScope::Occurrence)
                    .map_err(|e| e.to_string())?;
                if let Some(one) = &mut change.added {
                    one.extra.clone_from(&item.extra);
                } else if let Some(u) = &mut change.updated {
                    u.extra.clone_from(&item.extra);
                }
                change_schedule(snap, &real_id, change)?;
                if is_sleep && (end - start).num_minutes() >= 180 {
                    let logical_day = if start.hour() < 6 {
                        start.date() - Duration::days(1)
                    } else {
                        start.date()
                    };
                    style::mark_sleep_adjusted(snap, logical_day);
                } else if !is_sleep {
                    let _ = push_wake_earlier_if_needed(snap, start)?;
                }
                Ok(())
            }
        }
    }
}
pub(super) fn schedule<'a>(snap: &'a Snapshot, id: &str) -> Result<&'a Schedule, String> {
    snap.schedules
        .iter()
        .filter_map(Stored::parsed)
        .find(|s| s.id == id)
        .ok_or_else(|| "找不到日程".into())
}
pub(super) fn change_schedule(
    snap: &mut Snapshot,
    id: &str,
    change: planner::ScheduleChange,
) -> Result<(), String> {
    let i = snap
        .schedules
        .iter()
        .position(|s| s.parsed().is_some_and(|s| s.id == id))
        .ok_or("找不到日程")?;
    if let Some(s) = change.updated {
        s.validate().map_err(|e| e.to_string())?;
        snap.schedules[i] = Stored::Parsed(s)
    } else {
        snap.schedules.remove(i);
    }
    if let Some(mut s) = change.added {
        if schedule(snap, &s.id).is_ok() {
            s.id = uuid::Uuid::new_v4().to_string()
        }
        s.validate().map_err(|e| e.to_string())?;
        snap.schedules.push(Stored::Parsed(s));
    }
    Ok(())
}
pub(super) fn toggle(snap: &mut Snapshot, key: &Source) -> Result<(), String> {
    match key {
        Source::Bill(id, date) => {
            snap.fixed_items
                .iter_mut()
                .filter_map(Stored::parsed_mut)
                .find(|b| b.id == *id)
                .ok_or("找不到固定事项")?
                .toggle_paid(*date);
            Ok(())
        }
        Source::Task(id) => {
            let i = snap.plan_of(id).ok_or("找不到事项")?;
            let mut task = snap.task(id).unwrap().clone();
            task.completed = !task.completed;
            snap.save_task(i, None, task)
        }
        Source::Schedule(id, date) => {
            let real_id = if id == DEFAULT_SLEEP_ID {
                materialize_default_sleep(snap, *date, "rest")
            } else {
                id.clone()
            };
            let change = schedule(snap, &real_id)?
                .toggle_occurrence(*date)
                .map_err(|e| e.to_string())?;
            change_schedule(snap, &real_id, change)
        }
    }
}
