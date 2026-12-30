use crate::domain::planner::{LogicalDayWindow, TimeCategory};
use chrono::{Duration, NaiveDateTime, NaiveTime};
use std::cmp::Reverse;

pub struct DayInput<'a> {
    pub id: &'a str,
    pub source_id: &'a str,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub category: TimeCategory,
}

#[derive(Debug, PartialEq)]
pub struct DayPlacement {
    pub item: usize,
    pub left: f32,
    pub width: f32,
    pub top: f32,
    pub height: f32,
    pub active: bool,
    pub continues_before: bool,
    pub continues_after: bool,
    pub visible_minutes: i32,
    pub seed: i32,
}

struct Clipped {
    item: usize,
    start: NaiveDateTime,
    end: NaiveDateTime,
    lane: usize,
    lane_count: usize,
    cluster_minutes: i32,
}

pub fn layout_day(
    window: LogicalDayWindow,
    items: &[DayInput<'_>],
    now: NaiveDateTime,
) -> Vec<DayPlacement> {
    let mut visible = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let start = item.start.max(window.start);
            let end = item.end.min(window.end);
            let point = item.start == item.end && window.contains(item.start);
            (end > start || point).then_some(Clipped {
                item: index,
                start,
                end,
                lane: 0,
                lane_count: 1,
                cluster_minutes: (end - start).num_minutes() as i32,
            })
        })
        .collect::<Vec<_>>();

    for category in TimeCategory::ALL {
        let mut category_items = visible
            .iter_mut()
            .filter(|item| items[item.item].category == category)
            .collect::<Vec<_>>();
        category_items.sort_by_key(|item| (item.start, items[item.item].id));
        assign_overlap_lanes(&mut category_items);
    }

    visible.sort_by_key(|row| {
        let item = &items[row.item];
        (
            Reverse(item.end - item.start),
            item.start,
            category_index(item.category),
            item.id,
        )
    });
    visible
        .into_iter()
        .map(|row| {
            let item = &items[row.item];
            let visible_minutes = (row.end - row.start).num_minutes() as i32;
            let width_factor = 0.96 + (row.cluster_minutes as f32 / 210.0).min(1.0) * 0.56;
            let group_width = width_factor / 3.0;
            let group_left = match item.category {
                TimeCategory::SelfTime => 0.0,
                TimeCategory::Social => (1.0 - group_width) / 2.0,
                TimeCategory::Rest => 1.0 - group_width,
            };
            let width = group_width / row.lane_count as f32;
            let gap = if row.lane_count > 1 {
                (width * 0.2).min(0.004)
            } else {
                0.0
            };
            DayPlacement {
                item: row.item,
                left: group_left + row.lane as f32 * width + gap,
                width: width - gap * 2.0,
                top: window.fraction_at(row.start) as f32,
                height: (window.fraction_at(row.end) - window.fraction_at(row.start)) as f32,
                active: window.contains(now) && item.start <= now && now < item.end,
                continues_before: item.start < window.start,
                continues_after: item.end > window.end,
                visible_minutes,
                seed: dither_seed(item.source_id),
            }
        })
        .collect()
}

fn category_index(category: TimeCategory) -> u8 {
    match category {
        TimeCategory::SelfTime => 0,
        TimeCategory::Social => 1,
        TimeCategory::Rest => 2,
    }
}

fn assign_overlap_lanes(mut items: &mut [&mut Clipped]) {
    while let Some(first) = items.first() {
        let mut end = occupied_until(first);
        let mut count = 1;
        for item in items.iter().skip(1) {
            if item.start >= end {
                break;
            }
            end = end.max(occupied_until(item));
            count += 1;
        }
        let (cluster, rest) = items.split_at_mut(count);
        let mut lane_ends = Vec::new();
        let mut cluster_minutes = 0;
        for item in &mut *cluster {
            cluster_minutes = cluster_minutes.max(item.cluster_minutes);
            let end = occupied_until(item);
            if let Some(index) = lane_ends
                .iter()
                .position(|lane_end| *lane_end <= item.start)
            {
                lane_ends[index] = end;
                item.lane = index;
            } else {
                item.lane = lane_ends.len();
                lane_ends.push(end);
            }
        }
        for item in cluster {
            item.lane_count = lane_ends.len();
            item.cluster_minutes = cluster_minutes;
        }
        items = rest;
    }
}

