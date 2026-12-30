//! Shared custom title bar. The only visible top row is the navigation itself.
use super::*;
use egui::{CursorIcon, ResizeDirection, ViewportCommand};

pub(super) const fn two_rows(width: f32) -> bool {
    width < 740.
}

pub(super) const fn height(width: f32) -> f32 {
    if two_rows(width) { 90. } else { 52. }
}

/// Each launch starts with the bar pinned until a control in the header is used.
#[derive(Default)]
pub(super) enum Reveal {
    #[default]
    Startup,
    Active,
    Until(f64),
    FadingOut,
    Hidden,
}
impl Reveal {
    fn activated(&mut self, ctx: &egui::Context, on_timeline: bool) {
        // Only the startup and calendar headers are already fully opaque.
        if !on_timeline || matches!(self, Self::Startup) {
            ctx.animate_bool_with_time(Self::layer().id.with("reveal"), true, 0.);
        }
        *self = Self::Active;
    }

    /// How visible the navigation is this frame, 0 to 1.
    pub fn update(
        &mut self,
        ctx: &egui::Context,
        reduced: bool,
        timeline: &timeline::State,
    ) -> f32 {
        if matches!(self, Self::Startup) {
            return 1.;
        }
        let (time, at, down, tab) = ctx.input(|i| {
            (
                i.time,
                i.pointer.hover_pos(),
                i.pointer.any_down(),
                i.key_pressed(egui::Key::Tab),
            )
        });
        let width = ctx.content_rect().width();
        let shown = !matches!(self, Self::Hidden);
        let near = at.is_some_and(|p| {
            if shown {
                p.y < height(width).max(timeline::HEADER_HEIGHT)
            } else {
                !down
                    && p.y < timeline::HEADER_HEIGHT
                    && (p.y < 12. || !timeline.header_control_at(width, p.x))
            }
        });
        let focused = ctx
            .memory(|m| m.focused())
            .and_then(|id| ctx.read_response(id))
            .is_some_and(|r| r.layer_id == Self::layer());
        if tab {
            *self = Self::Until(time + 3.);
        } else if near || (shown && (focused || egui::Popup::is_any_open(ctx))) {
            *self = Self::Active;
        } else if matches!(self, Self::Active) {
            // Start the grace period on exit, even after a long idle frame.
            *self = Self::Until(time + 0.4);
        }
        if let Self::Until(until) = *self {
            if time >= until {
                *self = Self::FadingOut;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(until - time));
            }
        }
        // Keep the entire bar sensitive while it fades. A symmetric curve lets it
        // reverse from the same opacity if the pointer comes back over a button.
        let opacity = ctx.animate_bool_with_time_and_easing(
            Self::layer().id.with("reveal"),
            !matches!(self, Self::FadingOut | Self::Hidden),
            if reduced { 0. } else { 0.2 },
            egui::emath::ease_in_ease_out,
        );
        if opacity == 0. && matches!(self, Self::FadingOut) {
            *self = Self::Hidden;
        }
        opacity
    }
    fn layer() -> egui::LayerId {
        egui::LayerId::new(egui::Order::Middle, "navigation-overlay".into())
    }
}

/// The navigation laid over the timeline, so showing it never moves a card.
pub(super) fn overlay(
    ctx: &egui::Context,
    v: &View,
    timeline: &mut timeline::State,
    reveal: &mut Reveal,
    store: &data::Store,
    blocked: bool,
    opacity: f32,
) -> Option<Action> {
    let screen = ctx.content_rect();
    let r = Rect::from_min_size(screen.min, vec2(screen.width(), height(screen.width())));
    egui::Area::new(Reveal::layer().id)
        .order(egui::Order::Middle)
        .fixed_pos(r.min)
        .default_size(r.size())
        .movable(false)
        .constrain(false)
        .fade_in(false)
        .show(ctx, |ui| {
            if ui.is_sizing_pass() {
                // Finish the overlay's invisible measuring pass before presenting this frame.
                ctx.request_discard("measure timeline navigation");
            }
            ui.set_opacity(opacity);
            ui.allocate_rect(r, Sense::hover());
            ui.painter().rect_filled(r, 0, v.theme.paper);
            ui.painter()
                .hline(r.x_range(), r.bottom(), Stroke::new(1_f32, v.theme.hair));
            let mut row = ui.new_child(egui::UiBuilder::new().max_rect(r));
            header(&mut row, v, timeline, reveal, store, blocked)
        })
        .inner
}

