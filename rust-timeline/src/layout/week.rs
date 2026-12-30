use chrono::{NaiveDate, NaiveDateTime, TimeDelta, Timelike};
use std::collections::BTreeMap;

pub struct WeekInput<'a> {
    pub id: &'a str,
    pub source_id: &'a str,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub all_day: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeekPlacement {
    pub item: usize,
    pub members: Vec<usize>,
    pub day: i32,
    pub day_span: i32,
    pub start_minute: i32,
    pub end_minute: i32,
    pub lane: i32,
    pub lane_count: i32,
    pub all_day: bool,
}

pub fn layout_week(week_start: NaiveDate, items: &[WeekInput<'_>]) -> Vec<WeekPlacement> {
    let week_end = week_start + TimeDelta::days(7);
    let week_start_time = week_start.and_hms_opt(0, 0, 0).unwrap();
    let week_end_time = week_end.and_hms_opt(0, 0, 0).unwrap();
    let mut buckets = BTreeMap::<(&str, i32, i32), Vec<(i32, usize)>>::new();
    let mut all_day = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if item.start >= item.end || item.start >= week_end_time || item.end <= week_start_time {
            continue;
        }
        let start_date = item.start.date();
        let last_date = (item.end - TimeDelta::nanoseconds(1)).date();
        let first_day = (start_date - week_start).num_days() as i32;
        if item.all_day || start_date != last_date {
            let day = first_day.max(0);
            let end_day = ((last_date - week_start).num_days() as i32 + 1).min(7);
            all_day.push(WeekPlacement {
                item: index,
                members: vec![index],
                day,
                day_span: end_day - day,
                start_minute: 0,
                end_minute: 1440,
                lane: 0,
                lane_count: 1,
                all_day: true,
            });
        } else {
            let start = (item.start.num_seconds_from_midnight() / 60) as i32;
            let end = (start + (item.end - item.start).num_minutes() as i32).clamp(start + 1, 1440);
            buckets
                .entry((item.source_id, start, end))
                .or_default()
                .push((first_day, index));
        }
    }

    all_day.sort_by_key(|placement| (items[placement.item].start, items[placement.item].id));
    let mut lane_ends = Vec::new();
    for placement in &mut all_day {
        placement.lane = take_lane(
            &mut lane_ends,
            placement.day,
            placement.day + placement.day_span,
        );
    }
    let all_day_lanes = lane_ends.len() as i32;
    for placement in &mut all_day {
        placement.lane_count = all_day_lanes;
    }

    let mut singles: [Vec<WeekPlacement>; 7] = Default::default();
    let mut ranges = Vec::new();
    for ((_, start_minute, end_minute), mut entries) in buckets {
        entries.sort_unstable();
        for contiguous in entries.chunk_by(|previous, next| next.0 == previous.0 + 1) {
            let (day, item) = contiguous[0];
            let day_span = contiguous.len() as i32;
            let placement = WeekPlacement {
                item,
                members: contiguous.iter().map(|entry| entry.1).collect(),
                day,
                day_span,
                start_minute,
                end_minute,
                lane: 0,
                lane_count: 1,
                all_day: false,
            };
            if day_span == 1 {
                singles[day as usize].push(placement);
            } else {
                ranges.push(placement);
            }
        }
    }

    let mut placements = all_day;
    for mut events in singles {
        events.sort_by_key(|placement| (placement.start_minute, items[placement.item].id));
        let mut remaining = events.as_mut_slice();
        while let Some(first) = remaining.first() {
            let mut cluster_end = first.end_minute;
            let mut count = 1;
            for event in remaining.iter().skip(1) {
                if event.start_minute >= cluster_end {
                    break;
                }
                cluster_end = cluster_end.max(event.end_minute);
                count += 1;
            }
            let (cluster, rest) = remaining.split_at_mut(count);
            lane_ends.clear();
            for event in &mut *cluster {
                event.lane = take_lane(&mut lane_ends, event.start_minute, event.end_minute);
            }
            for event in cluster {
                event.lane_count = lane_ends.len() as i32;
            }
            remaining = rest;
        }
        placements.extend(events);
    }
    // Wide date ranges retain a visible drag target above intersecting one-day cards.
    ranges.sort_by_key(|event| (event.day, event.start_minute, items[event.item].id));
    placements.extend(ranges);
    placements
}

