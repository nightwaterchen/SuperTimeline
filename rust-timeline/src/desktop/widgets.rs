//! Unified custom UI controls and playful celestial time-setting widgets for Super Timeline.
use super::*;
use egui::{CornerRadius, CursorIcon, RichText, Stroke, StrokeKind};
use std::f32::consts::{PI, TAU};

pub(super) fn card_bg(t: Theme) -> Color32 {
    if t.dark {
        t.panel
    } else {
        t.paper.lerp_to_gamma(Color32::WHITE, 0.42)
    }
}

pub(super) fn well_bg(t: Theme) -> Color32 {
    if t.dark {
        t.paper.lerp_to_gamma(Color32::BLACK, 0.24)
    } else {
        t.panel.lerp_to_gamma(t.ink, 0.05)
    }
}

pub(super) fn pill_active_bg(t: Theme) -> Color32 {
    if t.dark {
        t.panel.lerp_to_gamma(t.ink, 0.16)
    } else {
        Color32::from_rgb(251, 249, 245)
    }
}

pub(super) fn soft_border(t: Theme) -> Color32 {
    t.ink.gamma_multiply(if t.dark { 0.12 } else { 0.11 })
}

pub(super) fn danger_color(t: Theme) -> Color32 {
    if t.dark {
        style::rgb(0xff9687)
    } else {
        style::rgb(0xb53c2f)
    }
}

pub(super) fn success_color(t: Theme) -> Color32 {
    if t.dark {
        style::rgb(0x88d47b)
    } else {
        style::rgb(0x2e7d32)
    }
}

pub(super) fn warn_color(t: Theme) -> Color32 {
    if t.dark {
        style::rgb(0xf2c94c)
    } else {
        style::rgb(0xb26a00)
    }
}

/// Group related controls inside a refined rounded card with a clear header.
pub(super) fn section_card(
    ui: &mut Ui,
    t: Theme,
    title: &str,
    subtitle: Option<&str>,
    add_contents: impl FnOnce(&mut Ui),
) {
    if !title.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(title)
                    .size(13.0)
                    .family(egui::FontFamily::Name("bold".into()))
                    .color(t.ink),
            );
            if let Some(sub) = subtitle
                && !sub.is_empty()
            {
                ui.label(RichText::new(sub).size(12.0).color(t.muted));
            }
        });
        ui.add_space(4.0);
    }
    egui::Frame::new()
        .fill(card_bg(t))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(13, 11))
        .stroke(Stroke::new(1.0_f32, soft_border(t)))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

/// Subtle horizontal divider inside a section card.
pub(super) fn card_divider(ui: &mut Ui, t: Theme) {
    ui.add_space(6.0);
    let avail = ui.available_width().max(1.0);
    let (r, _) = ui.allocate_exact_size(vec2(avail, 1.0), Sense::hover());
    ui.painter().hline(
        r.x_range(),
        r.center().y,
        Stroke::new(1.0_f32, t.ink.gamma_multiply(0.08)),
    );
    ui.add_space(6.0);
}

/// Left label + optional description, right-aligned control.
pub(super) fn setting_row(
    ui: &mut Ui,
    t: Theme,
    title: &str,
    desc: Option<&str>,
    control: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(title).size(14.0).color(t.ink));
            if let Some(d) = desc
                && !d.is_empty()
            {
                ui.label(RichText::new(d).size(12.0).color(t.muted));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            control(ui);
        });
    });
}

