use super::*;

#[derive(Default)]
pub(super) struct State {
    ring: ring::Ring,
    pub counts: ring::Counts,
    pub year: super::year::State,
}

impl State {
    /// What「新建」makes on the year page: something for a month, in one of the plans.
    pub fn new_item(&self, snap: &Snapshot, cats: &[style::CategoryDef]) -> Action {
        let plan = snap
            .timelines
            .iter()
            .filter(|p| {
                self.year
                    .includes(cats, super::place::plan_category(cats, p))
            })
            .min_by_key(|p| self.year.plan() != Some(&p.id));
        plan.map_or(Action::NewYearPlan, |p| Action::NewTask(p.id.clone(), None))
    }
}

/// The month page asks which day to do things on, the year page which month.
pub(super) fn show(
    ui: &mut Ui,
    v: &View<'_>,
    state: &mut State,
    frame: turn::Frame,
) -> Option<Action> {
    let mut action = paging(ui, v, v.date, if v.page == Page::Year { 12 } else { 1 });
    let v = &View {
        date: frame.date,
        ..*v
    };
    let board = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(
            style::gutter(ui.available_width()) as i8,
            0,
        ))
        .show(ui, |ui| {
            let year = v.page == Page::Year;
            let (bar, create) = style::Toolbar::show(ui, v);
            if year {
                if !v
                    .cats
                    .iter()
                    .enumerate()
                    .any(|(i, _)| state.year.includes(v.cats, i))
                {
                    state.year.select(None);
                }
                year_categories(ui, v, &bar, &mut state.year);
            }
            if create {
                action = Some(match v.page {
                    Page::Year => state.new_item(v.snap, v.cats),
                    _ => Action::NewSchedule(v.date, TimeCategory::SelfTime, 540, 600),
                });
            }
            let mut area = ui.available_rect_before_wrap();
            area.max.y -= 12.;
            let mut body =
                ui.new_child(egui::UiBuilder::new().id_salt("month-body").max_rect(area));
            // Collect exactly the items the page lists, before clipping or expanding.
            let counts = &mut state.counts;
            counts.reset(v.cats.len());
            let result = if year {
                super::year::show(&mut body, v, &mut state.year, frame, counts)
            } else {
                super::month::show(&mut body, v, counts)
            };
            bar.date.on_hover_ui(|ui| {
                let total = counts.totals.iter().sum::<i64>();
                if year {
                    ui.label(format!("完成 {} / {total}", counts.done));
                } else {
                    let due: i64 = v
                        .snap
                        .fixed_items
                        .iter()
                        .filter_map(Stored::parsed)
                        .filter(|b| !b.is_paid(v.date))
                        .map(|b| b.amount_fen)
                        .sum();
                    ui.label(format!(
                        "{}年{}月 · {total} 件",
                        v.date.year(),
                        v.date.month()
                    ));
                    if due > 0 {
                        ui.label(format!("待付 {}", super::month::yuan(due)));
                    }
                }
            });
            state.ring.show(ui, v, bar.ring_center, Some(counts));
            result
        });
    board.inner.or(action)
}

/// Page Up and Page Down turn the month or the year. Arrows also turn the month.
fn paging(ui: &Ui, v: &View<'_>, from: NaiveDate, months: u32) -> Option<Action> {
    use egui::Key;
    if !ui.is_enabled() || egui::Popup::is_any_open(ui.ctx()) || ui.ctx().dragged_id().is_some() {
        return None;
    }
    let pressed = |key| ui.input(|input| input.modifiers.is_none() && input.key_pressed(key));
    let month_arrows = v.page == Page::Month && ui.memory(|mem| mem.focused().is_none());
    let previous = pressed(Key::PageUp) || (month_arrows && pressed(Key::ArrowLeft));
    let next = pressed(Key::PageDown) || (month_arrows && pressed(Key::ArrowRight));
    let date = from.with_day(1).unwrap();
    let months = chrono::Months::new(months);
    let target = match (previous, next) {
        (true, false) => date.checked_sub_months(months)?,
        (false, true) => date.checked_add_months(months)?,
        _ => return None,
    };
    Some(if v.page == Page::Month {
        open_month(v, target)
    } else {
        Action::Go(v.page, target)
    })
}

fn open_month(v: &View<'_>, date: NaiveDate) -> Action {
    let today = v.now.date();
    let target = if today.year() == date.year() && today.month() == date.month() {
        today
    } else {
        date
    };
    Action::Go(Page::Month, target)
}

fn year_categories(ui: &mut Ui, v: &View<'_>, bar: &style::Toolbar, year: &mut super::year::State) {
    let right = bar.new.left() - 16.;
    let options = std::iter::once((None, "全部"))
        .chain(v.cats.iter().map(|cat| {
            let label = match cat.name.as_str() {
                "自我时间" => "自我",
                "社会时间" => "社会",
                "休息时间" => "休息",
                name => name,
            };
            (Some(&cat.id), label)
        }))
        .map(|(id, label)| {
            let width = ui
                .painter()
                .layout_no_wrap(label.into(), FontId::proportional(14.), v.theme.ink)
                .size()
                .x
                + 28.;
            (id, label, width)
        })
        .collect::<Vec<_>>();
    let width = options.iter().map(|option| option.2).sum::<f32>();
    if right - width > bar.row.left() + if bar.stacked { 185. } else { 310. } {
        let mut x = right - width;
        for (id, label, w) in options {
            let r = bar.before(x + w, w);
            if style::nav(ui, v.theme, r, label, year.category.as_ref() == id) {
                year.select(id.cloned());
            }
            x += w;
        }
        return;
    }
    // On a small window, leave space for the date and the add button.
    let (_, label, _) = options
        .iter()
        .find(|o| o.0 == year.category.as_ref())
        .unwrap_or(&options[0]);
    let r = bar.before(right, 80.);
    let button = bar.button(
        ui,
        r,
        v.theme,
        &format!(
            "{} ↓",
            if label.chars().count() > 4 {
                "类别"
            } else {
                label
            }
        ),
    );
    egui::Popup::menu(&button).show(|ui| {
        for (id, name, _) in options {
            if ui
                .selectable_label(year.category.as_ref() == id, name)
                .clicked()
            {
                year.select(id.cloned());
                ui.close();
            }
        }
    });
}
