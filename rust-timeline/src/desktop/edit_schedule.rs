use super::*;
use planner::{RepeatDayScope, ScheduleChangeScope, ScheduleDeleteScope};

use super::place::FUZZY_SLOTS;

#[derive(Debug)]
pub(super) struct Form {
    pub item: Schedule,
    pub cats: Vec<style::CategoryDef>,
    pub cat_id: String,
    pub sub_id: Option<String>,
    pub pattern: usize,
    pub shade: usize,
    pub custom_rgb: Option<u32>,
    pub fuzzy_slot: Option<String>,
    pub pomo_minutes: Option<u32>,
    date: Option<NaiveDate>,
    target_date: NaiveDate,
    start: String,
    end: String,
    from: String,
    to: String,
    all_day: bool,
    sleep: bool,
    series: bool,
    edit_scope: ScheduleChangeScope,
    sleep_deficit: Option<i64>,
    adding_sub: bool,
    new_sub_name: String,
    /// Set when a new monthly item is a fixed expense: amount, due day, reminder.
    pub bill: Option<(String, u32, u32)>,
}

fn fmt_date(d: NaiveDateTime) -> String {
    d.format("%Y-%m-%d").to_string()
}
fn fmt_time(d: NaiveDateTime) -> String {
    d.format("%H:%M").to_string()
}
fn parse(d: &str, t: &str) -> Result<NaiveDateTime, String> {
    let date = NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d")
        .map_err(|_| "请填写有效日期，例如 2026-09-24")?;
    if !(1..=9999).contains(&date.year()) {
        return Err("年份须在 1 到 9999 之间".into());
    }
    let m = model::minute(&t.trim().replace('：', ":")).ok_or("请按 09:30 填写时刻")?;
    Ok(planner::midnight(date) + Duration::minutes(m.into()))
}
fn selectors(ui: &mut Ui, t: Theme, accent: Color32, items: &mut Vec<u32>, options: &[&str]) {
    ui.horizontal_wrapped(|ui| {
        for (i, label) in options.iter().enumerate() {
            let n = i as u32 + 1;
            let on = items.contains(&n);
            if widgets::pill_chip(ui, t, label, on, None, accent).clicked() {
                if on {
                    items.retain(|x| *x != n);
                } else {
                    items.push(n);
                    items.sort_unstable();
                }
            }
        }
    });
}

fn shift_date_str(s: &mut String, days: i64) {
    if let Ok(d) = NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d") {
        let next = d + Duration::days(days);
        if (1..=9999).contains(&next.year()) {
            *s = next.format("%Y-%m-%d").to_string();
        }
    }
}

fn shift_time_str(s: &mut String, delta: i32) {
    let cur = model::minute(&s.trim().replace('：', ":")).unwrap_or(540) as i32;
    let next = (cur + delta).rem_euclid(1440) as u32;
    *s = model::clock(next);
}

fn mini_step_btn(ui: &mut Ui, t: Theme, sym: &str, id_salt: impl std::hash::Hash) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 26.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let draw = if resp.is_pointer_button_down_on() {
        r.shrink(0.7)
    } else {
        r
    };
    let p = ui.painter();
    p.rect_filled(
        draw,
        6,
        if resp.hovered() {
            widgets::pill_active_bg(t)
        } else {
            widgets::well_bg(t)
        },
    );
    p.rect_stroke(
        draw,
        6,
        Stroke::new(1.0_f32, widgets::soft_border(t)),
        StrokeKind::Inside,
    );
    p.text(
        draw.center(),
        Align2::CENTER_CENTER,
        sym,
        FontId::new(13.0, egui::FontFamily::Name("bold".into())),
        t.ink,
    );
    let _ = ui.id().with(id_salt);
    resp.clicked()
}