/// Pill-shaped sliding toggle switch replacing bare checkboxes.
pub(super) fn toggle_switch(
    ui: &mut Ui,
    t: Theme,
    on: &mut bool,
    accent: Color32,
    reduced: bool,
    id_salt: impl std::hash::Hash,
) -> egui::Response {
    let desired = vec2(40.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
    resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let anim_id = ui.id().with(("toggle-sw", id_salt));
    let how_on = if reduced {
        if *on { 1.0 } else { 0.0 }
    } else {
        ui.ctx().animate_bool_with_time(anim_id, *on, 0.14)
    };
    let track_off = well_bg(t).lerp_to_gamma(t.ink, if t.dark { 0.12 } else { 0.10 });
    let track_bg = track_off.lerp_to_gamma(accent, how_on);
    let press_inset = if resp.is_pointer_button_down_on() {
        0.6
    } else {
        0.0
    };
    let draw_rect = rect.shrink(press_inset);
    let radius = draw_rect.height() * 0.5;
    let p = ui.painter();
    p.rect_filled(draw_rect, radius, track_bg);
    if !*on {
        p.rect_stroke(
            draw_rect,
            radius,
            Stroke::new(1.0_f32, soft_border(t)),
            StrokeKind::Inside,
        );
    }
    let knob_r = (draw_rect.height() * 0.5 - 3.0).max(5.0);
    let cx = egui::lerp(
        (draw_rect.left() + knob_r + 3.0)..=(draw_rect.right() - knob_r - 3.0),
        how_on,
    );
    let knob_fill = if t.dark {
        Color32::from_rgb(248, 245, 238)
    } else {
        Color32::WHITE
    };
    p.circle_filled(pos2(cx, draw_rect.center().y), knob_r, knob_fill);
    resp
}

/// Compact inline labeled toggle pill (for dense rows like "全天 / 睡眠 / 已完成").
pub(super) fn inline_switch(
    ui: &mut Ui,
    t: Theme,
    label: &str,
    on: &mut bool,
    accent: Color32,
    reduced: bool,
) -> egui::Response {
    let fg = if *on { t.ink } else { t.muted };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(13.0), fg);
    let w = galley.size().x + 42.0;
    let h = 28.0;
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let p = ui.painter();
    let bg = if *on {
        accent.gamma_multiply(if t.dark { 0.20 } else { 0.14 })
    } else if resp.hovered() {
        well_bg(t).lerp_to_gamma(t.ink, 0.06)
    } else {
        well_bg(t)
    };
    let border = if *on {
        accent.gamma_multiply(0.55)
    } else {
        soft_border(t)
    };
    p.rect_filled(rect, CornerRadius::same(14), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(14),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    let sw_rect = Rect::from_min_size(
        pos2(rect.left() + 6.0, rect.center().y - 7.0),
        vec2(24.0, 14.0),
    );
    let how_on = if reduced {
        if *on { 1.0 } else { 0.0 }
    } else {
        ui.ctx()
            .animate_bool_with_time(ui.id().with(("in-sw", label)), *on, 0.14)
    };
    let sw_off = t.muted.gamma_multiply(0.35);
    p.rect_filled(sw_rect, 7.0, sw_off.lerp_to_gamma(accent, how_on));
    let kx = egui::lerp((sw_rect.left() + 7.0)..=(sw_rect.right() - 7.0), how_on);
    p.circle_filled(
        pos2(kx, sw_rect.center().y),
        4.8,
        Color32::from_rgb(250, 248, 244),
    );
    p.galley(
        pos2(
            sw_rect.right() + 6.0,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        if *on { t.ink } else { t.muted },
    );
    resp
}

/// Unified segmented pill track replacing scattered selectable_label buttons.
pub(super) fn segmented_bar<T: Copy + PartialEq>(
    ui: &mut Ui,
    t: Theme,
    current: &mut T,
    options: &[(T, &str)],
    full_width: bool,
    id_salt: impl std::hash::Hash,
) -> bool {
    if options.is_empty() {
        return false;
    }
    let mut changed = false;
    let h = 30.0_f32;
    let pad = 3.0_f32;
    let n = options.len();
    let widths: Vec<f32> = if full_width {
        let total = ui.available_width().max(120.0);
        let each = ((total - pad * 2.0) / n as f32).max(32.0);
        vec![each; n]
    } else {
        options
            .iter()
            .map(|(_, label)| {
                let g = ui.painter().layout_no_wrap(
                    (*label).to_owned(),
                    FontId::proportional(13.0),
                    t.ink,
                );
                (g.size().x + 18.0).max(46.0)
            })
            .collect()
    };
    let total_w = widths.iter().sum::<f32>() + pad * 2.0;
    let (track, _) = ui.allocate_exact_size(vec2(total_w, h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(track, CornerRadius::same(8), well_bg(t));
    p.rect_stroke(
        track,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, soft_border(t)),
        StrokeKind::Inside,
    );
    let mut x = track.left() + pad;
    let base_id = ui.id().with(("seg", id_salt));
    for (idx, ((val, label), w)) in options.iter().zip(widths.iter()).enumerate() {
        let cell = Rect::from_min_size(pos2(x, track.top() + pad), vec2(*w, h - pad * 2.0));
        x += *w;
        let active = *current == *val;
        let resp = ui
            .interact(cell, base_id.with(idx), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                ui.is_enabled(),
                active,
                *label,
            )
        });
        if resp.clicked() && !active {
            *current = *val;
            changed = true;
        }
        if active {
            let draw = if resp.is_pointer_button_down_on() {
                cell.shrink(0.7)
            } else {
                cell
            };
            p.rect_filled(draw, CornerRadius::same(6), pill_active_bg(t));
            p.rect_stroke(
                draw,
                CornerRadius::same(6),
                Stroke::new(
                    1.0_f32,
                    t.ink.gamma_multiply(if t.dark { 0.16 } else { 0.10 }),
                ),
                StrokeKind::Inside,
            );
        } else if resp.hovered() {
            p.rect_filled(cell, CornerRadius::same(6), t.ink.gamma_multiply(0.05));
        }
        let font = if active {
            FontId::new(13.0, egui::FontFamily::Name("bold".into()))
        } else {
            FontId::proportional(13.0)
        };
        p.text(
            cell.center(),
            Align2::CENTER_CENTER,
            *label,
            font,
            if active || resp.hovered() {
                t.ink
            } else {
                t.muted
            },
        );
    }
    changed
}

/// Interactive pill chip (for category tabs, quick ranges, multi-select tags).
pub(super) fn pill_chip(
    ui: &mut Ui,
    t: Theme,
    label: &str,
    selected: bool,
    dot_color: Option<Color32>,
    accent: Color32,
) -> egui::Response {
    let font = if selected {
        FontId::new(13.0, egui::FontFamily::Name("bold".into()))
    } else {
        FontId::proportional(13.0)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::PLACEHOLDER);
    let dot_space = if dot_color.is_some() { 13.0 } else { 0.0 };
    let w = (galley.size().x + 18.0 + dot_space).max(34.0);
    let h = 27.0_f32;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let draw = if resp.is_pointer_button_down_on() {
        rect.shrink(0.6)
    } else {
        rect
    };
    let bg = if selected {
        accent.gamma_multiply(if t.dark { 0.24 } else { 0.16 })
    } else if resp.hovered() {
        well_bg(t).lerp_to_gamma(t.ink, 0.07)
    } else {
        well_bg(t)
    };
    let stroke = if selected {
        Stroke::new(1.2_f32, accent.gamma_multiply(0.75))
    } else {
        Stroke::new(1.0_f32, soft_border(t))
    };
    let p = ui.painter();
    p.rect_filled(draw, CornerRadius::same(13), bg);
    p.rect_stroke(draw, CornerRadius::same(13), stroke, StrokeKind::Inside);
    let mut text_x = draw.left() + (draw.width() - galley.size().x - dot_space) * 0.5;
    if let Some(dc) = dot_color {
        p.circle_filled(pos2(text_x + 4.0, draw.center().y), 3.6, dc);
        text_x += dot_space;
    }
    let text_col = if selected || resp.hovered() {
        t.ink
    } else {
        t.muted
    };
    p.text(
        pos2(text_x, draw.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        text_col,
    );
    resp
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ButtonTone {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

/// Graded button with subtle tactile press shrink and clear visual hierarchy.
pub(super) fn action_button(
    ui: &mut Ui,
    t: Theme,
    label: &str,
    tone: ButtonTone,
    enabled: bool,
) -> egui::Response {
    let font = if tone == ButtonTone::Primary {
        FontId::new(13.0, egui::FontFamily::Name("bold".into()))
    } else {
        FontId::proportional(13.0)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::PLACEHOLDER);
    // An arrow needs no more than its own square.
    let w = match (label.chars().count(), tone) {
        (1, _) => 30.0,
        (_, ButtonTone::Ghost) => galley.size().x + 24.0,
        _ => (galley.size().x + 24.0).max(58.0),
    };
    let h = 30.0_f32;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, h), sense);
    if enabled {
        resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let draw = if enabled && resp.is_pointer_button_down_on() {
        rect.shrink(0.8)
    } else {
        rect
    };
    let hot = enabled && (resp.hovered() || resp.has_focus());
    let (fill, border, fg) = match tone {
        ButtonTone::Primary => {
            let f = if !enabled {
                t.muted.gamma_multiply(0.3)
            } else if hot {
                t.ink.lerp_to_gamma(t.paper, 0.14)
            } else {
                t.ink
            };
            (f, None, t.paper)
        }
        ButtonTone::Secondary => {
            let f = if hot { pill_active_bg(t) } else { well_bg(t) };
            (
                f,
                Some(Stroke::new(1.0_f32, soft_border(t))),
                if enabled {
                    t.ink
                } else {
                    t.muted.gamma_multiply(0.55)
                },
            )
        }
        ButtonTone::Ghost => {
            let f = if hot {
                t.ink.gamma_multiply(0.08)
            } else {
                Color32::TRANSPARENT
            };
            (
                f,
                None,
                if !enabled {
                    t.muted.gamma_multiply(0.45)
                } else if hot {
                    t.ink
                } else {
                    t.muted
                },
            )
        }
        ButtonTone::Danger => {
            let d = danger_color(t);
            let f = if hot {
                d.gamma_multiply(if t.dark { 0.24 } else { 0.15 })
            } else {
                d.gamma_multiply(if t.dark { 0.12 } else { 0.08 })
            };
            (f, Some(Stroke::new(1.0_f32, d.gamma_multiply(0.45))), d)
        }
    };
    let p = ui.painter();
    if fill != Color32::TRANSPARENT {
        p.rect_filled(draw, CornerRadius::same(7), fill);
    }
    if let Some(st) = border {
        p.rect_stroke(draw, CornerRadius::same(7), st, StrokeKind::Inside);
    }
    p.text(draw.center(), Align2::CENTER_CENTER, label, font, fg);
    resp
}

/// Picks any colour; as large as the swatches it follows.
pub(super) fn custom_color(ui: &mut Ui, color: &mut Color32) -> egui::Response {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size = Vec2::splat(20.);
        ui.color_edit_button_srgba(color)
    })
    .inner
}

/// Compact pill status badge with leading colored dot.
pub(super) fn status_pill(ui: &mut Ui, label: &str, color: Color32, dark: bool) {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(12.0), color);
    let w = galley.size().x + 22.0;
    let h = 21.0;
    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(
        r,
        CornerRadius::same(10),
        color.gamma_multiply(if dark { 0.16 } else { 0.12 }),
    );
    p.circle_filled(pos2(r.left() + 8.5, r.center().y), 3.0, color);
    p.galley(
        pos2(r.left() + 15.0, r.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
}

/// Seven round calendar beads for Monday..Sunday selection.
pub(super) fn weekday_beads(
    ui: &mut Ui,
    t: Theme,
    selected: &mut std::collections::BTreeSet<u32>,
    accent: Color32,
) {
    let names = [
        (1u32, "一"),
        (2, "二"),
        (3, "三"),
        (4, "四"),
        (5, "五"),
        (6, "六"),
        (7, "日"),
    ];
    let avail = ui.available_width().max(210.0);
    let gap = 6.0_f32;
    let size = ((avail - gap * 6.0) / 7.0).clamp(26.0, 34.0).floor();
    let total_w = size * 7.0 + gap * 6.0;
    let (row, _) = ui.allocate_exact_size(vec2(total_w, size), Sense::hover());
    let p = ui.painter();
    for (idx, (day, name)) in names.into_iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(row.left() + idx as f32 * (size + gap), row.top()),
            vec2(size, size),
        );
        let active = selected.contains(&day);
        let resp = ui
            .interact(cell, ui.id().with(("wk-bead", day)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            if active {
                selected.remove(&day);
            } else {
                selected.insert(day);
            }
        }
        let draw = if resp.is_pointer_button_down_on() {
            cell.shrink(0.8)
        } else {
            cell
        };
        let r = draw.height() * 0.5;
        let is_weekend = day >= 6;
        let fill = if active {
            accent
        } else if resp.hovered() {
            well_bg(t).lerp_to_gamma(t.ink, 0.08)
        } else {
            well_bg(t)
        };
        p.circle_filled(draw.center(), r, fill);
        if !active {
            p.circle_stroke(draw.center(), r - 0.5, Stroke::new(1.0_f32, soft_border(t)));
        }
        let fg = if active {
            if t.dark {
                style::rgb(0x0f1929)
            } else {
                Color32::WHITE
            }
        } else if is_weekend {
            danger_color(t).gamma_multiply(0.85)
        } else {
            t.ink
        };
        p.text(
            draw.center(),
            Align2::CENTER_CENTER,
            name,
            if active {
                FontId::new(13.0, egui::FontFamily::Name("bold".into()))
            } else {
                FontId::proportional(13.0)
            },
            fg,
        );
    }
}

/// Seven round beads backed by Vec<u32> (for schedule recurrence weekdays).
pub(super) fn weekday_beads_vec(ui: &mut Ui, t: Theme, items: &mut Vec<u32>, accent: Color32) {
    let mut set: std::collections::BTreeSet<u32> = items.iter().copied().collect();
    weekday_beads(ui, t, &mut set, accent);
    *items = set.into_iter().collect();
}

/// Visual miniature window cards for choosing Warm Paper Light vs Midnight Ink Dark.
pub(super) fn theme_preview_picker(ui: &mut Ui, t: Theme, look: &Look, dark: &mut bool) {
    let avail = ui.available_width().max(200.0);
    let gap = 10.0_f32;
    let card_w = ((avail - gap) * 0.5).floor();
    let card_h = 74.0_f32;
    let (row, _) = ui.allocate_exact_size(vec2(avail, card_h), Sense::hover());
    let specs = [(false, "浅色"), (true, "深色")].map(|(is_dark, name)| {
        let look = look.theme(is_dark);
        (
            is_dark,
            name,
            look.paper,
            look.panel,
            look.ink,
            look.cats[0],
            look.today,
        )
    });
    let p = ui.painter();
    for (idx, (is_dark, name, bg, panel, ink, acc, sun)) in specs.into_iter().enumerate() {
        let rect = Rect::from_min_size(
            pos2(row.left() + idx as f32 * (card_w + gap), row.top()),
            vec2(card_w, card_h),
        );
        let selected = *dark == is_dark;
        let resp = ui
            .interact(rect, ui.id().with(("theme-card", is_dark)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            *dark = is_dark;
        }
        let draw = if resp.is_pointer_button_down_on() {
            rect.shrink(0.8)
        } else {
            rect
        };
        let outer_bg = if selected {
            t.cats[0].gamma_multiply(if t.dark { 0.16 } else { 0.10 })
        } else if resp.hovered() {
            well_bg(t).lerp_to_gamma(t.ink, 0.04)
        } else {
            well_bg(t)
        };
        let border = if selected {
            Stroke::new(1.8_f32, t.cats[0])
        } else {
            Stroke::new(1.0_f32, soft_border(t))
        };
        p.rect_filled(draw, CornerRadius::same(9), outer_bg);
        p.rect_stroke(draw, CornerRadius::same(9), border, StrokeKind::Inside);

        // Miniature app window preview on left
        let mini = Rect::from_min_size(draw.min + vec2(9.0, 9.0), vec2(74.0, 56.0));
        p.rect_filled(mini, CornerRadius::same(5), bg);
        p.rect_stroke(
            mini,
            CornerRadius::same(5),
            Stroke::new(0.8_f32, ink.gamma_multiply(0.22)),
            StrokeKind::Inside,
        );
        // Mini header & solar arc hint
        p.hline(
            (mini.left() + 5.0)..=(mini.right() - 5.0),
            mini.top() + 12.0,
            Stroke::new(0.7_f32, ink.gamma_multiply(0.22)),
        );
        p.circle_filled(pos2(mini.center().x, mini.top() + 7.5), 2.2, sun);
        // Mini schedule cards inside
        let c1 = Rect::from_min_size(mini.min + vec2(6.0, 17.0), vec2(28.0, 14.0));
        let c2 = Rect::from_min_size(mini.min + vec2(38.0, 17.0), vec2(30.0, 22.0));
        let c3 = Rect::from_min_size(mini.min + vec2(6.0, 35.0), vec2(28.0, 14.0));
        p.rect_filled(c1, CornerRadius::same(3), acc.gamma_multiply(0.85));
        p.rect_filled(c2, CornerRadius::same(3), panel);
        p.rect_filled(
            Rect::from_min_size(c2.min, vec2(3.0, c2.height())),
            CornerRadius::same(2),
            acc,
        );
        p.rect_filled(c3, CornerRadius::same(3), panel);

        // Label + active check indicator on right
        let text_x = mini.right() + 11.0;
        p.text(
            pos2(
                text_x,
                draw.center().y - if card_w >= 180.0 { 8.0 } else { 0.0 },
            ),
            Align2::LEFT_CENTER,
            name,
            FontId::new(14.0, egui::FontFamily::Name("bold".into())),
            t.ink,
        );
        if card_w >= 180.0 {
            p.text(
                pos2(text_x, draw.center().y + 10.0),
                Align2::LEFT_CENTER,
                if is_dark {
                    "低眩光护眼"
                } else {
                    "柔纸日间感"
                },
                FontId::proportional(12.0),
                t.muted,
            );
        }
        if selected {
            let badge = pos2(draw.right() - 13.0, draw.top() + 13.0);
            p.circle_filled(badge, 6.5, t.cats[0]);
            p.line_segment(
                [badge + vec2(-3.0, 0.0), badge + vec2(-0.8, 2.3)],
                Stroke::new(1.5_f32, Color32::WHITE),
            );
            p.line_segment(
                [badge + vec2(-0.8, 2.3), badge + vec2(3.2, -2.2)],
                Stroke::new(1.5_f32, Color32::WHITE),
            );
        }
    }
}

/// A grid of small choice cards; `preview` paints the strip above each name.
fn choice_cards(
    ui: &mut Ui,
    t: Theme,
    salt: &str,
    columns: usize,
    names: &[&str],
    picked: &mut usize,
    preview: impl Fn(&egui::Painter, usize, Rect),
) {
    let gap = 8.0_f32;
    let height = 50.0_f32;
    let width = ((ui.available_width() + gap) / columns as f32 - gap).floor();
    let rows = names.len().div_ceil(columns) as f32;
    let (area, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), rows * (height + gap) - gap),
        Sense::hover(),
    );
    for (i, name) in names.iter().enumerate() {
        let r = Rect::from_min_size(
            area.min
                + vec2(
                    (i % columns) as f32 * (width + gap),
                    (i / columns) as f32 * (height + gap),
                ),
            vec2(width, height),
        );
        let resp = ui
            .interact(r, ui.id().with((salt, i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let on = *picked == i;
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, *name)
        });
        if resp.clicked() {
            *picked = i;
        }
        let p = ui.painter();
        p.rect_filled(
            r,
            9,
            if resp.hovered() {
                well_bg(t).lerp_to_gamma(t.ink, 0.04)
            } else {
                well_bg(t)
            },
        );
        let border = if on || resp.has_focus() {
            Stroke::new(1.8_f32, t.ink)
        } else {
            Stroke::new(1.0_f32, soft_border(t))
        };
        p.rect_stroke(r, 9, border, StrokeKind::Inside);
        preview(
            p,
            i,
            Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(width - 16.0, 18.0)),
        );
        p.text(
            pos2(r.left() + 9.0, r.bottom() - 12.0),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(12.0),
            if on { t.ink } else { t.muted },
        );
    }
}