fn menu_right(r: Rect) -> f32 {
    if two_rows(r.width()) {
        r.right() - 10.
    } else {
        r.right() - 3. * button_width(r.width()) - 12.
    }
}

pub(super) fn exit_hint(ctx: &egui::Context, t: Theme) -> bool {
    let screen = ctx.content_rect();
    let tip = menu_right(screen) - 17.;
    let size = vec2(218., 36.);
    let left = (tip + 46.).min(screen.right() - 10.) - size.x;
    let top = screen.top() + height(screen.width()) + 5.;
    egui::Area::new("demo-exit-hint".into())
        .order(egui::Order::Foreground)
        .fixed_pos(pos2(left, top))
        .default_size(size)
        .movable(false)
        .fade_in(false)
        .show(ctx, |ui| {
            if ui.is_sizing_pass() {
                ctx.request_discard("measure demo hint");
            }
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            let p = ui.painter();
            p.rect(
                r,
                10,
                t.panel,
                Stroke::new(1_f32, t.hair),
                StrokeKind::Inside,
            );
            let arrow = vec![
                pos2(tip - 6., top + 1.),
                pos2(tip, top - 5.),
                pos2(tip + 6., top + 1.),
            ];
            p.add(egui::Shape::convex_polygon(
                arrow.clone(),
                t.panel,
                Stroke::NONE,
            ));
            p.add(egui::Shape::line(arrow, Stroke::new(1_f32, t.hair)));
            text(
                ui,
                r.left_center() + vec2(12., 0.),
                Align2::LEFT_CENTER,
                "演示数据单独保存",
                14.,
                t.ink,
            );
            let button = Rect::from_center_size(r.right_center() - vec2(45., 0.), vec2(76., 30.));
            let exit = ui
                .interact(button, ui.id().with("exit"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            exit.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "退出演示")
            });
            let fill = if exit.hovered() || exit.has_focus() {
                t.today.gamma_multiply(0.86)
            } else {
                t.today
            };
            p.rect_filled(button, 7, fill);
            text(
                ui,
                button.center(),
                Align2::CENTER_CENTER,
                "退出演示",
                14.,
                Color32::from_rgb(15, 32, 54),
            );
            exit.clicked()
        })
        .inner
}

fn button_width(width: f32) -> f32 {
    ((width - 238.) / 3.).clamp(34., 44.).floor()
}

fn maximized(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

fn drag(ui: &Ui, rect: Rect, id: &str) {
    let response = ui.interact(rect, ui.id().with(id), Sense::click_and_drag());
    if response.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!maximized(ui.ctx())));
    } else if response.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