impl Form {
    pub fn new(app: &Desktop, mut item: Schedule, date: Option<NaiveDate>) -> Self {
        let s = app.state.snapshot();
        let cats = style::read_categories(s, &app.look);
        let raw_cat = item
            .extra
            .get("categoryId")
            .and_then(|v| v.as_str())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| item.category.name().to_owned());
        let cat_idx = style::find_category_index(&cats, &raw_cat, item.category);
        let cat_def = &cats[cat_idx];
        let cat_id = cat_def.id.clone();
        let sub_id = item
            .extra
            .get("subCategoryId")
            .and_then(|v| v.as_str())
            .filter(|id| cat_def.subs.iter().any(|sub| sub.id == *id))
            .map(ToOwned::to_owned);
        let active_sub = sub_id
            .as_deref()
            .and_then(|id| cat_def.subs.iter().find(|x| x.id == id));
        let pattern = item
            .extra
            .get("pattern")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize % waves::PATTERN_COUNT)
            .or_else(|| active_sub.map(|x| x.pattern))
            .unwrap_or(cat_def.pattern);
        let shade = item
            .extra
            .get("shade")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize % 5)
            .or_else(|| active_sub.map(|x| x.shade))
            .unwrap_or(0);
        let custom_rgb = item
            .custom_color_value
            .or_else(|| {
                item.extra
                    .get("customRgb")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32)
            })
            .or_else(|| active_sub.and_then(|x| x.custom_color));
        let fuzzy_slot = item
            .extra
            .get("fuzzySlot")
            .and_then(|v| v.as_str())
            .map(ToOwned::to_owned);
        let pomo_minutes = item
            .extra
            .get("pomodoroMinutes")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32);
        let mut all_day = item
            .extra
            .get("allDay")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if cat_def.rules.strict_time {
            all_day = false;
        }
        let sleep = item
            .extra
            .get("sleep")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let series = date.is_some() && item.is_series();
        if let Some(d) = date.filter(|_| series) {
            let diff = d - item.start.date();
            item.start += diff;
            item.end += diff;
            item.completed = item.completed_dates.contains(&d.to_string());
        }
        let target_date = date.unwrap_or_else(|| item.start.date());
        let sleep_deficit = Self::compute_deficit(app, &cats[cat_idx], date.is_none(), target_date);
        let end = if all_day {
            item.end - Duration::seconds(1)
        } else {
            item.end
        };
        Self {
            start: fmt_date(item.start),
            end: fmt_date(end),
            from: fmt_time(item.start),
            to: fmt_time(item.end),
            item,
            cats,
            cat_id,
            sub_id,
            pattern,
            shade,
            custom_rgb,
            fuzzy_slot,
            pomo_minutes,
            date,
            target_date,
            all_day,
            sleep,
            series,
            edit_scope: ScheduleChangeScope::Occurrence,
            sleep_deficit,
            adding_sub: false,
            new_sub_name: String::new(),
            bill: None,
        }
    }

    fn compute_deficit(
        app: &Desktop,
        cat: &style::CategoryDef,
        is_new: bool,
        date: NaiveDate,
    ) -> Option<i64> {
        if !is_new || !cat.rules.overnight_guard {
            return None;
        }
        let snap = app.state.snapshot();
        if !style::is_sleep_adjusted(snap, date) {
            return None;
        }
        let p = app.state.preferences();
        let sys_locale = (!app.store.demo())
            .then(super_timeline_rust::platform::system_locale)
            .flatten();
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
        let planned = data::planned_main_sleep_minutes(snap, date, is_rest);
        let diff = app.look.target_sleep_minutes - planned;
        (diff > 0).then_some(diff)
    }

    fn current_cat_index(&self) -> usize {
        self.cats
            .iter()
            .position(|c| c.id == self.cat_id)
            .unwrap_or(0)
    }

    fn apply_duration_minutes(&mut self, mins: u32) {
        let base_min = if let Some(slot) = &self.fuzzy_slot {
            FUZZY_SLOTS
                .iter()
                .find(|(name, _)| *name == slot)
                .map(|(_, m)| *m)
                .unwrap_or(14 * 60)
        } else {
            model::minute(&self.from.trim().replace('：', ":")).unwrap_or(9 * 60)
        };
        if let Ok(d) = NaiveDate::parse_from_str(self.start.trim(), "%Y-%m-%d") {
            let st = planner::midnight(d) + Duration::minutes(base_min.into());
            let en = st + Duration::minutes(mins.into());
            self.from = fmt_time(st);
            self.end = fmt_date(en);
            self.to = fmt_time(en);
        }
    }

    fn select_category(&mut self, app: &Desktop, idx: usize) {
        let cat = &self.cats[idx];
        self.cat_id = cat.id.clone();
        self.item.category = cat.legacy();
        self.sub_id = None;
        self.pattern = cat.pattern;
        self.shade = 0;
        self.custom_rgb = None;
        if cat.rules.strict_time {
            self.all_day = false;
            self.fuzzy_slot = None;
        }
        if !cat.rules.overnight_guard {
            self.sleep = false;
        }
        self.sleep_deficit = Self::compute_deficit(app, cat, self.date.is_none(), self.target_date);
    }

    pub fn fields(&mut self, ui: &mut Ui, app: &Desktop, t: Theme) {
        editor::name_input(ui, "日程名称", &mut self.item.title);
        ui.add_space(6.0);

        // 顶部顶层大类快选胶囊（直觉决定时间规则）
        let active_idx = self.current_cat_index();
        let mut picked_cat = None;
        ui.horizontal_wrapped(|ui| {
            for (idx, cat) in self.cats.iter().enumerate() {
                let c = cat.base_color(t.scheme);
                let selected = idx == active_idx;
                if widgets::pill_chip(ui, t, &cat.name, selected, Some(c), c).clicked() && !selected
                {
                    picked_cat = Some(idx);
                }
            }
        });
        if let Some(idx) = picked_cat {
            self.select_category(app, idx);
        }

        ui.add_space(8.0);

        // 1. 可爱的时间安排卡片（置顶，打开弹窗第一眼即可拖拽与点选）
        let active_idx = self.current_cat_index();
        let active_cat_color = self.cats[active_idx].base_color(t.scheme);
        let rules = self.cats[active_idx].rules;
        let cat_accent = active_cat_color;
        widgets::section_card(
            ui,
            t,
            "时间安排",
            Some("点时段、拖时间条，或直接填"),
            |ui| {
                if let Some(deficit) = self.sleep_deficit {
                    egui::Frame::new()
                        .fill(t.today.gamma_multiply(if t.dark { 0.14 } else { 0.22 }))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::symmetric(10, 7))
                        .stroke(Stroke::new(1.0_f32, t.today.gamma_multiply(0.55)))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.small(format!(
                                    "当前睡眠较目标少 {deficit} 分钟，是否补全睡眠时间？"
                                ));
                                if widgets::action_button(
                                    ui,
                                    t,
                                    &format!("补全 {deficit} 分钟"),
                                    widgets::ButtonTone::Primary,
                                    true,
                                )
                                .clicked()
                                {
                                    self.sleep = true;
                                    self.all_day = false;
                                    self.apply_duration_minutes(deficit as u32);
                                    self.sleep_deficit = None;
                                }
                            });
                        });
                    ui.add_space(6.0);
                }

                if rules.fuzzy_slots && !self.all_day {
                    if let Some(picked) =
                        widgets::cute_fuzzy_slot_cards(ui, t, &mut self.fuzzy_slot, cat_accent)
                    {
                        match picked {
                            None => self.fuzzy_slot = None,
                            Some(slot) => {
                                self.fuzzy_slot = Some(slot.to_owned());
                                let anchor_min = FUZZY_SLOTS
                                    .iter()
                                    .find(|(n, _)| *n == slot)
                                    .map(|(_, m)| *m)
                                    .unwrap_or(14 * 60);
                                let dur = self.pomo_minutes.unwrap_or(30);
                                if let Ok(d) =
                                    NaiveDate::parse_from_str(self.start.trim(), "%Y-%m-%d")
                                {
                                    let st =
                                        planner::midnight(d) + Duration::minutes(anchor_min.into());
                                    let en = st + Duration::minutes(dur.into());
                                    self.from = fmt_time(st);
                                    self.end = fmt_date(en);
                                    self.to = fmt_time(en);
                                }
                            }
                        }
                    }
                    ui.add_space(6.0);
                }

                if rules.pomodoro && !self.all_day {
                    if let Some(mins) =
                        widgets::cute_pomodoro_pills(ui, t, self.pomo_minutes, cat_accent)
                    {
                        self.pomo_minutes = Some(mins);
                        self.apply_duration_minutes(mins);
                    }
                    ui.add_space(6.0);
                }

                // 交互式 24 小时天色精灵时间条
                if !self.all_day && self.fuzzy_slot.is_none() {
                    let s_min =
                        model::minute(&self.from.trim().replace('：', ":")).unwrap_or(540) as i32;
                    let e_min =
                        model::minute(&self.to.trim().replace('：', ":")).unwrap_or(600) as i32;
                    let overnight = self.end.trim() != self.start.trim() || e_min < s_min;
                    if let Some((ns, ne)) = widgets::cute_day_sky_bar(
                        ui,
                        t,
                        s_min,
                        e_min,
                        overnight,
                        cat_accent,
                        "sched-sky-bar",
                    ) {
                        self.from = model::clock(ns as u32);
                        self.to = model::clock(ne as u32);
                        if !overnight && self.end != self.start {
                            self.end = self.start.clone();
                        }
                    }
                    ui.add_space(6.0);
                }

                // 紧凑起止日期与时刻步进输入
                if self.fuzzy_slot.is_none() {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("开始").size(12.0).color(t.muted));
                        if mini_step_btn(ui, t, "‹", "sd-prev") {
                            shift_date_str(&mut self.start, -1);
                            if !self.sleep {
                                shift_date_str(&mut self.end, -1);
                            }
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut self.start)
                                .margin(egui::Margin::symmetric(7, 5))
                                .desired_width(96.0),
                        );
                        if mini_step_btn(ui, t, "›", "sd-next") {
                            shift_date_str(&mut self.start, 1);
                            if !self.sleep {
                                shift_date_str(&mut self.end, 1);
                            }
                        }
                        if !self.all_day {
                            ui.add_space(4.0);
                            if mini_step_btn(ui, t, "−", "st-prev") {
                                shift_time_str(&mut self.from, -15);
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut self.from)
                                    .margin(egui::Margin::symmetric(7, 5))
                                    .desired_width(54.0),
                            );
                            if mini_step_btn(ui, t, "+", "st-next") {
                                shift_time_str(&mut self.from, 15);
                            }
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("结束").size(12.0).color(t.muted));
                        if mini_step_btn(ui, t, "‹", "ed-prev") {
                            shift_date_str(&mut self.end, -1);
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut self.end)
                                .margin(egui::Margin::symmetric(7, 5))
                                .desired_width(96.0),
                        );
                        if mini_step_btn(ui, t, "›", "ed-next") {
                            shift_date_str(&mut self.end, 1);
                        }
                        if !self.all_day {
                            ui.add_space(4.0);
                            if mini_step_btn(ui, t, "−", "et-prev") {
                                shift_time_str(&mut self.to, -15);
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut self.to)
                                    .margin(egui::Margin::symmetric(7, 5))
                                    .desired_width(54.0),
                            );
                            if mini_step_btn(ui, t, "+", "et-next") {
                                shift_time_str(&mut self.to, 15);
                            }
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("日期").size(12.0).color(t.muted));
                        if mini_step_btn(ui, t, "‹", "fd-prev") {
                            shift_date_str(&mut self.start, -1);
                            self.end = self.start.clone();
                        }
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.start)
                                    .margin(egui::Margin::symmetric(7, 5))
                                    .desired_width(98.0),
                            )
                            .changed()
                        {
                            self.end = self.start.clone();
                        }
                        if mini_step_btn(ui, t, "›", "fd-next") {
                            shift_date_str(&mut self.start, 1);
                            self.end = self.start.clone();
                        }
                        widgets::status_pill(
                            ui,
                            &format!(
                                "{} · {} 分钟",
                                self.fuzzy_slot.as_deref().unwrap_or(""),
                                self.pomo_minutes.unwrap_or(30)
                            ),
                            cat_accent,
                            t.dark,
                        );
                    });
                }

                if let Ok(parsed_day) = NaiveDate::parse_from_str(self.start.trim(), "%Y-%m-%d") {
                    let p = app.state.preferences();
                    let sys_locale = (!app.store.demo())
                        .then(super_timeline_rust::platform::system_locale)
                        .flatten();
                    let region = p.rest_day_settings.region_code(sys_locale.as_deref());
                    let cached = p
                        .holiday_cache
                        .values()
                        .find(|r| r.year == parsed_day.year() && r.region_code == region);
                    let is_rest = p.rest_day_settings.is_rest_day(parsed_day, &region, cached);
                    let (tag, tag_col) = if let Some(data) =
                        cached.filter(|_| p.rest_day_settings.statutory_enabled)
                    {
                        if data.rest_days.contains(&parsed_day) {
                            ("法定节假日（休）", widgets::danger_color(t))
                        } else if data.workday_overrides.contains(&parsed_day) {
                            ("法定调休（班）", widgets::warn_color(t))
                        } else if is_rest {
                            ("休息日", t.cats[2])
                        } else {
                            ("工作日", t.muted)
                        }
                    } else if is_rest {
                        ("休息日", t.cats[2])
                    } else {
                        ("工作日", t.muted)
                    };
                    let wk = ["一", "二", "三", "四", "五", "六", "日"]
                        [parsed_day.weekday().num_days_from_monday() as usize];
                    ui.add_space(5.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{parsed_day}  周{wk}"))
                                .size(12.0)
                                .color(t.muted),
                        );
                        widgets::status_pill(ui, tag, tag_col, t.dark);
                    });
                }

                widgets::card_divider(ui, t);

                // 状态胶囊开关（全天 / 睡眠 / 已完成）
                ui.horizontal_wrapped(|ui| {
                    if !rules.strict_time
                        && widgets::inline_switch(
                            ui,
                            t,
                            "全天",
                            &mut self.all_day,
                            cat_accent,
                            app.look.reduced,
                        )
                        .changed()
                    {
                        if self.all_day {
                            self.fuzzy_slot = None;
                            if self.to == "00:00" && self.end != self.start {
                                self.end = fmt_date(self.item.end - Duration::seconds(1));
                            }
                        } else if self.from == self.to {
                            self.from = "09:00".into();
                            self.to = "10:00".into();
                        }
                    }
                    if rules.overnight_guard {
                        widgets::inline_switch(
                            ui,
                            t,
                            "睡眠",
                            &mut self.sleep,
                            t.cats[2],
                            app.look.reduced,
                        );
                    }
                    if !(self.series && self.edit_scope == ScheduleChangeScope::All) {
                        widgets::inline_switch(
                            ui,
                            t,
                            "已完成",
                            &mut self.item.completed,
                            widgets::success_color(t),
                            app.look.reduced,
                        );
                    }
                });
            },
        );

        ui.add_space(8.0);

        // 2. 小类与纹样外观卡片
        widgets::section_card(ui, t, "小类和纹样", None, |ui| {
            let active_idx = self.current_cat_index();
            let cat_accent = self.cats[active_idx].base_color(t.scheme);
            let mut picked_sub: Option<Option<String>> = None;
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("小类").size(12.0).color(t.muted));
                if widgets::pill_chip(ui, t, "默认", self.sub_id.is_none(), None, cat_accent)
                    .clicked()
                {
                    picked_sub = Some(None);
                }
                for sub in &self.cats[active_idx].subs {
                    let selected = self.sub_id.as_deref() == Some(sub.id.as_str());
                    if widgets::pill_chip(ui, t, &sub.name, selected, None, cat_accent).clicked() {
                        picked_sub = Some(Some(sub.id.clone()));
                    }
                }
                if widgets::pill_chip(ui, t, "＋ 新建小类", self.adding_sub, None, cat_accent)
                    .clicked()
                {
                    self.adding_sub = !self.adding_sub;
                }
            });
            if let Some(choice) = picked_sub {
                self.sub_id = choice;
                let cat = &self.cats[active_idx];
                if let Some(sub) = self
                    .sub_id
                    .as_deref()
                    .and_then(|id| cat.subs.iter().find(|s| s.id == id))
                {
                    self.pattern = sub.pattern;
                    self.shade = sub.shade;
                    self.custom_rgb = sub.custom_color;
                } else {
                    self.pattern = cat.pattern;
                    self.shade = 0;
                    self.custom_rgb = None;
                }
            }
            if self.adding_sub {
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_sub_name)
                            .hint_text("输入小类别名称")
                            .margin(egui::Margin::symmetric(8, 5))
                            .desired_width(156.0),
                    );
                    if widgets::action_button(
                        ui,
                        t,
                        "添加",
                        widgets::ButtonTone::Primary,
                        !self.new_sub_name.trim().is_empty(),
                    )
                    .clicked()
                    {
                        let cat = &mut self.cats[active_idx];
                        let nth = cat.subs.len() + 1;
                        let pat = cat.preset_pattern(nth);
                        let shade = nth % 5;
                        let id = format!("sub-{}", uuid::Uuid::new_v4().simple());
                        cat.subs.push(style::SubCategory {
                            id: id.clone(),
                            name: self.new_sub_name.trim().to_owned(),
                            pattern: pat,
                            shade,
                            custom_color: None,
                        });
                        self.sub_id = Some(id);
                        self.pattern = pat;
                        self.shade = shade;
                        self.custom_rgb = None;
                        self.new_sub_name.clear();
                        self.adding_sub = false;
                    }
                });
            }

            widgets::card_divider(ui, t);

            // 色彩家族衍生色盘 + 18 种无字纹样网格
            let family = self.cats[active_idx].family(t.scheme);
            let active_color = if let Some(raw) = self.custom_rgb {
                style::adapt_color(raw, t.dark)
            } else {
                family[self.shade % family.len()]
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("颜色").size(12.0).color(t.muted));
                for (i, c) in family.into_iter().enumerate() {
                    let selected = self.custom_rgb.is_none() && self.shade == i;
                    if editor::color_dot(ui, c, selected) {
                        self.shade = i;
                        self.custom_rgb = None;
                        self.sync_active_sub_visual();
                    }
                }
                let mut pick = active_color;
                if widgets::custom_color(ui, &mut pick).changed() {
                    self.custom_rgb = Some(style::pack_rgb(pick));
                    self.sync_active_sub_visual();
                }
            });
            ui.add_space(4.0);
            let before_pat = self.pattern;
            style::pattern_grid(ui, t, active_color, &mut self.pattern, app.look.reduced);
            if self.pattern != before_pat {
                self.sync_active_sub_visual();
            }
        });

        ui.add_space(8.0);

        // 3. 重复规则与备注卡片
        widgets::section_card(ui, t, "重复和备注", None, |ui| {
            if self.series {
                ui.label(egui::RichText::new("修改范围").size(12.0).color(t.muted));
                ui.add_space(3.0);
                widgets::segmented_bar(
                    ui,
                    t,
                    &mut self.edit_scope,
                    &[
                        (ScheduleChangeScope::Occurrence, "仅本次"),
                        (ScheduleChangeScope::FromThisDate, "从此日开始"),
                        (ScheduleChangeScope::All, "整个系列"),
                    ],
                    true,
                    "sched-edit-scope",
                );
                ui.add_space(8.0);
            }
            if !self.series || self.edit_scope != ScheduleChangeScope::Occurrence {
                #[derive(Clone, Copy, PartialEq, Eq)]
                enum RepeatPick {
                    None,
                    Day,
                    Week,
                    Month,
                    Year,
                }
                let mut cur_pick = if !self.item.repeats {
                    RepeatPick::None
                } else {
                    match self.item.span {
                        ScheduleSpan::Day => RepeatPick::Day,
                        ScheduleSpan::Week => RepeatPick::Week,
                        ScheduleSpan::Month => RepeatPick::Month,
                        ScheduleSpan::Year => RepeatPick::Year,
                    }
                };
                ui.label(egui::RichText::new("重复周期").size(12.0).color(t.muted));
                ui.add_space(3.0);
                let changed = if self.series {
                    widgets::segmented_bar(
                        ui,
                        t,
                        &mut cur_pick,
                        &[
                            (RepeatPick::Day, "每天"),
                            (RepeatPick::Week, "每周"),
                            (RepeatPick::Month, "每月"),
                            (RepeatPick::Year, "每年"),
                        ],
                        true,
                        "sched-repeat-series",
                    )
                } else {
                    widgets::segmented_bar(
                        ui,
                        t,
                        &mut cur_pick,
                        &[
                            (RepeatPick::None, "不重复"),
                            (RepeatPick::Day, "每天"),
                            (RepeatPick::Week, "每周"),
                            (RepeatPick::Month, "每月"),
                            (RepeatPick::Year, "每年"),
                        ],
                        true,
                        "sched-repeat-single",
                    )
                };
                if changed {
                    match cur_pick {
                        RepeatPick::None => {
                            self.item.repeats = false;
                            self.item.span = ScheduleSpan::Day;
                        }
                        RepeatPick::Day => {
                            self.item.repeats = true;
                            self.item.span = ScheduleSpan::Day;
                        }
                        RepeatPick::Week => {
                            self.item.repeats = true;
                            self.item.span = ScheduleSpan::Week;
                        }
                        RepeatPick::Month => {
                            self.item.repeats = true;
                            self.item.span = ScheduleSpan::Month;
                        }
                        RepeatPick::Year => {
                            self.item.repeats = true;
                            self.item.span = ScheduleSpan::Year;
                        }
                    }
                }
                if self.item.repeats {
                    ui.add_space(7.0);
                    match self.item.span {
                        ScheduleSpan::Day => {
                            widgets::segmented_bar(
                                ui,
                                t,
                                &mut self.item.repeat_day_scope,
                                &[
                                    (RepeatDayScope::AllDates, "全部日期"),
                                    (RepeatDayScope::Workdays, "工作日"),
                                    (RepeatDayScope::RestDays, "休息日"),
                                ],
                                true,
                                "sched-repeat-day-scope",
                            );
                        }
                        ScheduleSpan::Week | ScheduleSpan::Month => {
                            let month = self.item.span == ScheduleSpan::Month;
                            if month && self.date.is_none() {
                                let mut fixed = self.bill.is_some();
                                if widgets::segmented_bar(
                                    ui,
                                    t,
                                    &mut fixed,
                                    &[(false, "按周次和星期"), (true, "固定支出 · 按几号")],
                                    true,
                                    "sched-month-kind",
                                ) {
                                    let day = parse(&self.start, "00:00")
                                        .map_or(self.item.start.day(), |d| d.day());
                                    self.bill = fixed.then(|| (String::new(), day, 2));
                                }
                                ui.add_space(7.0);
                            }
                            if let Some((amount, day, remind)) =
                                self.bill.as_mut().filter(|_| month)
                            {
                                editor::input(ui, "金额（元）", amount);
                                ui.add_space(6.0);
                                widgets::cute_calendar_day_stepper(ui, t, day, remind);
                                ui.add_space(3.0);
                                ui.small("每月这一天到期，在月页打勾表示已付，不占用上面的时间。");
                                widgets::card_divider(ui, t);
                                editor::notes(ui, &mut self.item.notes);
                                return;
                            }
                            if month {
                                selectors(
                                    ui,
                                    t,
                                    active_cat_color,
                                    &mut self.item.month_weeks,
                                    &["第 1 周", "第 2 周", "第 3 周", "第 4 周", "第 5 周"],
                                );
                                ui.add_space(6.0);
                            }
                            widgets::weekday_beads_vec(
                                ui,
                                t,
                                &mut self.item.weekdays,
                                active_cat_color,
                            );
                            ui.add_space(3.0);
                            ui.small("没选的，按开始日期来定。");
                        }
                        ScheduleSpan::Year => {
                            selectors(
                                ui,
                                t,
                                active_cat_color,
                                &mut self.item.months,
                                &[
                                    "1 月", "2 月", "3 月", "4 月", "5 月", "6 月", "7 月", "8 月",
                                    "9 月", "10 月", "11 月", "12 月",
                                ],
                            );
                            ui.add_space(3.0);
                            ui.small("每年的日程按整月记，没选就用开始的那个月。");
                        }
                    }
                }
                widgets::card_divider(ui, t);
            }
            editor::notes(ui, &mut self.item.notes);
        });
    }

    pub(super) fn rule_switches(
        ui: &mut Ui,
        t: Theme,
        rules: &mut style::CategoryRules,
        reduced: bool,
    ) {
        widgets::setting_row(
            ui,
            t,
            "可以只选大概时间",
            Some("不写几点，只选上午、中午、下午或晚上"),
            |ui| {
                if widgets::toggle_switch(
                    ui,
                    t,
                    &mut rules.fuzzy_slots,
                    t.cats[0],
                    reduced,
                    "rule-fuzzy",
                )
                .changed()
                    && rules.fuzzy_slots
                {
                    rules.strict_time = false;
                }
            },
        );
        widgets::card_divider(ui, t);
        widgets::setting_row(
            ui,
            t,
            "快选时长",
            Some("直接点 15、30、45 或 60 分钟"),
            |ui| {
                widgets::toggle_switch(ui, t, &mut rules.pomodoro, t.cats[0], reduced, "rule-pomo");
            },
        );
        widgets::card_divider(ui, t);
        widgets::setting_row(
            ui,
            t,
            "必须写明几点到几点",
            Some("不能选全天，也不能只选大概时间"),
            |ui| {
                if widgets::toggle_switch(
                    ui,
                    t,
                    &mut rules.strict_time,
                    t.cats[1],
                    reduced,
                    "rule-strict",
                )
                .changed()
                    && rules.strict_time
                {
                    rules.fuzzy_slots = false;
                }
            },
        );
        widgets::card_divider(ui, t);
        widgets::setting_row(
            ui,
            t,
            "可以跨到第二天",
            Some("例如 23:30 到次日 07:00，日页会带上起床和睡前准备"),
            |ui| {
                widgets::toggle_switch(
                    ui,
                    t,
                    &mut rules.overnight_guard,
                    t.cats[2],
                    reduced,
                    "rule-overnight",
                );
            },
        );
    }

    fn sync_active_sub_visual(&mut self) {
        let idx = self.current_cat_index();
        if let Some(sub_id) = &self.sub_id
            && let Some(sub) = self.cats[idx].subs.iter_mut().find(|s| s.id == *sub_id)
        {
            sub.pattern = self.pattern;
            sub.shade = self.shade;
            sub.custom_color = self.custom_rgb;
        } else {
            self.cats[idx].pattern = self.pattern;
        }
    }

    pub fn delete_label(&self) -> &'static str {
        if self.series {
            match self.edit_scope {
                ScheduleChangeScope::All => "删除整个系列",
                ScheduleChangeScope::FromThisDate => "删除此日及以后",
                ScheduleChangeScope::Occurrence => "仅删除这一次",
            }
        } else {
            "删除日程"
        }
    }

    pub fn save(&self, snap: &mut Snapshot, delete: bool) -> Result<(), String> {
        style::write_categories(snap, &self.cats);
        let mut item = self.item.clone();
        if item.id == data::DEFAULT_SLEEP_ID {
            if delete {
                return Err("夜间跨夜睡眠必须保留一个，可直接调整起止时间".into());
            }
            item.id = data::materialize_default_sleep(
                snap,
                self.date.unwrap_or(self.target_date),
                &self.cat_id,
            );
        }
        let active_cat = &self.cats[self.current_cat_index()];
        let monthly = item.repeats && item.span == ScheduleSpan::Month;
        if let Some((amount, day, remind)) = self.bill.as_ref().filter(|_| monthly && !delete) {
            let name = item.title.trim();
            if name.is_empty() {
                return Err("请填写日程名称".into());
            }
            let mut bill =
                FixedItem::new(item.id, name.into(), *day, editor::parse_amount(amount)?);
            bill.reminder_days = *remind;
            bill.notes = item.notes;
            bill.extra
                .insert("categoryId".into(), self.cat_id.clone().into());
            snap.fixed_items.push(Stored::Parsed(bill));
            return Ok(());
        }
        if delete {
            let is_main_sleep = self.sleep && (item.end - item.start).num_minutes() >= 180;
            if is_main_sleep && active_cat.rules.overnight_guard {
                let other_overnight = snap
                    .schedules
                    .iter()
                    .filter_map(Stored::parsed)
                    .filter(|s| {
                        s.id != item.id
                            && s.extra
                                .get("sleep")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false)
                            && (s.end - s.start).num_minutes() >= 180
                    })
                    .count();
                if other_overnight == 0 {
                    return Err("夜间跨夜睡眠必须保留一个，可直接调整起止时间".into());
                }
            }
            let scope = match self.edit_scope {
                ScheduleChangeScope::All => ScheduleDeleteScope::All,
                ScheduleChangeScope::FromThisDate => ScheduleDeleteScope::FromThisDate,
                ScheduleChangeScope::Occurrence => ScheduleDeleteScope::Occurrence,
            };
            let change = data::schedule(snap, &item.id)?
                .delete_occurrence(self.date.ok_or("日程尚未保存")?, scope)
                .map_err(|e| e.to_string())?;
            return data::change_schedule(snap, &item.id, change);
        }

        item.title = item.title.trim().into();
        item.category = active_cat.legacy();
        let all_day = self.all_day && !active_cat.rules.strict_time;
        if let Some(slot) = &self.fuzzy_slot
            && active_cat.rules.fuzzy_slots
            && !all_day
        {
            let anchor_min = FUZZY_SLOTS
                .iter()
                .find(|(n, _)| *n == slot)
                .map(|(_, m)| *m)
                .unwrap_or(14 * 60);
            let dur = self.pomo_minutes.unwrap_or(30);
            let d = NaiveDate::parse_from_str(self.start.trim(), "%Y-%m-%d")
                .map_err(|_| "请填写有效日期，例如 2026-09-24")?;
            item.start = planner::midnight(d) + Duration::minutes(anchor_min.into());
            item.end = item.start + Duration::minutes(dur.into());
        } else {
            item.start = parse(&self.start, if all_day { "00:00" } else { &self.from })?;
            item.end = parse(&self.end, if all_day { "00:00" } else { &self.to })?;
            if all_day {
                item.end += Duration::days(1)
            }
        }
        if active_cat.rules.strict_time && item.end <= item.start {
            return Err("这一类要写明几点到几点".into());
        }

        item.extra
            .insert("categoryId".into(), self.cat_id.clone().into());
        if let Some(sub) = &self.sub_id {
            item.extra
                .insert("subCategoryId".into(), sub.clone().into());
        } else {
            item.extra.remove("subCategoryId");
        }
        item.extra
            .insert("pattern".into(), (self.pattern as u64).into());
        item.extra
            .insert("shade".into(), (self.shade as u64).into());
        if let Some(rgb) = self.custom_rgb {
            item.custom_color_value = Some(rgb);
            item.extra.insert("customRgb".into(), (rgb as u64).into());
        } else {
            item.custom_color_value = None;
            item.extra.remove("customRgb");
        }
        if let Some(slot) = &self.fuzzy_slot
            && active_cat.rules.fuzzy_slots
            && !all_day
        {
            item.extra.insert("fuzzySlot".into(), slot.clone().into());
        } else {
            item.extra.remove("fuzzySlot");
        }
        if let Some(pomo) = self.pomo_minutes
            && active_cat.rules.pomodoro
            && !all_day
        {
            item.extra
                .insert("pomodoroMinutes".into(), (pomo as u64).into());
        } else {
            item.extra.remove("pomodoroMinutes");
        }

        let is_sleep = self.sleep && active_cat.rules.overnight_guard;
        for (key, enabled) in [("sleep", is_sleep), ("allDay", all_day)] {
            if enabled {
                item.extra.insert(key.into(), true.into());
            } else {
                item.extra.remove(key);
            }
        }
        if !self.series || self.edit_scope != ScheduleChangeScope::Occurrence {
            if !self.series && item.repeats {
                item.recurrence_start = Some(planner::midnight(item.start.date()));
            }
            if item.span == ScheduleSpan::Year {
                item.start = planner::midnight(item.start.date().with_day(1).unwrap());
                item.end = item.start + chrono::Months::new(1);
                item.recurrence_start = item.recurrence_start.map(|d| d.with_day(1).unwrap());
            }
        }
        item.validate().map_err(|e| e.to_string())?;
        let mark_adjusted = is_sleep && (item.end - item.start).num_minutes() >= 180;
        let logical_day = if item.start.hour() < 6 {
            item.start.date() - Duration::days(1)
        } else {
            item.start.date()
        };
        let Some(date) = self.date else {
            let start_at = item.start;
            let all_day_flag = all_day;
            snap.schedules.push(Stored::Parsed(item));
            if mark_adjusted {
                style::mark_sleep_adjusted(snap, logical_day);
            } else if !is_sleep && !all_day_flag {
                let _ = data::push_wake_earlier_if_needed(snap, start_at)?;
            }
            return Ok(());
        };
        let src = data::schedule(snap, &item.id)?;
        let mut change = if !self.series {
            planner::ScheduleChange {
                updated: Some(item.clone()),
                added: None,
            }
        } else {
            src.replace_occurrence(date, &item, self.edit_scope)
                .map_err(|e| e.to_string())?
        };
        if let Some(one) = &mut change.added {
            one.extra.clone_from(&item.extra)
        } else if let Some(s) = &mut change.updated {
            s.extra.clone_from(&item.extra);
            if self.edit_scope == ScheduleChangeScope::All {
                s.repeats = item.repeats;
                s.span = item.span;
                s.repeat_day_scope = item.repeat_day_scope;
                if item.weekdays != src.weekdays || item.span != src.span {
                    s.weekdays = item.weekdays;
                }
                if item.month_weeks != src.month_weeks || item.span != src.span {
                    s.month_weeks = item.month_weeks;
                }
                if item.months != src.months || item.span != src.span {
                    s.months = item.months;
                }
                s.recurrence_start = item.recurrence_start.or(Some(src.start));
            }
        }
        data::change_schedule(snap, &item.id, change)?;
        if mark_adjusted {
            style::mark_sleep_adjusted(snap, logical_day);
        } else if !is_sleep && !all_day {
            let _ = data::push_wake_earlier_if_needed(snap, item.start)?;
        }
        Ok(())
    }
}