/// Page background for the current mode: paper, panel and ink.
pub(super) fn ground_cards(ui: &mut Ui, t: Theme, look: &mut Look, dark: bool) {
    let names: Vec<&str> = style::sets(dark).iter().map(|s| s.name).collect();
    let shown: Vec<Theme> = (0..names.len())
        .map(|i| {
            let mut look = look.clone();
            look.ground[usize::from(dark)] = i;
            look.theme(dark)
        })
        .collect();
    let picked = &mut look.ground[usize::from(dark)];
    let columns = if ui.available_width() < 340.0 { 2 } else { 4 };
    choice_cards(
        ui,
        t,
        "settings-ground",
        columns,
        &names,
        picked,
        |p, i, r| {
            let s = shown[i];
            p.rect(
                r,
                5,
                s.paper,
                Stroke::new(1.0_f32, s.hair),
                StrokeKind::Inside,
            );
            let panel =
                Rect::from_min_max(pos2(r.center().x, r.top() + 4.0), r.max - vec2(4.0, 4.0));
            p.rect_filled(panel, 3, s.panel);
            p.text(
                r.left_center() + vec2(8.0, 0.0),
                Align2::LEFT_CENTER,
                "字",
                FontId::proportional(12.0),
                s.ink,
            );
        },
    );
}

/// Category, timeline and today colours for the current mode.
pub(super) fn set_cards(ui: &mut Ui, t: Theme, look: &mut Look, dark: bool) {
    let names: Vec<&str> = style::sets(dark).iter().map(|s| s.name).collect();
    let picked = &mut look.set[usize::from(dark)];
    choice_cards(ui, t, "settings-set", 2, &names, picked, |p, i, r| {
        let colors = Look::palette(style::Scheme { dark, set: i });
        let w = r.width() / colors.len() as f32;
        for (n, c) in colors.into_iter().enumerate() {
            let cell =
                Rect::from_min_size(r.min + vec2(n as f32 * w, 0.0), vec2(w - 3.0, r.height()));
            p.rect_filled(cell, 4, c);
        }
    });
}

/// Visual cards for Multi-color vs Mono-color schedule card mode.
pub(super) fn color_mode_cards(ui: &mut Ui, t: Theme, look: &mut Look, dark: bool) {
    let palette = Look::palette(look.scheme(dark));
    let avail = ui.available_width().max(200.0);
    let gap = 10.0_f32;
    let card_w = ((avail - gap) * 0.5).floor();
    let card_h = 54.0_f32;
    let (row, _) = ui.allocate_exact_size(vec2(avail, card_h), Sense::hover());
    let mono_col = palette[look.mono.unwrap_or(look.colors[0]) % palette.len()];
    let modes = [
        (
            false,
            "分色系",
            "三类独立辨识色",
            [
                palette[look.colors[0] % palette.len()],
                palette[look.colors[1] % palette.len()],
                palette[look.colors[2] % palette.len()],
            ],
        ),
        (
            true,
            "同色系",
            "日程卡统一单色调",
            [
                mono_col,
                mono_col.gamma_multiply(0.72),
                mono_col.gamma_multiply(0.45),
            ],
        ),
    ];
    let p = ui.painter();
    for (idx, (is_mono, title, sub, bars)) in modes.into_iter().enumerate() {
        let rect = Rect::from_min_size(
            pos2(row.left() + idx as f32 * (card_w + gap), row.top()),
            vec2(card_w, card_h),
        );
        let selected = look.mono.is_some() == is_mono;
        let resp = ui
            .interact(rect, ui.id().with(("color-mode", is_mono)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            look.mono = if is_mono { Some(look.colors[0]) } else { None };
        }
        let draw = if resp.is_pointer_button_down_on() {
            rect.shrink(0.8)
        } else {
            rect
        };
        let fill = if selected {
            t.cats[0].gamma_multiply(if t.dark { 0.15 } else { 0.10 })
        } else if resp.hovered() {
            well_bg(t).lerp_to_gamma(t.ink, 0.04)
        } else {
            well_bg(t)
        };
        let border = if selected {
            Stroke::new(1.6_f32, t.cats[0])
        } else {
            Stroke::new(1.0_f32, soft_border(t))
        };
        p.rect_filled(draw, CornerRadius::same(9), fill);
        p.rect_stroke(draw, CornerRadius::same(9), border, StrokeKind::Inside);

        // Mini 3-bar swatch preview
        for (i, col) in bars.into_iter().enumerate() {
            let bar = Rect::from_min_size(
                draw.min + vec2(11.0 + i as f32 * 9.0, 12.0),
                vec2(6.5, 30.0),
            );
            p.rect_filled(bar, CornerRadius::same(3), col);
        }
        p.text(
            pos2(draw.left() + 45.0, draw.center().y - 8.0),
            Align2::LEFT_CENTER,
            title,
            FontId::new(13.0, egui::FontFamily::Name("bold".into())),
            t.ink,
        );
        p.text(
            pos2(draw.left() + 45.0, draw.center().y + 9.0),
            Align2::LEFT_CENTER,
            sub,
            FontId::proportional(12.0),
            t.muted,
        );
    }
    if let Some(mono) = &mut look.mono {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("统一主色").size(12.0).color(t.muted));
            for (i, color) in palette.into_iter().enumerate() {
                if editor::color_dot(ui, color, *mono == i) {
                    *mono = i;
                }
            }
        });
    }
}