fn take_lane(lanes: &mut Vec<i32>, start: i32, end: i32) -> i32 {
    if let Some(index) = lanes.iter().position(|lane_end| *lane_end <= start) {
        lanes[index] = end;
        index as i32
    } else {
        let index = lanes.len() as i32;
        lanes.push(end);
        index
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item<'a>(
        id: &'a str,
        source_id: &'a str,
        start: &str,
        end: &str,
        all_day: bool,
    ) -> WeekInput<'a> {
        WeekInput {
            id,
            source_id,
            start: start.parse().unwrap(),
            end: end.parse().unwrap(),
            all_day,
        }
    }

    #[test]
    fn grouped_days_keep_each_source_occurrence_and_connected_overlaps_share_lanes() {
        let week_start = "2026-08-10".parse().unwrap();
        let input = [
            item(
                "a",
                "a",
                "2026-08-10T09:00:00",
                "2026-08-10T10:00:00",
                false,
            ),
            item(
                "b",
                "b",
                "2026-08-10T09:30:00",
                "2026-08-10T11:00:00",
                false,
            ),
            item(
                "c",
                "c",
                "2026-08-10T10:00:00",
                "2026-08-10T11:00:00",
                false,
            ),
            item(
                "weekly@10",
                "weekly",
                "2026-08-10T09:00:00",
                "2026-08-10T10:00:00",
                false,
            ),
            item(
                "weekly@11",
                "weekly",
                "2026-08-11T09:00:00",
                "2026-08-11T10:00:00",
                false,
            ),
            item(
                "weekly@13",
                "weekly",
                "2026-08-13T09:00:00",
                "2026-08-13T10:00:00",
                false,
            ),
        ];
        let result = layout_week(week_start, &input);
        assert_eq!(result.len(), 5);
        assert_eq!(
            result[..3]
                .iter()
                .map(|event| (event.lane, event.lane_count))
                .collect::<Vec<_>>(),
            [(0, 2), (1, 2), (0, 2)]
        );
        assert_eq!(result[3].day, 3);
        assert_eq!(result[4].day_span, 2);
        assert_eq!(result[4].members, [3, 4]);
    }

    #[test]
    fn dates_and_overnight_records_are_clipped_into_independent_all_day_lanes() {
        let week_start = "2026-08-10".parse().unwrap();
        let input = [
            item(
                "timeline:range",
                "range",
                "2026-08-08T00:00:00",
                "2026-08-12T00:00:00",
                true,
            ),
            item(
                "timeline:single",
                "single",
                "2026-08-10T00:00:00",
                "2026-08-11T00:00:00",
                true,
            ),
            item(
                "sleep",
                "sleep",
                "2026-08-10T22:00:00",
                "2026-08-11T07:00:00",
                false,
            ),
            item(
                "late",
                "late",
                "2026-08-12T22:00:00",
                "2026-08-13T00:00:00",
                false,
            ),
            item(
                "outside",
                "outside",
                "2026-08-09T09:00:00",
                "2026-08-10T00:00:00",
                false,
            ),
        ];
        let result = layout_week(week_start, &input);
        assert_eq!(result.len(), 4);
        assert_eq!(
            result[..3]
                .iter()
                .map(|event| (event.day, event.day_span, event.lane))
                .collect::<Vec<_>>(),
            [(0, 2, 0), (0, 1, 1), (0, 2, 2)]
        );
        assert!(result[..3].iter().all(|event| event.all_day));
        assert_eq!(
            (result[3].day, result[3].end_minute, result[3].all_day),
            (2, 1440, false)
        );
    }
}
