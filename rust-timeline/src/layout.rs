pub mod day_board;
pub mod week;

use crate::model::*;
use chrono::{Datelike, NaiveDateTime, Timelike};
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct View {
    pub focus: Option<usize>,
    pub path: Vec<String>,
    pub pan: f32,
    pub scroll: f32,
    pub drill_pan: f32,
    pub manage: bool,
}
#[derive(Clone, Debug)]
pub struct Item {
    pub key: String,
    pub id: String,
    pub plan: usize,
    pub parent: String,
    pub stream: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub level: usize,
    pub kind: i32,
    pub label: String,
    pub is_self: bool,
    pub dim: bool,
    pub can_add: bool,
    pub next: bool,
    pub order: usize,
}
pub struct Scene {
    pub items: Vec<Item>,
    pub camera: (f32, f32),
    pub pitch: f32,
    viewport: Viewport,
}

struct Viewport {
    base: (f32, f32),
    pan: (f32, f32),
    scroll_min: f32,
    drill_min: f32,
    axes: (bool, bool),
    drilled: bool,
}

impl Scene {
    pub fn refocus_overview(&mut self, view: &mut View, height: f32) {
        debug_assert!(view.path.is_empty());
        self.viewport.base.1 = if let Some(plan) = view.focus {
            80.0 + (height - 156.0) / 2.0 - plan as f32 * self.pitch
        } else {
            80.0 + self.pitch / 2.0
        };
        self.viewport.axes.1 = view.focus.is_none();
        for item in &mut self.items {
            item.dim = view.focus.is_some_and(|plan| plan != item.plan);
            item.can_add = item.kind == 0 && !item.dim && !view.manage;
        }
        self.reposition(view);
    }

    pub fn reposition(&mut self, view: &mut View) {
        let viewport = &self.viewport;
        view.pan = view.pan.clamp(viewport.pan.0, viewport.pan.1);
        view.scroll = view.scroll.clamp(viewport.scroll_min, 0.0);
        view.drill_pan = view.drill_pan.clamp(viewport.drill_min, 0.0);
        let (x, y) = if viewport.drilled {
            (view.drill_pan, view.drill_pan)
        } else {
            (view.pan, view.scroll)
        };
        self.camera = (
            viewport.base.0 + if viewport.axes.0 { x } else { 0.0 },
            viewport.base.1 + if viewport.axes.1 { y } else { 0.0 },
        );
    }
}