/// Format a Color32 as `#rrggbb`.
pub(super) fn hex_color(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// Refined integer stepper (`−` [value] `+`) replacing raw egui DragValue.
pub(super) fn number_stepper(
    ui: &mut Ui,
    t: Theme,
    value: &mut i32,
    min: i32,
    max: i32,
    id_salt: impl std::hash::Hash,
) {
    let base_id = ui.id().with(("num-step", id_salt));
    let (row, _) = ui.allocate_exact_size(vec2(106.0, 28.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(row, CornerRadius::same(8), well_bg(t));
    p.rect_stroke(
        row,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, soft_border(t)),
        StrokeKind::Inside,
    );
    let left_r = Rect::from_min_size(row.min + vec2(2.0, 2.0), vec2(26.0, 24.0));
    let right_r = Rect::from_min_size(pos2(row.right() - 28.0, row.top() + 2.0), vec2(26.0, 24.0));
    for (r, sym, delta, idx) in [(left_r, "−", -1i32, 0u8), (right_r, "+", 1i32, 1u8)] {
        let can = (delta < 0 && *value > min) || (delta > 0 && *value < max);
        let resp = ui
            .interact(r, base_id.with(idx), Sense::click())
            .on_hover_cursor(if can {
                CursorIcon::PointingHand
            } else {
                CursorIcon::Default
            });
        if can && resp.clicked() {
            *value = (*value + delta).clamp(min, max);
        }
        if can && resp.hovered() {
            p.rect_filled(r, CornerRadius::same(6), pill_active_bg(t));
        }
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            sym,
            FontId::new(14.0, egui::FontFamily::Name("bold".into())),
            if can {
                t.ink
            } else {
                t.muted.gamma_multiply(0.4)
            },
        );
    }
    p.text(
        row.center(),
        Align2::CENTER_CENTER,
        format!("{}", *value),
        FontId::new(14.0, egui::FontFamily::Name("bold".into())),
        t.ink,
    );
}

/// Display enabled category rules as crisp visual pills matching the Day view.
pub(super) fn category_rule_pills(
    ui: &mut Ui,
    t: Theme,
    rules: style::CategoryRules,
    accent: Color32,
) {
    let mut tags: Vec<(&str, Color32)> = Vec::new();
    if rules.fuzzy_slots {
        tags.push(("可以只选大概时间", accent));
    }
    if rules.pomodoro {
        tags.push((
            "快选时长",
            style::rgb(if t.dark { 0xf27d63 } else { 0xd9563c }),
        ));
    }
    if rules.strict_time {
        tags.push(("必须写明几点到几点", t.cats[1]));
    }
    if rules.overnight_guard {
        tags.push(("可以跨到第二天", t.cats[2]));
    }
    if tags.is_empty() {
        tags.push(("时间随意填", t.muted));
    }
    ui.horizontal_wrapped(|ui| {
        for (label, col) in tags {
            status_pill(ui, label, col, t.dark);
        }
    });
}

// ============================================================================
// Playful Celestial Time-Setting Widgets
// ============================================================================

#[derive(Clone, Copy)]
enum SleepMood {
    Short, // < 6h
    Tight, // 6h..7h
    Cozy,  // 7h..9h
    Deep,  // > 9h
}

fn sleep_mood(mins: i64) -> (SleepMood, &'static str) {
    if mins < 360 {
        (SleepMood::Short, "有点偏短啦，记得留小睡")
    } else if mins < 420 {
        (SleepMood::Tight, "略紧，保持规律作息")
    } else if mins <= 540 {
        (SleepMood::Cozy, "黄金元气节律")
    } else {
        (SleepMood::Deep, "深度充沛充电")
    }
}

/// Pure-vector cute crescent moon mascot whose expression reacts to target sleep duration.
fn draw_cute_moon_mascot(p: &egui::Painter, c: Pos2, r: f32, mood: SleepMood, t: Theme) {
    let moon_fill = match mood {
        SleepMood::Short => style::rgb(if t.dark { 0x9bb3cf } else { 0x738ead }),
        SleepMood::Tight => style::rgb(if t.dark { 0xf0c979 } else { 0xd49b35 }),
        SleepMood::Cozy => style::rgb(if t.dark { 0xf6d469 } else { 0xe0a826 }),
        SleepMood::Deep => style::rgb(if t.dark { 0xb7a7f2 } else { 0x7b67c4 }),
    };
    let halo = moon_fill.gamma_multiply(if t.dark { 0.16 } else { 0.14 });
    p.circle_filled(c, r * 1.48, halo);
    p.circle_filled(c, r * 1.15, halo);
    p.circle_filled(c, r, moon_fill);
    // Tiny top-left shine highlight on moon body
    p.circle_filled(
        c + vec2(-r * 0.34, -r * 0.34),
        r * 0.22,
        Color32::WHITE.gamma_multiply(0.32),
    );
    let face_ink = style::rgb(0x1b2638);
    let blush = style::rgb(0xff8e8e).gamma_multiply(0.45);
    match mood {
        SleepMood::Short => {
            // Droopy sleepy eyes + sweat drop
            p.line_segment(
                [
                    c + vec2(-r * 0.42, -r * 0.06),
                    c + vec2(-r * 0.14, r * 0.08),
                ],
                Stroke::new(1.5_f32, face_ink),
            );
            p.line_segment(
                [c + vec2(r * 0.42, -r * 0.06), c + vec2(r * 0.14, r * 0.08)],
                Stroke::new(1.5_f32, face_ink),
            );
            p.circle_stroke(
                c + vec2(0.0, r * 0.34),
                r * 0.13,
                Stroke::new(1.3_f32, face_ink),
            );
            // Cute sweat bead top-right
            let drop = c + vec2(r * 0.85, -r * 0.65);
            p.circle_filled(drop, 2.7, style::rgb(0x7cc8ff));
        }
        SleepMood::Tight => {
            // Half-closed eyes + small yawn
            p.line_segment(
                [
                    c + vec2(-r * 0.40, -r * 0.05),
                    c + vec2(-r * 0.12, -r * 0.05),
                ],
                Stroke::new(1.6_f32, face_ink),
            );
            p.line_segment(
                [c + vec2(r * 0.12, -r * 0.05), c + vec2(r * 0.40, -r * 0.05)],
                Stroke::new(1.6_f32, face_ink),
            );
            p.circle_filled(
                c + vec2(0.0, r * 0.28),
                r * 0.16,
                face_ink.gamma_multiply(0.85),
            );
            p.circle_filled(c + vec2(-r * 0.45, r * 0.20), r * 0.14, blush);
            p.circle_filled(c + vec2(r * 0.45, r * 0.20), r * 0.14, blush);
        }
        SleepMood::Cozy => {
            // Happy curved "^ ^" smiling eyes + rosy cheeks + tiny floating stars
            for sign in [-1.0_f32, 1.0] {
                let ex = c.x + sign * r * 0.28;
                let ey = c.y - r * 0.04;
                let pts = [
                    pos2(ex - r * 0.16, ey + r * 0.06),
                    pos2(ex, ey - r * 0.10),
                    pos2(ex + r * 0.16, ey + r * 0.06),
                ];
                p.add(egui::Shape::line(
                    pts.to_vec(),
                    Stroke::new(1.6_f32, face_ink),
                ));
            }
            let mouth = [
                pos2(c.x - r * 0.14, c.y + r * 0.24),
                pos2(c.x, c.y + r * 0.34),
                pos2(c.x + r * 0.14, c.y + r * 0.24),
            ];
            p.add(egui::Shape::line(
                mouth.to_vec(),
                Stroke::new(1.5_f32, face_ink),
            ));
            p.circle_filled(c + vec2(-r * 0.48, r * 0.18), r * 0.16, blush);
            p.circle_filled(c + vec2(r * 0.48, r * 0.18), r * 0.16, blush);
            draw_sparkle(p, c + vec2(r * 1.05, -r * 0.72), 3.6, moon_fill);
            draw_sparkle(
                p,
                c + vec2(-r * 1.02, -r * 0.55),
                2.3,
                moon_fill.gamma_multiply(0.75),
            );
        }
        SleepMood::Deep => {
            // Peaceful closed "u u" eyes + fluffy cloud blanket at bottom + stars
            for sign in [-1.0_f32, 1.0] {
                let ex = c.x + sign * r * 0.27;
                let ey = c.y - r * 0.08;
                let pts = [
                    pos2(ex - r * 0.15, ey - r * 0.03),
                    pos2(ex, ey + r * 0.09),
                    pos2(ex + r * 0.15, ey - r * 0.03),
                ];
                p.add(egui::Shape::line(
                    pts.to_vec(),
                    Stroke::new(1.5_f32, face_ink),
                ));
            }
            p.circle_filled(c + vec2(-r * 0.46, r * 0.14), r * 0.15, blush);
            p.circle_filled(c + vec2(r * 0.46, r * 0.14), r * 0.15, blush);
            // Fluffy little cloud pillow/blanket below
            let cloud = if t.dark {
                Color32::from_rgb(228, 232, 244)
            } else {
                Color32::from_rgb(252, 250, 246)
            };
            p.circle_filled(c + vec2(-r * 0.45, r * 0.78), r * 0.38, cloud);
            p.circle_filled(c + vec2(0.0, r * 0.68), r * 0.46, cloud);
            p.circle_filled(c + vec2(r * 0.48, r * 0.80), r * 0.36, cloud);
            draw_sparkle(p, c + vec2(r * 1.05, -r * 0.75), 3.8, t.today);
            p.text(
                c + vec2(r * 0.85, -r * 0.18),
                Align2::LEFT_CENTER,
                "z",
                FontId::new(10.0, egui::FontFamily::Name("bold".into())),
                moon_fill,
            );
        }
    }
}

fn draw_sparkle(p: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    p.line_segment(
        [c + vec2(-r, 0.0), c + vec2(r, 0.0)],
        Stroke::new(1.3_f32, color),
    );
    p.line_segment(
        [c + vec2(0.0, -r), c + vec2(0.0, r)],
        Stroke::new(1.3_f32, color),
    );
}

/// Playful celestial sleep & bedtime wind-down card for the Settings dialog.
pub(super) fn cute_sleep_rhythm_card(
    ui: &mut Ui,
    t: Theme,
    reduced: bool,
    target_sleep_minutes: &mut i64,
    prep_minutes: &mut i64,
) {
    let mins = (*target_sleep_minutes).clamp(240, 720);
    let (mood, mood_note) = sleep_mood(mins);
    let rest_accent = t.cats[2];

    // Top row: Cute Moon Mascot + Mood label on left, Big tabular duration + (-/+) steppers on right
    let avail = ui.available_width().max(240.0);
    let (head, _) = ui.allocate_exact_size(vec2(avail, 48.0), Sense::hover());
    let p = ui.painter();
    let mascot_center = pos2(head.left() + 24.0, head.center().y);
    draw_cute_moon_mascot(p, mascot_center, 15.0, mood, t);
    p.text(
        pos2(head.left() + 54.0, head.center().y - 9.0),
        Align2::LEFT_CENTER,
        "每日目标睡眠",
        FontId::new(14.0, egui::FontFamily::Name("bold".into())),
        t.ink,
    );
    p.text(
        pos2(head.left() + 54.0, head.center().y + 10.0),
        Align2::LEFT_CENTER,
        mood_note,
        FontId::proportional(12.0),
        t.muted,
    );

    // Stepper controls on the right side of header
    let plus_r =
        Rect::from_center_size(pos2(head.right() - 14.0, head.center().y), vec2(26.0, 26.0));
    let val_r =
        Rect::from_center_size(pos2(head.right() - 72.0, head.center().y), vec2(80.0, 28.0));
    let minus_r = Rect::from_center_size(
        pos2(head.right() - 130.0, head.center().y),
        vec2(26.0, 26.0),
    );
    for (btn_r, sym, delta) in [(minus_r, "−", -15i64), (plus_r, "+", 15i64)] {
        let can = (delta < 0 && *target_sleep_minutes > 240)
            || (delta > 0 && *target_sleep_minutes < 720);
        let resp = ui
            .interact(btn_r, ui.id().with(("sleep-step", delta)), Sense::click())
            .on_hover_cursor(if can {
                CursorIcon::PointingHand
            } else {
                CursorIcon::Default
            });
        if can && resp.clicked() {
            *target_sleep_minutes = (*target_sleep_minutes + delta).clamp(240, 720);
        }
        let draw = if can && resp.is_pointer_button_down_on() {
            btn_r.shrink(0.8)
        } else {
            btn_r
        };
        p.circle_filled(
            draw.center(),
            draw.height() * 0.5,
            if can && resp.hovered() {
                pill_active_bg(t)
            } else {
                well_bg(t)
            },
        );
        p.circle_stroke(
            draw.center(),
            draw.height() * 0.5 - 0.5,
            Stroke::new(1.0_f32, soft_border(t)),
        );
        p.text(
            draw.center(),
            Align2::CENTER_CENTER,
            sym,
            FontId::new(14.0, egui::FontFamily::Name("bold".into())),
            if can {
                t.ink
            } else {
                t.muted.gamma_multiply(0.45)
            },
        );
    }
    let hrs = *target_sleep_minutes / 60;
    let rem = *target_sleep_minutes % 60;
    p.text(
        val_r.center(),
        Align2::CENTER_CENTER,
        format!("{hrs}h {rem:02}m"),
        FontId::new(16.0, egui::FontFamily::Name("bold".into())),
        t.ink,
    );

    // Interactive pillow slider track (4h..12h, 15m snap)
    ui.add_space(6.0);
    let (track_box, _) = ui.allocate_exact_size(vec2(avail, 40.0), Sense::hover());
    let track = Rect::from_min_size(
        pos2(track_box.left() + 6.0, track_box.top() + 4.0),
        vec2(avail - 12.0, 20.0),
    );
    let drag_resp = ui
        .interact(
            track.expand(6.0),
            ui.id().with("sleep-slider"),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(CursorIcon::Grab);
    if (drag_resp.clicked() || drag_resp.dragged())
        && let Some(pos) = drag_resp.interact_pointer_pos()
    {
        let frac = ((pos.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0);
        let raw = 240.0 + frac * (720.0 - 240.0);
        *target_sleep_minutes = ((raw / 15.0).round() as i64 * 15).clamp(240, 720);
    }
    let frac = ((*target_sleep_minutes - 240) as f32 / (720.0 - 240.0)).clamp(0.0, 1.0);
    let p = ui.painter();
    p.rect_filled(track, 10.0, well_bg(t));
    p.rect_stroke(
        track,
        10.0,
        Stroke::new(1.0_f32, soft_border(t)),
        StrokeKind::Inside,
    );

    // Subtle recommended sweet-spot highlight (7h..9h)
    let sweet_l = track.left() + ((420.0 - 240.0) / 480.0) * track.width();
    let sweet_r = track.left() + ((540.0 - 240.0) / 480.0) * track.width();
    p.rect_filled(
        Rect::from_min_max(
            pos2(sweet_l, track.top() + 3.0),
            pos2(sweet_r, track.bottom() - 3.0),
        ),
        7.0,
        rest_accent.gamma_multiply(if t.dark { 0.14 } else { 0.12 }),
    );

    // Filled dream ribbon + signature Super Timeline polka-dot texture
    let fill_x = track.left() + frac * track.width();
    let filled = Rect::from_min_max(
        track.min,
        pos2(fill_x.max(track.left() + 20.0), track.bottom()),
    );
    let bar_color = match mood {
        SleepMood::Short => style::rgb(if t.dark { 0x6f8eb0 } else { 0x5d7c9e }),
        SleepMood::Tight => style::rgb(if t.dark { 0xdba94b } else { 0xc9922c }),
        SleepMood::Cozy => rest_accent,
        SleepMood::Deep => style::rgb(if t.dark { 0x9b89e6 } else { 0x7662c2 }),
    };
    p.rect_filled(
        filled,
        10.0,
        bar_color.gamma_multiply(if t.dark { 0.42 } else { 0.34 }),
    );
    let dot_clip = p.with_clip_rect(filled.shrink(2.0));
    let mut dx = track.left() + 8.0;
    let mut col_i = 0usize;
    while dx < filled.right() - 10.0 {
        let dy_off = if col_i.is_multiple_of(2) { -3.5 } else { 3.5 };
        dot_clip.circle_filled(
            pos2(dx, track.center().y + dy_off),
            1.55,
            bar_color.gamma_multiply(if t.dark { 0.85 } else { 0.72 }),
        );
        dx += 9.0;
        col_i += 1;
    }

    // Glowing moon knob
    let knob_x = fill_x.clamp(track.left() + 10.0, track.right() - 10.0);
    let knob_c = pos2(knob_x, track.center().y);
    let knob_r = if drag_resp.dragged() { 11.5 } else { 10.0 };
    if !reduced && (drag_resp.hovered() || drag_resp.dragged()) {
        p.circle_filled(knob_c, knob_r + 4.5, bar_color.gamma_multiply(0.22));
    }
    p.circle_filled(
        knob_c,
        knob_r,
        if t.dark {
            style::rgb(0xfaf4e6)
        } else {
            Color32::WHITE
        },
    );
    p.circle_stroke(knob_c, knob_r, Stroke::new(2.0_f32, bar_color));
    // Tiny crescent accent inside knob
    p.circle_filled(knob_c, 3.6, bar_color);
    p.circle_filled(
        knob_c + vec2(1.8, -1.1),
        3.0,
        if t.dark {
            style::rgb(0xfaf4e6)
        } else {
            Color32::WHITE
        },
    );

    // Bottom hour scale ticks: 4h 6h 8h 10h 12h
    for h_mark in [4i64, 6, 8, 10, 12] {
        let f = (h_mark * 60 - 240) as f32 / 480.0;
        let x = track.left() + f * track.width();
        let active_mark = (*target_sleep_minutes - h_mark * 60).abs() <= 15;
        p.text(
            pos2(x, track_box.bottom() - 5.0),
            Align2::CENTER_CENTER,
            format!("{h_mark}h"),
            FontId::proportional(11.0),
            if active_mark {
                t.ink
            } else {
                t.muted.gamma_multiply(0.8)
            },
        );
    }

    card_divider(ui, t);

    // Bedtime wind-down nightlight cards (15 / 30 / 45 / 60m)
    ui.horizontal(|ui| {
        ui.label(RichText::new("默认睡前准备").size(13.0).color(t.ink));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new("调暗灯光 · 提前收尾缓冲")
                    .size(12.0)
                    .color(t.muted),
            );
        });
    });
    ui.add_space(6.0);
    let gap = 7.0_f32;
    let cw = ((avail - gap * 3.0) / 4.0).floor();
    let ch = 56.0_f32;
    let (prep_row, _) = ui.allocate_exact_size(vec2(avail, ch), Sense::hover());
    let p = ui.painter();
    let presets = [
        (15i64, "15 分钟", "轻速关灯", 1usize),
        (30, "30 分钟", "温柔缓冲", 2),
        (45, "45 分钟", "阅读放松", 3),
        (60, "60 分钟", "深度放空", 4),
    ];
    for (idx, (m, label, hint, stars)) in presets.into_iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(prep_row.left() + idx as f32 * (cw + gap), prep_row.top()),
            vec2(cw, ch),
        );
        let active = *prep_minutes == m;
        let resp = ui
            .interact(cell, ui.id().with(("prep-card", m)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            *prep_minutes = m;
        }
        let draw = if resp.is_pointer_button_down_on() {
            cell.shrink(0.7)
        } else {
            cell
        };
        let bg = if active {
            t.today.gamma_multiply(if t.dark { 0.16 } else { 0.20 })
        } else if resp.hovered() {
            well_bg(t).lerp_to_gamma(t.ink, 0.06)
        } else {
            well_bg(t)
        };
        let stroke = if active {
            Stroke::new(1.4_f32, t.today.gamma_multiply(0.85))
        } else {
            Stroke::new(1.0_f32, soft_border(t))
        };
        p.rect_filled(draw, CornerRadius::same(8), bg);
        p.rect_stroke(draw, CornerRadius::same(8), stroke, StrokeKind::Inside);

        // Mini nightlight glow dots showing wind-down length
        let lamp_y = draw.top() + 13.0;
        let dot_color = if active {
            t.today
        } else {
            t.muted.gamma_multiply(0.55)
        };
        let start_x = draw.center().x - (stars as f32 - 1.0) * 4.5;
        for s in 0..stars {
            let cx = start_x + s as f32 * 9.0;
            let rad = if s == stars - 1 { 2.7 } else { 2.0 };
            if active && s == stars - 1 {
                p.circle_filled(pos2(cx, lamp_y), 5.0, t.today.gamma_multiply(0.24));
            }
            p.circle_filled(pos2(cx, lamp_y), rad, dot_color);
        }
        p.text(
            pos2(draw.center().x, draw.top() + 28.0),
            Align2::CENTER_CENTER,
            label,
            if active {
                FontId::new(13.0, egui::FontFamily::Name("bold".into()))
            } else {
                FontId::proportional(13.0)
            },
            if active { t.ink } else { t.muted },
        );
        p.text(
            pos2(draw.center().x, draw.bottom() - 11.0),
            Align2::CENTER_CENTER,
            hint,
            FontId::proportional(11.0),
            t.muted.gamma_multiply(0.85),
        );
    }
}