fn occupied_until(item: &Clipped) -> NaiveDateTime {
    if item.start == item.end {
        item.end
            .checked_add_signed(Duration::minutes(1))
            .unwrap_or(item.end)
    } else {
        item.end
    }
}

fn dither_seed(id: &str) -> i32 {
    id.encode_utf16().fold(0x811c9dc5_u32, |seed, code| {
        (seed ^ u32::from(code)).wrapping_mul(0x01000193) & 0x7fffffff
    }) as i32
}

pub fn day_window_label(window: LogicalDayWindow) -> String {
    if window.start.time() == NaiveTime::MIN {
        "00:00–24:00".to_owned()
    } else {
        format!(
            "{}–次日{}",
            window.start.format("%H:%M"),
            window.end.format("%H:%M")
        )
    }
}

pub fn day_ticks(window: LogicalDayWindow) -> Vec<(String, f32)> {
    (0..=12)
        .map(|index| {
            let fraction = index as f32 / 12.0;
            let time = window
                .start
                .checked_add_signed(Duration::hours(index * 2))
                .unwrap_or(window.end);
            let label = match index {
                12 if window.start.time() == NaiveTime::MIN => "24:00".to_owned(),
                12 => format!("+1 {}", time.format("%H:%M")),
                _ => time.format("%H:%M").to_string(),
            };
            (label, fraction)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(value: &str) -> NaiveDateTime {
        value.parse().unwrap()
    }

    fn item<'a>(id: &'a str, start: &str, end: &str, category: TimeCategory) -> DayInput<'a> {
        DayInput {
            id,
            source_id: id,
            start: time(start),
            end: time(end),
            category,
        }
    }

    #[test]
    fn logical_day_clips_at_both_ends_and_keeps_the_owned_anchor() {
        let own_start = time("2026-08-10T09:00:00");
        let input = [
            item(
                "previous",
                "2026-08-09T23:00:00",
                "2026-08-10T10:00:00",
                TimeCategory::Rest,
            ),
            item(
                "owned",
                "2026-08-10T09:00:00",
                "2026-08-10T11:00:00",
                TimeCategory::SelfTime,
            ),
            item(
                "next",
                "2026-08-11T08:00:00",
                "2026-08-11T12:00:00",
                TimeCategory::Social,
            ),
            item(
                "point",
                "2026-08-10T18:00:00",
                "2026-08-10T18:00:00",
                TimeCategory::SelfTime,
            ),
        ];
        let window = LogicalDayWindow::from_start_owned(
            own_start.date(),
            input.iter().map(|item| item.start),
        );
        let layout = layout_day(window, &input, time("2026-08-10T09:30:00"));
        assert_eq!(window.start, own_start);
        assert_eq!(day_window_label(window), "09:00–次日09:00");
        assert_eq!(
            day_ticks(window).last().unwrap(),
            &("+1 09:00".to_owned(), 1.0)
        );
        assert!(layout[0].continues_before);
        assert_eq!(layout[0].visible_minutes, 60);
        assert!(layout[0].active);
        assert!(layout[1].continues_after);
        assert_eq!(layout[1].visible_minutes, 60);
        assert!(layout[2].active);
        assert_eq!(layout[3].visible_minutes, 0);
        assert!(!layout[3].active);
    }

    #[test]
    fn overlapping_same_category_cards_have_independent_hit_areas() {
        let day = time("2026-08-10T10:00:00");
        let window = LogicalDayWindow::calendar_day(day.date());
        let input = [
            item(
                "first",
                "2026-08-10T10:00:00",
                "2026-08-10T12:00:00",
                TimeCategory::Social,
            ),
            item(
                "second",
                "2026-08-10T10:45:00",
                "2026-08-10T12:15:00",
                TimeCategory::Social,
            ),
        ];
        let layout = layout_day(window, &input, day);
        assert!(layout[0].left + layout[0].width < layout[1].left);
        assert_ne!(layout[0].seed, layout[1].seed);
        assert_eq!(layout, layout_day(window, &input, day));
        assert_eq!(day_ticks(window).last().unwrap().0, "24:00");
    }
}