fn width(t: &Task, now: NaiveDateTime) -> f32 {
    let title = t
        .title
        .chars()
        .map(|c| if c.is_ascii() { 8.2 } else { 15.0 })
        .sum::<f32>()
        + 32.;
    let date = t
        .range
        .label()
        .chars()
        .map(|c| if c.is_ascii_digit() { 12.0 } else { 14.0 })
        .sum::<f32>()
        + 32.
        + if t.range.phase(now) == Phase::Past && !t.completed {
            70.
        } else {
            28.
        };
    [168., 200., 232., 264.]
        .into_iter()
        .find(|s| *s >= title.max(date))
        .unwrap_or(264.)
}
fn card(t: &Task, plan: usize, x: f32, y: f32, w: f32, stream: &str, level: usize) -> Item {
    Item {
        key: format!("n:{}", t.id),
        id: t.id.clone(),
        plan,
        parent: String::new(),
        stream: stream.into(),
        x,
        y,
        w,
        h: 88.,
        level,
        kind: 0,
        label: String::new(),
        is_self: false,
        dim: false,
        can_add: false,
        next: false,
        order: 0,
    }
}
fn marker(plan: usize, x: f32, y: f32, stream: &str, label: String) -> Item {
    Item {
        key: format!("m:{plan}:{x}"),
        id: String::new(),
        plan,
        parent: String::new(),
        stream: stream.into(),
        x,
        y,
        w: 34.,
        h: 88.,
        level: 1,
        kind: 1,
        label,
        is_self: false,
        dim: false,
        can_add: false,
        next: false,
        order: 0,
    }
}
fn add(plan: usize, parent: &str, x: f32, y: f32, vertical: bool, stream: &str) -> Item {
    Item {
        key: format!("a:{plan}:{parent}"),
        id: String::new(),
        plan,
        parent: parent.into(),
        stream: stream.into(),
        x,
        y,
        w: if vertical { 216. } else { 64. },
        h: if vertical { 56. } else { 88. },
        level: 1,
        kind: 2,
        label: if parent.is_empty() {
            "新增"
        } else {
            "新增子项"
        }
        .into(),
        is_self: false,
        dim: false,
        can_add: false,
        next: false,
        order: 0,
    }
}
pub fn compute(s: &Snapshot, view: &mut View, now: NaiveDateTime, w: f32, h: f32) -> Scene {
    let pitch = ((h - 156.) / 5.).clamp(128., 156.);
    let row_base = 80. + pitch / 2.;
    let center_y = 80. + (h - 156.) / 2.;
    let mut items = Vec::new();
    let mut slots = HashMap::new();
    let mut min_x = 0_f32;
    let mut max_x = 0_f32;
    for (pi, p) in s.timelines.iter().enumerate() {
        let stream = format!("row:{pi}");
        let y = pi as f32 * pitch - 44.;
        let tasks = sorted(&p.tasks);
        let mut past = Vec::new();
        let mut current = Vec::new();
        let mut future = Vec::new();
        let mut planned = Vec::new();
        for t in tasks {
            match t.range.phase(now) {
                Phase::Past => past.push(t),
                Phase::Now => current.push(t),
                Phase::Future => future.push(t),
                Phase::Plan => planned.push(t),
            }
        }
        if let Some(t) = current.first() {
            items.push(card(t, pi, -100., y, 200., &stream, 1));
        }
        future.splice(0..0, current.into_iter().skip(1));
        future.sort_by_cached_key(|task| task_sort_key(task));
        let mut right = -118.;
        let mut year = now.year();
        for t in past.into_iter().rev() {
            let ty = t.range.start.unwrap().year();
            if ty != year {
                items.push(marker(pi, right - 34., y, &stream, year.to_string()));
                right -= 44.;
                year = ty;
            }
            let cw = if view.path.first() == Some(&t.id) {
                width(t, now).max(216.)
            } else {
                width(t, now)
            };
            items.push(card(t, pi, right - cw, y, cw, &stream, 1));
            right -= cw + 10.;
        }
        min_x = min_x.min(right);
        let mut left = 118.;
        year = now.year();
        for t in future {
            let ty = t.range.start.unwrap().year();
            if ty != year {
                items.push(marker(pi, left, y, &stream, ty.to_string()));
                left += 44.;
                year = ty;
            }
            let cw = if view.path.first() == Some(&t.id) {
                width(t, now).max(216.)
            } else {
                width(t, now)
            };
            items.push(card(t, pi, left, y, cw, &stream, 1));
            left += cw + 10.;
        }
        if !planned.is_empty() {
            items.push(marker(pi, left, y, &stream, "未定".into()));
            left += 44.;
        }
        for t in planned {
            let cw = width(t, now);
            items.push(card(t, pi, left, y, cw, &stream, 1));
            left += cw + 10.;
        }
        if view.path.is_empty() {
            items.push(add(pi, "", left, y, false, &stream));
            left += 64.;
        }
        max_x = max_x.max(left);
    }
    for item in &items {
        if item.kind == 0 && view.path.first() == Some(&item.id) {
            slots.insert(item.id.clone(), item.clone());
        }
    }
    let mut active_self = None;
    let mut drill_length = 0_f32;
    for (depth, id) in view.path.iter().enumerate() {
        let Some(t) = s.task(id) else { break };
        let Some(base) = slots.get(id).cloned() else {
            break;
        };
        let vertical = depth % 2 == 0;
        let stream = format!("kids:{id}");
        let x = base.x + base.w / 2. - 108.;
        let y = base.y;
        let mut own = card(t, base.plan, x, y, 216., &stream, depth + 1);
        own.key = format!("self:{id}");
        own.is_self = true;
        items.push(own.clone());
        active_self = Some(own);
        let kids = sorted(&t.children);
        let all_today = kids
            .iter()
            .filter(|t| t.range.grain != Grain::None)
            .all(|t| t.range.grain == Grain::Time && t.range.start == Some(now.date()));
        let next = if all_today {
            kids.iter()
                .find(|t| {
                    t.range.grain == Grain::Time
                        && t.range.first_minute() >= now.hour() * 60 + now.minute()
                })
                .map(|t| t.id.as_str())
        } else {
            None
        };
        for (order, child) in kids.iter().enumerate() {
            let offset = 38.
                + if vertical { 88. } else { 216. }
                + order as f32 * if vertical { 98. } else { 226. };
            let mut item = card(
                child,
                base.plan,
                x + if vertical { 0. } else { offset },
                y + if vertical { offset } else { 0. },
                216.,
                &stream,
                depth + 2,
            );
            item.next = next == Some(child.id.as_str());
            if view.path.get(depth + 1) == Some(&child.id) {
                slots.insert(child.id.clone(), item.clone());
            }
            items.push(item);
        }
        if depth + 1 == view.path.len() {
            let offset = 38.
                + if vertical { 88. } else { 216. }
                + kids.len() as f32 * if vertical { 98. } else { 226. };
            items.push(add(
                base.plan,
                id,
                x + if vertical { 0. } else { offset },
                y + if vertical { offset } else { 0. },
                vertical,
                &stream,
            ));
            drill_length = offset + if vertical { 56. - 88. } else { 64. - 216. };
        }
    }
    let active_plan = view
        .path
        .first()
        .and_then(|id| s.plan_of(id))
        .or(view.focus);
    let active_streams = if let Some(last) = view.path.last() {
        vec![
            format!("kids:{last}"),
            if view.path.len() == 1 {
                format!("row:{}", active_plan.unwrap())
            } else {
                format!("kids:{}", view.path[view.path.len() - 2])
            },
        ]
    } else {
        vec![]
    };
    items.retain(|i| i.is_self || !view.path.contains(&i.id) || i.id.is_empty());
    let mut orders = HashMap::new();
    for item in &mut items {
        item.dim = if view.path.is_empty() {
            view.focus.is_some_and(|p| p != item.plan)
        } else {
            !active_streams.contains(&item.stream)
        };
        item.can_add = item.kind == 0
            && !item.dim
            && !view.manage
            && if view.path.is_empty() {
                true
            } else if item.is_self {
                view.path.last() == Some(&item.id)
            } else {
                item.stream == active_streams[0]
            };
        if let Some(order) = orders.get_mut(item.stream.as_str()) {
            item.order = *order;
            *order += usize::from(!item.is_self);
        } else {
            orders.insert(item.stream.clone(), usize::from(!item.is_self));
        }
    }
    let pan_limits = (
        (w / 2. - 168. - max_x).min(0.),
        (w / 2. - 324. - min_x).max(0.),
    );
    let scroll_min =
        -(row_base + (s.timelines.len().max(1) - 1) as f32 * pitch + pitch / 2. - (h - 76.) + 8.)
            .max(0.);
    let vertical = view.path.len() % 2 == 1;
    let drill_min = -(drill_length
        - if vertical {
            (h - 156.) * 0.45
        } else {
            w * 0.45
        })
    .max(0.);
    let (base, axes, drilled) = if let Some(own) = active_self {
        let tx = if vertical {
            w / 2.
        } else {
            (472_f32).max(w * 0.3)
        };
        let ty = if vertical {
            80. + ((h - 156.) * 0.2).min(150.) + 44.
        } else {
            center_y
        };
        (
            (tx - (own.x + 108.), ty - (own.y + 44.)),
            (!vertical, vertical),
            true,
        )
    } else {
        (
            (
                w / 2.,
                if let Some(p) = view.focus {
                    center_y - p as f32 * pitch
                } else {
                    row_base
                },
            ),
            (true, view.focus.is_none()),
            false,
        )
    };
    let mut scene = Scene {
        items,
        camera: base,
        pitch,
        viewport: Viewport {
            base,
            pan: pan_limits,
            scroll_min,
            drill_min,
            axes,
            drilled,
        },
    };
    scene.reposition(view);
    scene
}