/// Cute celestial icon for a time-of-day slot or live minute of day.
fn draw_sky_badge_icon(p: &egui::Painter, c: Pos2, kind: u8, active: bool, t: Theme) {
    let warm = style::rgb(if t.dark { 0xf5b942 } else { 0xd98a1c });
    let dawn = style::rgb(if t.dark { 0xf5926b } else { 0xde6c3f });
    let moon = style::rgb(if t.dark { 0x7cb9f2 } else { 0x3b7ab8 });
    let muted = t.muted.gamma_multiply(0.8);
    match kind {
        0 => {
            // Clock (exact time)
            let col = if active { t.ink } else { muted };
            p.circle_stroke(c, 5.8, Stroke::new(1.3_f32, col));
            p.line_segment([c, c + vec2(0.0, -3.2)], Stroke::new(1.3_f32, col));
            p.line_segment([c, c + vec2(2.6, 1.2)], Stroke::new(1.3_f32, col));
        }
        1 => {
            // Morning sunrise peeking above horizon
            let col = if active {
                dawn
            } else {
                dawn.gamma_multiply(0.75)
            };
            p.line_segment(
                [c + vec2(-6.5, 3.0), c + vec2(6.5, 3.0)],
                Stroke::new(1.2_f32, col),
            );
            p.circle_filled(c + vec2(0.0, 1.8), 3.6, col);
            for a in [-2.4_f32, -1.57, -0.74] {
                let d = Vec2::angled(a);
                p.line_segment(
                    [c + vec2(0.0, 1.8) + d * 5.0, c + vec2(0.0, 1.8) + d * 6.8],
                    Stroke::new(1.1_f32, col),
                );
            }
        }
        2 => {
            // Noon bright sun
            let col = if active {
                warm
            } else {
                warm.gamma_multiply(0.75)
            };
            p.circle_filled(c, 3.6, col);
            for i in 0..8 {
                let d = Vec2::angled(i as f32 * PI / 4.0);
                p.line_segment([c + d * 5.0, c + d * 6.6], Stroke::new(1.1_f32, col));
            }
        }
        3 => {
            // Afternoon warm sun + cute cloud
            let col = if active {
                warm
            } else {
                warm.gamma_multiply(0.72)
            };
            p.circle_filled(c + vec2(-2.2, -2.0), 3.4, col);
            let cloud = if active {
                if t.dark {
                    Color32::from_rgb(232, 238, 248)
                } else {
                    Color32::WHITE
                }
            } else {
                t.muted.gamma_multiply(0.65)
            };
            p.circle_filled(c + vec2(1.2, 2.2), 3.0, cloud);
            p.circle_filled(c + vec2(4.2, 2.8), 2.3, cloud);
            p.circle_filled(c + vec2(-1.6, 2.8), 2.2, cloud);
        }
        _ => {
            // Evening crescent moon + tiny star
            let col = if active {
                moon
            } else {
                moon.gamma_multiply(0.75)
            };
            p.circle_filled(c + vec2(-1.2, 0.5), 4.8, col);
            let cut = if active {
                card_bg(t).lerp_to_gamma(moon, if t.dark { 0.16 } else { 0.12 })
            } else {
                well_bg(t)
            };
            p.circle_filled(c + vec2(1.2, -1.1), 4.1, cut);
            p.circle_filled(c + vec2(5.2, -3.5), 1.3, if active { t.today } else { col });
        }
    }
}