pub(super) fn header(
    ui: &mut Ui,
    v: &View,
    timeline: &mut timeline::State,
    reveal: &mut Reveal,
    store: &data::Store,
    blocked: bool,
) -> Option<Action> {
    let mut action = None;
    let t = v.theme;
    let r = ui.max_rect();
    let width = r.width();
    let two = two_rows(width);
    let y = r.top() + if two { 22. } else { 26. };
    let controls_left = r.right() - 3. * button_width(width);
    let mut x = r.left() + style::gutter(width);
    let room = ((width - 360.) / 60.).clamp(0., 1.);
    let py = if two { r.top() + 65. } else { y };
    let pr = menu_right(r);
    let arrows_end = pr - 72.;
    let arc_end = arrows_end - 125.;
    let arc_start = if two { r.left() + 5. } else { x + 250. };
    let arc = Rect::from_min_max(pos2(arc_start, py - 22.), pos2(arc_end, py + 22.));
    let home_page = v.page == Page::Timeline;
    if !home_page {
        sky::paint(ui, arc, v, store.demo());
    }
    let top = if two { r.top() + 44. } else { r.top() + 5. };
    drag(
        ui,
        Rect::from_min_max(pos2(arc.left(), top), pos2(arc.right(), r.bottom())),
        "sky-drag",
    );
    if blocked {
        ui.disable();
    }
    let mut browsed = false;
    if home_page && !two {
        // The same date is visible underneath the overlay throughout the fade.
        let opacity = ui.opacity();
        ui.set_opacity(1.);
        browsed = timeline.stamp(ui, v);
        ui.set_opacity(opacity);
    }
    for (page, label, key) in [
        (Page::Timeline, "时间线", egui::Key::Num1),
        (Page::Day, "日", egui::Key::Num2),
        (Page::Week, "周", egui::Key::Num3),
        (Page::Month, "月", egui::Key::Num4),
        (Page::Year, "年", egui::Key::Num5),
    ] {
        let w = if page == Page::Timeline {
            58. + 14. * room
        } else {
            33. + 7. * room
        };
        let rect = Rect::from_min_size(pos2(x, y - 16.), vec2(w, 32.));
        if style::nav_item(ui, t, rect, label, v.page == page)
            .on_hover_text(style::hint(ui.ctx(), label, egui::Modifiers::COMMAND, key))
            .clicked()
        {
            action = Some(Action::Go(page, v.date));
        }
        x += w + 2.;
        if page == Page::Timeline {
            x += 10. * room;
        }
    }
    if two {
        drag(
            ui,
            Rect::from_min_max(pos2(x, r.top() + 5.), pos2(controls_left, r.top() + 44.)),
            "tabs-drag",
        );
    }
    let theme_rect = Rect::from_center_size(pos2(pr - 52., py), vec2(32., 32.));
    let theme_resp = ui
        .interact(theme_rect, ui.id().with("toggle-dark"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if theme_resp.hovered() || theme_resp.has_focus() {
        ui.painter().rect_filled(theme_rect, 6, t.hair);
    }
    paint_theme_icon(ui.painter(), theme_rect.center(), t, theme_resp.hovered());
    let label = if t.dark {
        "换成浅色"
    } else {
        "换成深色"
    };
    theme_resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, !blocked, label));
    let theme_resp = theme_resp.on_hover_text(label);
    if theme_resp.clicked() {
        action = Some(Action::ToggleDark(theme_rect.center()));
    }
    let more = style::nav_item(
        ui,
        t,
        Rect::from_center_size(pos2(pr - 17., py), vec2(34., 32.)),
        "···",
        false,
    )
    .on_hover_text("更多操作");
    egui::Popup::menu(&more).show(|ui| {
        ui.set_min_width(132.);
        let keys = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Z);
        let undo = egui::Button::new("撤销").shortcut_text(ui.ctx().format_shortcut(&keys));
        if ui.add_enabled(v.can_undo, undo).clicked() {
            action = Some(Action::Undo);
            ui.close();
        }
        ui.separator();
        for (label, next) in [
            ("新增大类", Action::NewPlan),
            ("管理大类", Action::ManagePlans),
            ("导入 / 导出", Action::Import),
            ("智能体", Action::Agent(None)),
            ("设置", Action::Settings),
        ] {
            if label == "设置" {
                ui.separator();
                let mode = if store.demo() {
                    "退出演示"
                } else {
                    "进入演示模式"
                };
                if store.root().is_some() && ui.button(mode).clicked() {
                    action = Some(Action::SwitchDemo);
                    ui.close();
                }
            }
            if ui.button(label).clicked() {
                action = Some(next);
                ui.close();
            }
        }
    });
    let home = match v.page {
        Page::Timeline | Page::Day => "今天",
        Page::Week => "本周",
        Page::Month => "本月",
        Page::Year => "今年",
    };
    let (back, on, [before, after]) = match v.page {
        Page::Timeline => (
            egui::Key::ArrowLeft,
            egui::Key::ArrowRight,
            ["往前", "往后"],
        ),
        Page::Day => (
            egui::Key::ArrowLeft,
            egui::Key::ArrowRight,
            ["前一天", "后一天"],
        ),
        Page::Week => (egui::Key::PageUp, egui::Key::PageDown, ["上一周", "下一周"]),
        Page::Month => (egui::Key::PageUp, egui::Key::PageDown, ["上个月", "下个月"]),
        Page::Year => (
            egui::Key::ArrowLeft,
            egui::Key::ArrowRight,
            ["上一年", "下一年"],
        ),
    };
    for (dx, w, label, dir, tip, key) in [
        (106., 32., "‹", -1i8, before, back),
        (61., 56., home, 0, "回到今天", egui::Key::T),
        (16., 32., "›", 1, after, on),
    ] {
        if style::nav_item(
            ui,
            t,
            Rect::from_center_size(pos2(arrows_end - dx, py), vec2(w, 32.)),
            label,
            false,
        )
        .on_hover_text(style::hint(ui.ctx(), tip, egui::Modifiers::NONE, key))
        .clicked()
        {
            if v.page == Page::Timeline {
                timeline.browse(dir);
                browsed = true;
            } else {
                let date = if dir == 0 {
                    v.now.date()
                } else {
                    style::shift(v.page, v.date, dir)
                };
                action = Some(Action::Go(v.page, date));
            }
        }
    }
    if action.is_some() || browsed || more.clicked() {
        reveal.activated(ui.ctx(), home_page);
    }
    action
}