/// Cute celestial fuzzy-slot picker (精确 / 上午 / 中午 / 下午 / 晚上).
pub(super) fn cute_fuzzy_slot_cards(
    ui: &mut Ui,
    t: Theme,
    selected_slot: &mut Option<String>,
    accent: Color32,
) -> Option<Option<&'static str>> {
    let options: [(Option<&'static str>, &str, u8); 5] = [
        (None, "具体几点", 0),
        (Some("上午"), "上午", 1),
        (Some("中午"), "中午", 2),
        (Some("下午"), "下午", 3),
        (Some("晚上"), "晚上", 4),
    ];
    let avail = ui.available_width().max(220.0);
    let gap = 6.0_f32;
    let cw = ((avail - gap * 4.0) / 5.0).floor();
    let ch = 44.0_f32;
    let (row, _) = ui.allocate_exact_size(vec2(avail, ch), Sense::hover());
    let p = ui.painter();
    let mut picked = None;
    for (idx, (slot_opt, label, kind)) in options.into_iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(row.left() + idx as f32 * (cw + gap), row.top()),
            vec2(cw, ch),
        );
        let active = selected_slot.as_deref() == slot_opt;
        let resp = ui
            .interact(cell, ui.id().with(("fuzzy-sky", idx)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            picked = Some(slot_opt);
        }
        let draw = if resp.is_pointer_button_down_on() {
            cell.shrink(0.7)
        } else {
            cell
        };
        let tint = match kind {
            1 => style::rgb(0xde6c3f),
            2 | 3 => style::rgb(0xd99b26),
            4 => style::rgb(0x5598db),
            _ => accent,
        };
        let fill = if active {
            tint.gamma_multiply(if t.dark { 0.22 } else { 0.16 })
        } else if resp.hovered() {
            well_bg(t).lerp_to_gamma(t.ink, 0.06)
        } else {
            well_bg(t)
        };
        let stroke = if active {
            Stroke::new(1.4_f32, tint.gamma_multiply(0.85))
        } else {
            Stroke::new(1.0_f32, soft_border(t))
        };
        p.rect_filled(draw, CornerRadius::same(8), fill);
        p.rect_stroke(draw, CornerRadius::same(8), stroke, StrokeKind::Inside);
        draw_sky_badge_icon(p, pos2(draw.center().x, draw.top() + 14.5), kind, active, t);
        p.text(
            pos2(draw.center().x, draw.bottom() - 10.5),
            Align2::CENTER_CENTER,
            label,
            if active {
                FontId::new(12.0, egui::FontFamily::Name("bold".into()))
            } else {
                FontId::proportional(12.0)
            },
            if active || resp.hovered() {
                t.ink
            } else {
                t.muted
            },
        );
    }
    picked
}

/// Cute tomato-pie focus duration pills (15 / 30 / 45 / 60m).
pub(super) fn cute_pomodoro_pills(
    ui: &mut Ui,
    t: Theme,
    selected_mins: Option<u32>,
    accent: Color32,
) -> Option<u32> {
    let presets = [15u32, 30, 45, 60];
    let avail = ui.available_width().max(220.0);
    let gap = 6.0_f32;
    let cw = ((avail - gap * 3.0) / 4.0).floor();
    let ch = 32.0_f32;
    let (row, _) = ui.allocate_exact_size(vec2(avail, ch), Sense::hover());
    let p = ui.painter();
    let tomato = style::rgb(if t.dark { 0xf27d63 } else { 0xd9563c });
    let leaf = style::rgb(if t.dark { 0x86c96c } else { 0x4b943a });
    let mut picked = None;
    for (idx, mins) in presets.into_iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(row.left() + idx as f32 * (cw + gap), row.top()),
            vec2(cw, ch),
        );
        let active = selected_mins == Some(mins);
        let resp = ui
            .interact(cell, ui.id().with(("pomo-pie", mins)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            picked = Some(mins);
        }
        let draw = if resp.is_pointer_button_down_on() {
            cell.shrink(0.7)
        } else {
            cell
        };
        let fill = if active {
            tomato.gamma_multiply(if t.dark { 0.22 } else { 0.14 })
        } else if resp.hovered() {
            well_bg(t).lerp_to_gamma(t.ink, 0.06)
        } else {
            well_bg(t)
        };
        let border = if active {
            Stroke::new(1.3_f32, tomato.gamma_multiply(0.8))
        } else {
            Stroke::new(1.0_f32, soft_border(t))
        };
        p.rect_filled(draw, CornerRadius::same(16), fill);
        p.rect_stroke(draw, CornerRadius::same(16), border, StrokeKind::Inside);

        // Mini tomato pie icon on left
        let pc = pos2(draw.left() + 16.0, draw.center().y + 1.0);
        let pr = 6.5_f32;
        p.circle_filled(pc, pr, tomato.gamma_multiply(0.18));
        let frac = mins as f32 / 60.0;
        let steps = ((frac * 20.0).ceil() as usize).max(4);
        let pie_col = if active {
            tomato
        } else {
            accent.gamma_multiply(0.75)
        };
        if mins >= 60 {
            p.circle_filled(pc, pr, pie_col);
        } else {
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(pc, pie_col);
            for s in 0..=steps {
                let a = -PI * 0.5 + TAU * frac * (s as f32 / steps as f32);
                mesh.colored_vertex(pc + Vec2::angled(a) * pr, pie_col);
                if s > 0 {
                    mesh.add_triangle(0, s as u32, s as u32 + 1);
                }
            }
            p.add(mesh);
        }
        // Tiny green leaf sprout on top of the tomato pie
        p.line_segment(
            [pc + vec2(-1.5, -pr - 0.5), pc + vec2(0.0, -pr + 1.2)],
            Stroke::new(1.3_f32, leaf),
        );
        p.line_segment(
            [pc + vec2(2.2, -pr - 0.8), pc + vec2(0.0, -pr + 1.2)],
            Stroke::new(1.3_f32, leaf),
        );

        p.text(
            pos2(pc.x + 12.0, draw.center().y),
            Align2::LEFT_CENTER,
            format!("{mins} 分钟"),
            if active {
                FontId::new(12.0, egui::FontFamily::Name("bold".into()))
            } else {
                FontId::proportional(12.0)
            },
            if active || resp.hovered() {
                t.ink
            } else {
                t.muted
            },
        );
    }
    picked
}

/// Draw a cute miniature sun or moon spirit with tiny dot eyes along the 24h sky track.
fn draw_mini_sky_spirit(p: &egui::Painter, c: Pos2, minute: i32, t: Theme) {
    let is_day = (360..1110).contains(&minute); // 06:00..18:30
    let is_dusk = (1020..1170).contains(&minute) || (300..420).contains(&minute);
    let face_ink = style::rgb(0x1b2638);
    if is_day {
        let sun_col = if is_dusk {
            style::rgb(if t.dark { 0xf79963 } else { 0xe07138 })
        } else {
            style::rgb(if t.dark { 0xf7cf4a } else { 0xe2a81e })
        };
        p.circle_filled(c, 10.5, sun_col.gamma_multiply(0.22));
        for i in 0..8 {
            let d = Vec2::angled(i as f32 * PI / 4.0);
            p.line_segment([c + d * 7.8, c + d * 9.5], Stroke::new(1.1_f32, sun_col));
        }
        p.circle_filled(c, 6.8, sun_col);
        // Cute dot eyes & tiny smile
        p.circle_filled(c + vec2(-2.1, -0.6), 0.95, face_ink);
        p.circle_filled(c + vec2(2.1, -0.6), 0.95, face_ink);
        p.line_segment(
            [c + vec2(-1.4, 1.8), c + vec2(1.4, 1.8)],
            Stroke::new(1.1_f32, face_ink),
        );
    } else {
        let moon_col = style::rgb(if t.dark { 0x9acaff } else { 0x4b87c9 });
        p.circle_filled(c, 10.2, moon_col.gamma_multiply(0.20));
        p.circle_filled(c, 6.8, moon_col);
        // Sleepy happy eyes
        p.line_segment(
            [c + vec2(-2.9, -0.3), c + vec2(-1.0, -0.3)],
            Stroke::new(1.2_f32, face_ink),
        );
        p.line_segment(
            [c + vec2(1.0, -0.3), c + vec2(2.9, -0.3)],
            Stroke::new(1.2_f32, face_ink),
        );
        p.circle_filled(c + vec2(5.6, -5.0), 1.4, t.today);
    }
}

/// A ruler of days in the manner of the time bar below it: press or drag to pick one.
/// For a month, the band under the days picks a whole week instead; for a year the ruler
/// has its months. `picked` and the result are first and last day.
pub(super) fn date_ruler(
    ui: &mut Ui,
    t: Theme,
    page: Page,
    (from, to): (NaiveDate, NaiveDate),
    picked: Option<(NaiveDate, NaiveDate)>,
    today: NaiveDate,
    accent: Color32,
) -> Option<(NaiveDate, NaiveDate)> {
    const NAMES: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];
    let name = |d: NaiveDate| NAMES[d.weekday().num_days_from_monday() as usize];
    let (weeks, months) = (page == Page::Month, page == Page::Year);
    let index = |d: NaiveDate| {
        if months {
            i64::from((d.year() - from.year()) * 12 + d.month() as i32 - from.month() as i32)
        } else {
            (d - from).num_days()
        }
    };
    let first = |i: i64| {
        if months {
            from + chrono::Months::new(i as u32)
        } else {
            from + Duration::days(i)
        }
    };
    let whole = |d: NaiveDate| (d, if months { model::month_end(d) } else { d });
    let avail = ui.available_width().max(220.);
    let (area, _) =
        ui.allocate_exact_size(vec2(avail, if weeks { 90. } else { 66. }), Sense::hover());
    let track = Rect::from_min_size(area.min + vec2(8., 26.), vec2(avail - 16., 20.));
    let n = index(to);
    let cell = track.width() / n as f32;
    let x = |d: NaiveDate| track.left() + index(d).clamp(0, n) as f32 * cell;
    let day_at = |px: f32| first((((px - track.left()) / cell).floor() as i64).clamp(0, n - 1));
    let week_at = |px: f32| {
        let monday = planner::start_of_week(day_at(px));
        (monday, monday + Duration::days(6))
    };
    let mut out = None;

    let id = ui.id().with("date-ruler");
    let days = Rect::from_min_max(
        track.min - vec2(6., 6.),
        pos2(track.right() + 6., track.bottom() + 18.),
    );
    let resp = ui
        .interact(days, id, Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::Grab);
    if (resp.is_pointer_button_down_on() || resp.clicked())
        && let Some(p) = resp.interact_pointer_pos()
    {
        out = Some(whole(day_at(p.x)));
        resp.request_focus();
    }
    if resp.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            );
        });
        let step = ui.input(|i| {
            i64::from(i.key_pressed(egui::Key::ArrowRight))
                - i64::from(i.key_pressed(egui::Key::ArrowLeft))
        });
        if step != 0 {
            let at = picked.map_or(index(today), |(a, _)| index(a) + step);
            out = Some(whole(first(at.clamp(0, n - 1))));
        }
    }
    let band = Rect::from_min_max(
        pos2(track.left(), track.bottom() + 22.),
        pos2(track.right(), area.bottom()),
    );
    let week_resp = weeks.then(|| {
        ui.interact(band, id.with("weeks"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::PointingHand)
    });
    if let Some(r) = &week_resp
        && (r.is_pointer_button_down_on() || r.clicked())
        && let Some(p) = r.interact_pointer_pos()
    {
        out = Some(week_at(p.x));
    }
    let picked = out.or(picked);

    let hover = resp.hover_pos().map(|p| day_at(p.x));

    // The track, weekends a shade deeper, a tick between days and a longer one on Mondays.
    let p = ui.painter();
    p.rect_filled(track, 10., well_bg(t));
    let inside = p.with_clip_rect(track.shrink(1.));
    for d in (0..n).map(first) {
        let monday = if months {
            d.month0() % 3 == 0
        } else {
            d.weekday().num_days_from_monday() == 0
        };
        if !months && d.weekday().num_days_from_monday() > 4 {
            inside.rect_filled(
                Rect::from_x_y_ranges(egui::Rangef::new(x(d), x(d) + cell), track.y_range()),
                0,
                t.ink.gamma_multiply(if t.dark { 0.09 } else { 0.06 }),
            );
        }
        if hover == Some(d) {
            inside.rect_filled(
                Rect::from_x_y_ranges(egui::Rangef::new(x(d), x(d) + cell), track.y_range()),
                0,
                accent.gamma_multiply(0.25),
            );
        }
        if d > from {
            let long = if monday { 12. } else { 5. };
            inside.vline(
                x(d),
                egui::Rangef::new(track.bottom() - long, track.bottom()),
                Stroke::new(
                    1_f32,
                    t.muted.gamma_multiply(if monday { 0.7 } else { 0.4 }),
                ),
            );
        }
    }
    let edge = if resp.has_focus() {
        accent
    } else {
        soft_border(t)
    };
    p.rect_stroke(track, 10., Stroke::new(1_f32, edge), StrokeKind::Inside);

    if let Some((a, b)) = picked {
        let span = Rect::from_min_max(
            pos2(x(a) + 1., track.top() + 2.),
            pos2(x(b + Duration::days(1)) - 1., track.bottom() - 2.),
        );
        p.rect_filled(
            span,
            7.,
            accent.gamma_multiply(if t.dark { 0.62 } else { 0.48 }),
        );
        p.rect_stroke(span, 7., Stroke::new(1.2_f32, accent), StrokeKind::Inside);
        let one = (a, b) == whole(a);
        if one {
            let knob = if t.dark {
                style::rgb(0xfaf4e6)
            } else {
                Color32::WHITE
            };
            p.circle_filled(span.center(), 6.2, knob);
            p.circle_stroke(span.center(), 6.2, Stroke::new(1.8_f32, accent));
        }
        // What is picked, riding above it.
        let label = if months {
            format!("{}年{}月", a.year(), a.month())
        } else if one {
            format!("{}月{}日 周{}", a.month(), a.day(), name(a))
        } else {
            format!(
                "{} 周 · {}–{}",
                a.iso_week().week(),
                a.format("%m.%d"),
                b.format("%m.%d")
            )
        };
        let galley = p.layout_no_wrap(label, week::bold(13.0), t.ink);
        let half = galley.size().x / 2.;
        let cx = span
            .center()
            .x
            .clamp(area.left() + half, area.right() - half);
        p.galley(
            pos2(cx - half, area.top() + 11. - galley.size().y / 2.),
            galley,
            t.ink,
        );
    } else {
        p.text(
            pos2(area.center().x, area.top() + 11.),
            Align2::CENTER_CENTER,
            if months {
                "还没定，拖动或点一个月"
            } else {
                "还没定，拖动或点一天"
            },
            FontId::proportional(11.),
            t.muted,
        );
    }

    for d in (0..n).map(first) {
        let on = picked == Some(whole(d));
        let now = index(d) == index(today);
        let monday = d.weekday().num_days_from_monday() == 0;
        // Days too narrow for every number keep the Mondays, today and the one pointed at.
        if !months && cell < 24. {
            let near = |o: NaiveDate| o != d && ((o - d).num_days().abs() as f32) * cell < 20.;
            let shown = hover == Some(d)
                || (!hover.is_some_and(near) && (d == today || (monday && !near(today))));
            if !shown {
                continue;
            }
        }
        let label = if months {
            if cell > 30. {
                format!("{}月", d.month())
            } else {
                d.month().to_string()
            }
        } else if cell > 40. {
            format!("{} {}", name(d), d.day())
        } else {
            d.day().to_string()
        };
        let at = pos2(x(d) + cell / 2., track.bottom() + 11.);
        if now {
            p.rect_filled(
                Rect::from_center_size(at, vec2((cell - 1.).clamp(15., 36.), 15.)),
                4,
                t.today,
            );
        }
        let color = match (now, on, d < today) {
            (true, ..) => Color32::from_rgb(21, 41, 74),
            (_, true, _) => t.ink,
            _ if hover == Some(d) => t.ink,
            (.., true) => t.muted.gamma_multiply(0.7),
            _ => t.muted,
        };
        let font = if on {
            week::bold(11.0)
        } else {
            FontId::proportional(11.0)
        };
        p.text(at, Align2::CENTER_CENTER, label, font, color);
    }

    if let Some(r) = week_resp {
        let hover = r.hover_pos().map(|p| week_at(p.x));
        let (mut monday, _) = week_at(track.left());
        while monday < to {
            let last = monday + Duration::days(6);
            let seg = Rect::from_x_y_ranges(
                egui::Rangef::new(x(monday) + 1., x(last + Duration::days(1)) - 1.),
                band.y_range(),
            );
            let on = picked == Some((monday, last));
            let fill = if on {
                accent.gamma_multiply(if t.dark { 0.5 } else { 0.3 })
            } else if hover == Some((monday, last)) {
                t.hair
            } else {
                well_bg(t)
            };
            p.rect_filled(seg, 6., fill);
            if on {
                p.rect_stroke(seg, 6., Stroke::new(1.2_f32, accent), StrokeKind::Inside);
            }
            let week = monday.iso_week().week();
            let label = match seg.width() {
                w if w >= 34. => format!("{week} 周"),
                w if w >= 15. => week.to_string(),
                _ => String::new(),
            };
            p.text(
                seg.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(11.),
                if on { t.ink } else { t.muted },
            );
            monday += Duration::days(7);
        }
    }
    out
}