fn paint_theme_icon(p: &egui::Painter, c: Pos2, t: Theme, hot: bool) {
    let fg = if hot { t.ink } else { t.muted };
    if t.dark {
        // Sun icon: switch to light mode
        p.circle_stroke(c, 4.0, Stroke::new(1.3_f32, fg));
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::FRAC_PI_4;
            let dir = Vec2::angled(a);
            p.line_segment([c + dir * 6.0, c + dir * 7.8], Stroke::new(1.2_f32, fg));
        }
    } else {
        // Crescent moon icon: switch to dark mode
        let r = 6.2_f32;
        p.circle_filled(c, r, fg);
        let bg = if hot {
            t.paper.lerp_to_gamma(t.ink, 0.14)
        } else {
            t.paper
        };
        p.circle_filled(c + vec2(2.8, -2.0), r * 0.86, bg);
    }
}

fn edge(r: Rect, at: Pos2) -> Option<(ResizeDirection, CursorIcon)> {
    use ResizeDirection::*;
    if !r.contains(at) || r.shrink(5.).contains(at) {
        return None;
    }
    let left = at.x < r.left() + 10.;
    let right = at.x > r.right() - 10.;
    let top = at.y < r.top() + 10.;
    let bottom = at.y > r.bottom() - 10.;
    Some(match (left, right, top, bottom) {
        (true, _, true, _) => (NorthWest, CursorIcon::ResizeNwSe),
        (true, _, _, true) => (SouthWest, CursorIcon::ResizeNeSw),
        (_, true, true, _) => (NorthEast, CursorIcon::ResizeNeSw),
        (_, true, _, true) => (SouthEast, CursorIcon::ResizeNwSe),
        (true, _, _, _) => (West, CursorIcon::ResizeHorizontal),
        (_, true, _, _) => (East, CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (North, CursorIcon::ResizeVertical),
        _ => (South, CursorIcon::ResizeVertical),
    })
}

pub(super) fn window_controls(ctx: &egui::Context, t: Theme, opacity: f32) {
    let r = ctx.content_rect();
    let full = maximized(ctx);
    let w = button_width(r.width());
    let h = if two_rows(r.width()) { 44. } else { 52. };
    let origin = r.right_top() - vec2(3. * w, 0.);
    let layer = egui::Area::new("window-commands".into())
        .order(egui::Order::Foreground)
        .fixed_pos(origin)
        .default_size(vec2(w * 3., h))
        .movable(false)
        .constrain(false)
        .fade_in(false)
        .sense(Sense::hover());
    let controls = |ui: &mut Ui| {
        ui.set_opacity(opacity);
        ui.set_min_size(vec2(w * 3., h));
        for i in 0..3 {
            let rect = Rect::from_min_size(origin + vec2(i as f32 * w, 0.), vec2(w, h));
            let target = if full {
                rect
            } else {
                rect.intersect(r.shrink(5.))
            };
            let (title, cmd) = match i {
                0 => ("最小化", ViewportCommand::Minimized(true)),
                1 => (
                    if full { "还原" } else { "最大化" },
                    ViewportCommand::Maximized(!full),
                ),
                _ => ("关闭窗口", ViewportCommand::Close),
            };
            let response = ui.interact(target, ui.id().with(i), Sense::click());
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
            if response.clicked() {
                ctx.send_viewport_cmd(cmd);
            }
            let hot = response.hovered() || response.has_focus();
            let p = ui.painter();
            if hot {
                let rad = if i == 2 && !full {
                    egui::CornerRadius {
                        nw: 0,
                        ne: 8,
                        sw: 0,
                        se: 0,
                    }
                } else {
                    egui::CornerRadius::ZERO
                };
                p.rect_filled(
                    rect,
                    rad,
                    if i == 2 { style::rgb(0xc42b1c) } else { t.hair },
                );
            }
            let stroke = Stroke::new(
                1.2_f32,
                if hot && i == 2 {
                    Color32::WHITE
                } else if hot {
                    t.ink
                } else {
                    t.muted
                },
            );
            let icon = Rect::from_center_size(rect.center(), vec2(11., 11.));
            match i {
                0 => {
                    p.hline(icon.x_range(), icon.center().y, stroke);
                }
                1 if full => {
                    let front =
                        Rect::from_min_max(icon.min + vec2(0., 3.), icon.max - vec2(3., 0.));
                    p.rect_stroke(front, 1, stroke, StrokeKind::Middle);
                    p.add(egui::Shape::line(
                        vec![
                            front.left_top() + vec2(3., 0.),
                            icon.min + vec2(3., 0.),
                            icon.right_top(),
                            icon.max - vec2(0., 3.),
                            front.max - vec2(0., 3.),
                        ],
                        stroke,
                    ));
                }
                1 => {
                    p.rect_stroke(icon, 1, stroke, StrokeKind::Middle);
                }
                _ => {
                    p.line_segment([icon.min, icon.max], stroke);
                    p.line_segment([icon.left_bottom(), icon.right_top()], stroke);
                }
            }
        }
    };
    if opacity > 0. {
        // Keep the three system commands operable while a modal editor is open.
        ctx.move_to_top(layer.layer());
        layer.show(ctx, controls);
    }
    if !full {
        apply_win11_round_corners(ctx);
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            "window-border".into(),
        ))
        .rect_stroke(r, 8, Stroke::new(1.0_f32, t.hair), StrokeKind::Inside);
    }
    if !full
        && let Some(at) = ctx.pointer_hover_pos()
        && let Some((direction, cursor)) = edge(r, at)
    {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}

#[cfg(windows)]
fn apply_win11_round_corners(ctx: &egui::Context) {
    let applied_id = egui::Id::new("win11-dwm-round");
    if ctx.data(|d| d.get_temp::<bool>(applied_id)) == Some(true) {
        return;
    }
    use windows::Win32::{
        Graphics::Dwm::{
            DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
            DwmSetWindowAttribute,
        },
        System::Threading::GetCurrentProcessId,
        UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    };
    unsafe {
        let hwnd = GetForegroundWindow();
        if !hwnd.is_invalid() {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == GetCurrentProcessId() {
                let pref: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    std::ptr::from_ref(&pref).cast(),
                    std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
                );
                ctx.data_mut(|d| d.insert_temp(applied_id, true));
            }
        }
    }
}

#[cfg(not(windows))]
fn apply_win11_round_corners(_: &egui::Context) {}