/// Interactive 24-hour celestial mini time range bar: drag left/right handles or pan whole block.
/// Returns `Some((new_start_min, new_end_min))` whenever modified (15-min snap, supports overnight).
pub(super) fn cute_day_sky_bar(
    ui: &mut Ui,
    t: Theme,
    start_min: i32,
    end_min: i32,
    overnight: bool,
    accent: Color32,
    id_salt: impl std::hash::Hash,
) -> Option<(i32, i32)> {
    let avail = ui.available_width().max(220.0);
    let (box_rect, _) = ui.allocate_exact_size(vec2(avail, 66.0), Sense::hover());
    let track = Rect::from_min_size(
        pos2(box_rect.left() + 8.0, box_rect.top() + 26.0),
        vec2(avail - 16.0, 20.0),
    );
    let p = ui.painter();

    // Subtle 24h sky bands inside track (night -> dawn -> day -> dusk -> night)
    p.rect_filled(track, 10.0, well_bg(t));
    let bands: [(f32, f32, Color32); 5] = [
        (0.0, 0.23, style::rgb(0x283e66)),  // late night
        (0.23, 0.34, style::rgb(0xe89668)), // sunrise
        (0.34, 0.72, style::rgb(0x7ab4df)), // day
        (0.72, 0.82, style::rgb(0xe38a5e)), // sunset
        (0.82, 1.0, style::rgb(0x283e66)),  // night
    ];
    let band_clip = p.with_clip_rect(track.shrink(1.0));
    let band_alpha = if t.dark { 0.24 } else { 0.16 };
    for (a, b, col) in bands {
        band_clip.rect_filled(
            Rect::from_min_max(
                pos2(track.left() + a * track.width(), track.top()),
                pos2(track.left() + b * track.width(), track.bottom()),
            ),
            0.0,
            col.gamma_multiply(band_alpha),
        );
    }
    p.rect_stroke(
        track,
        10.0,
        Stroke::new(1.0_f32, soft_border(t)),
        StrokeKind::Inside,
    );

    let s_norm = (start_min.clamp(0, 1439) as f32) / 1440.0;
    let e_norm = (end_min.clamp(0, 1440) as f32) / 1440.0;
    let sx = track.left() + s_norm * track.width();
    let ex = track.left() + e_norm * track.width();

    let bar_fill = accent.gamma_multiply(if t.dark { 0.62 } else { 0.48 });
    if overnight || end_min <= start_min {
        let r1 = Rect::from_min_max(
            pos2(sx, track.top() + 2.0),
            pos2(track.right() - 1.0, track.bottom() - 2.0),
        );
        let r2 = Rect::from_min_max(
            pos2(track.left() + 1.0, track.top() + 2.0),
            pos2(ex.max(track.left() + 6.0), track.bottom() - 2.0),
        );
        p.rect_filled(r1, 8.0, bar_fill);
        p.rect_filled(r2, 8.0, bar_fill);
    } else {
        let seg = Rect::from_min_max(
            pos2(sx, track.top() + 2.0),
            pos2(ex.max(sx + 10.0), track.bottom() - 2.0),
        );
        p.rect_filled(seg, 8.0, bar_fill);
        p.rect_stroke(seg, 8.0, Stroke::new(1.2_f32, accent), StrokeKind::Inside);
    }

    // Draggable handles: left (start), right (end), middle (shift)
    let id = ui.id().with(("sky-bar", id_salt));
    let drag_mode_id = id.with("mode");
    // mode: 0 = none, 1 = start, 2 = end, 3 = move
    let resp = ui
        .interact(track.expand2(vec2(6.0, 6.0)), id, Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::Grab);

    let mut updated = None;
    let snap15 = |px: f32| -> i32 {
        let f = ((px - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0);
        ((f * 1440.0 / 15.0).round() as i32 * 15).clamp(0, 1425)
    };
    if resp.drag_started()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let ds = (pos.x - sx).abs();
        let de = (pos.x - ex).abs();
        let mode: u8 = if ds <= 14.0 && ds <= de {
            1
        } else if de <= 14.0 {
            2
        } else if !overnight && pos.x > sx + 8.0 && pos.x < ex - 8.0 {
            3
        } else if ds < de {
            1
        } else {
            2
        };
        ui.ctx().data_mut(|d| {
            d.insert_temp(drag_mode_id, (mode, snap15(pos.x), start_min, end_min));
        });
    }
    if resp.dragged()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let (mode, anchor, orig_s, orig_e) = ui
            .ctx()
            .data(|d| d.get_temp::<(u8, i32, i32, i32)>(drag_mode_id))
            .unwrap_or((1, start_min, start_min, end_min));
        let cur = snap15(pos.x);
        let (ns, ne) = match mode {
            1 => {
                if !overnight && cur >= end_min - 15 {
                    (cur, (cur + 15).min(1439))
                } else {
                    (cur, end_min)
                }
            }
            2 => {
                let target_e = ((((pos.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0)
                    * 1440.0
                    / 15.0)
                    .round() as i32
                    * 15)
                    .clamp(15, 1439);
                if !overnight && target_e <= start_min + 15 {
                    ((target_e - 15).max(0), target_e)
                } else {
                    (start_min, target_e)
                }
            }
            _ => {
                let delta = cur - anchor;
                let dur = (orig_e - orig_s).max(15);
                let ns = (orig_s + delta).clamp(0, 1439 - dur);
                (ns, (ns + dur).min(1439))
            }
        };
        if ns != start_min || ne != end_min {
            updated = Some((ns, ne));
        }
    }

    // Draw crisp tactile knobs at start and end
    let knob_bg = if t.dark {
        style::rgb(0xfaf4e6)
    } else {
        Color32::WHITE
    };
    for kx in [sx, ex] {
        let kc = pos2(
            kx.clamp(track.left() + 6.0, track.right() - 6.0),
            track.center().y,
        );
        p.circle_filled(kc, 6.2, knob_bg);
        p.circle_stroke(kc, 6.2, Stroke::new(1.8_f32, accent));
    }

    // Floating cute sky spirit above the start marker + duration badge
    let spirit_x = sx.clamp(track.left() + 14.0, track.right() - 14.0);
    draw_mini_sky_spirit(p, pos2(spirit_x, box_rect.top() + 11.0), start_min, t);

    let dur_mins = if overnight || end_min < start_min {
        (1440 - start_min + end_min).max(0)
    } else {
        (end_min - start_min).max(0)
    };
    let dur_label = if dur_mins >= 60 {
        let h = dur_mins / 60;
        let m = dur_mins % 60;
        if m == 0 {
            format!("{}{h}小时", if overnight { "跨夜 " } else { "" })
        } else {
            format!("{}{h}小时{m:02}分", if overnight { "跨夜 " } else { "" })
        }
    } else {
        format!("{dur_mins} 分钟")
    };
    let badge_x = if spirit_x > box_rect.center().x {
        box_rect.left() + 8.0
    } else {
        box_rect.right() - 8.0
    };
    let badge_align = if spirit_x > box_rect.center().x {
        Align2::LEFT_CENTER
    } else {
        Align2::RIGHT_CENTER
    };
    p.text(
        pos2(badge_x, box_rect.top() + 11.0),
        badge_align,
        format!("拖动时段 · {dur_label}"),
        FontId::proportional(11.0),
        t.muted,
    );

    // Bottom ticks: 00 06 12 18 24
    for (h, lbl) in [
        (0, "00:00"),
        (6, "06:00"),
        (12, "12:00"),
        (18, "18:00"),
        (24, "24:00"),
    ] {
        let x = track.left() + (h as f32 / 24.0) * track.width();
        let align = if h == 0 {
            Align2::LEFT_CENTER
        } else if h == 24 {
            Align2::RIGHT_CENTER
        } else {
            Align2::CENTER_CENTER
        };
        p.text(
            pos2(x, box_rect.bottom() - 6.0),
            align,
            lbl,
            FontId::proportional(11.0),
            t.muted.gamma_multiply(0.8),
        );
    }

    updated
}

/// Cute tear-off mini calendar page & reminder bell steppers for monthly FixedItem bills.
pub(super) fn cute_calendar_day_stepper(
    ui: &mut Ui,
    t: Theme,
    due_day: &mut u32,
    reminder_days: &mut u32,
) {
    let avail = ui.available_width().max(220.0);
    let gap = 10.0_f32;
    let cw = ((avail - gap) * 0.5).floor();
    let ch = 68.0_f32;
    let (row, _) = ui.allocate_exact_size(vec2(avail, ch), Sense::hover());
    let p = ui.painter();

    // Card 1: Mini tear-off calendar day
    let c1 = Rect::from_min_size(row.min, vec2(cw, ch));
    p.rect_filled(c1, CornerRadius::same(9), well_bg(t));
    p.rect_stroke(
        c1,
        CornerRadius::same(9),
        Stroke::new(1.0_f32, soft_border(t)),
        StrokeKind::Inside,
    );

    let page = Rect::from_min_size(c1.min + vec2(10.0, 12.0), vec2(38.0, 44.0));
    p.rect_filled(page, CornerRadius::same(6), card_bg(t));
    p.rect_filled(
        Rect::from_min_size(page.min, vec2(page.width(), 12.0)),
        CornerRadius {
            nw: 6,
            ne: 6,
            sw: 0,
            se: 0,
        },
        danger_color(t).gamma_multiply(0.85),
    );
    p.rect_stroke(
        page,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, soft_border(t)),
        StrokeKind::Inside,
    );
    p.text(
        pos2(page.center().x, page.top() + 28.0),
        Align2::CENTER_CENTER,
        format!("{:02}", *due_day),
        FontId::new(16.0, egui::FontFamily::Name("bold".into())),
        t.ink,
    );
    p.text(
        pos2(page.right() + 10.0, c1.top() + 19.0),
        Align2::LEFT_CENTER,
        "每月到期日",
        FontId::proportional(12.0),
        t.muted,
    );
    let d_minus = Rect::from_min_size(pos2(page.right() + 10.0, c1.top() + 33.0), vec2(26.0, 24.0));
    let d_plus = Rect::from_min_size(
        pos2(d_minus.right() + 8.0, c1.top() + 33.0),
        vec2(26.0, 24.0),
    );
    for (r, sym, delta) in [(d_minus, "−", -1i32), (d_plus, "+", 1i32)] {
        let resp = ui
            .interact(r, ui.id().with(("bill-day", delta)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            *due_day = (*due_day as i32 + delta).clamp(1, 31) as u32;
        }
        p.rect_filled(
            r,
            CornerRadius::same(6),
            if resp.hovered() {
                pill_active_bg(t)
            } else {
                card_bg(t)
            },
        );
        p.rect_stroke(
            r,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, soft_border(t)),
            StrokeKind::Inside,
        );
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            sym,
            FontId::new(14.0, egui::FontFamily::Name("bold".into())),
            t.ink,
        );
    }

    // Card 2: Mini reminder bell stepper
    let c2 = Rect::from_min_size(pos2(c1.right() + gap, row.top()), vec2(cw, ch));
    p.rect_filled(c2, CornerRadius::same(9), well_bg(t));
    p.rect_stroke(
        c2,
        CornerRadius::same(9),
        Stroke::new(1.0_f32, soft_border(t)),
        StrokeKind::Inside,
    );

    let bell_c = pos2(c2.left() + 27.0, c2.center().y);
    let bell_col = if *reminder_days > 0 { t.today } else { t.muted };
    p.circle_filled(bell_c, 15.0, bell_col.gamma_multiply(0.16));
    // Cute vector bell silhouette
    p.circle_filled(bell_c + vec2(0.0, -2.5), 5.5, bell_col);
    p.rect_filled(
        Rect::from_center_size(bell_c + vec2(0.0, 2.0), vec2(13.0, 5.5)),
        CornerRadius::same(2),
        bell_col,
    );
    p.circle_filled(bell_c + vec2(0.0, 6.2), 2.0, bell_col);

    p.text(
        pos2(c2.left() + 50.0, c2.top() + 19.0),
        Align2::LEFT_CENTER,
        if *reminder_days == 0 {
            "当天提醒".to_owned()
        } else {
            format!("提前 {} 天提醒", *reminder_days)
        },
        FontId::proportional(12.0),
        t.ink,
    );
    let r_minus = Rect::from_min_size(pos2(c2.left() + 50.0, c2.top() + 33.0), vec2(26.0, 24.0));
    let r_plus = Rect::from_min_size(
        pos2(r_minus.right() + 8.0, c2.top() + 33.0),
        vec2(26.0, 24.0),
    );
    for (r, sym, delta) in [(r_minus, "−", -1i32), (r_plus, "+", 1i32)] {
        let resp = ui
            .interact(r, ui.id().with(("bill-rem", delta)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            *reminder_days = (*reminder_days as i32 + delta).clamp(0, 30) as u32;
        }
        p.rect_filled(
            r,
            CornerRadius::same(6),
            if resp.hovered() {
                pill_active_bg(t)
            } else {
                card_bg(t)
            },
        );
        p.rect_stroke(
            r,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, soft_border(t)),
            StrokeKind::Inside,
        );
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            sym,
            FontId::new(14.0, egui::FontFamily::Name("bold".into())),
            t.ink,
        );
    }
}
