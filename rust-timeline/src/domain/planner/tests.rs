use super::*;
use serde_json::json;

fn date(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

fn time(s: &str) -> NaiveDateTime {
    s.parse().unwrap()
}

fn weekend(date: NaiveDate) -> bool {
    weekday_number(date) >= 6
}

fn weekly_schedule() -> Schedule {
    serde_json::from_value(json!({
        "id": "weekly", "title": "周计划", "category": "social",
        "start": "2026-08-10T09:00:00.000", "end": "2026-08-10T10:00:00.000",
        "span": "week", "repeats": true, "recurrenceStart": "2026-08-10T00:00:00.000",
        "weekdays": [1, 2], "customColorValue": 4289361698_u32, "backgroundImage": "training.png",
        "futureSetting": {"value": 8}
    }))
    .unwrap()
}

// The recurrence expectations mirror test/planner_view_model_test.dart.
#[test]
fn expands_overnight_repeats_and_totals_each_clipped_fragment() {
    let schedule: Schedule = serde_json::from_value(json!({
        "id": "daily-sleep", "title": "睡觉", "category": "rest",
        "start": "2026-07-15T22:00:00.000", "end": "2026-07-16T07:00:00.000",
        "repeats": true, "recurrenceStart": "2026-07-15T00:00:00.000",
        "completedDates": ["2026-07-16"]
    }))
    .unwrap();
    let start = midnight(date("2026-07-16"));
    let end = midnight(date("2026-07-17"));
    let items = query_schedules([&schedule], start, end, None, weekend);
    assert_eq!(
        items
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        ["daily-sleep@2026-07-15", "daily-sleep@2026-07-16"]
    );
    assert_eq!(
        totals_for_range(&items, start, end)[&TimeCategory::Rest],
        540
    );
    assert!(!items[0].completed);
    assert!(items[1].completed);
    assert_eq!(
        schedules_for_day([&schedule], start.date(), weekend),
        items[1..]
    );

    let logical_day =
        LogicalDayWindow::from_start_owned(start.date(), items.iter().map(|item| item.start));
    assert_eq!(logical_day.start, items[1].start);
    assert_eq!(
        logical_day.visible_duration(items[1].start, items[1].end),
        Duration::hours(9)
    );
    assert_eq!(logical_day.fraction_at(logical_day.end), 1.0);
    assert!(!logical_day.contains(logical_day.end));
}

#[test]
fn monthly_week_buckets_and_year_overview_have_distinct_queries() {
    let monthly: Schedule = serde_json::from_value(json!({
        "id": "monthly", "title": "月计划", "category": "rest",
        "start": "2026-08-03T18:00:00.000", "end": "2026-08-03T19:00:00.000",
        "span": "month", "repeats": true, "recurrenceStart": "2026-08-01T00:00:00.000",
        "weekdays": [1], "monthWeeks": [1, 3]
    }))
    .unwrap();
    let yearly: Schedule = serde_json::from_value(json!({
        "id": "year-overview", "title": "年度阶段",
        "start": "2026-02-01T00:00:00.000", "end": "2026-03-01T00:00:00.000",
        "span": "year", "repeats": true, "recurrenceStart": "2026-01-01T00:00:00.000",
        "months": [2, 6, 6]
    }))
    .unwrap();

    let result = query_schedules(
        [&monthly, &yearly],
        midnight(date("2026-08-01")),
        midnight(date("2026-09-01")),
        None,
        weekend,
    );
    assert_eq!(
        result
            .iter()
            .map(|item| item.start.day())
            .collect::<Vec<_>>(),
        [3, 17]
    );
    let start = midnight(date("2027-01-01"));
    let end = midnight(date("2028-01-01"));
    let overview = query_schedules(
        [&monthly, &yearly],
        start,
        end,
        Some(ScheduleSpan::Year),
        weekend,
    );
    assert_eq!(
        overview
            .iter()
            .map(|item| item.start.month())
            .collect::<Vec<_>>(),
        [2, 6]
    );
    assert!(
        overview
            .iter()
            .all(|item| item.duration() == Duration::zero())
    );
    assert_eq!(
        totals_for_range(&overview, start, end)[&TimeCategory::SelfTime],
        0
    );
}

#[test]
fn workdays_completion_exclusion_and_series_cutoff_are_independent() {
    let mut source = weekly_schedule();
    source.span = ScheduleSpan::Day;
    source.repeat_day_scope = RepeatDayScope::Workdays;
    let monday = date("2026-08-10");
    let tuesday = date("2026-08-11");
    let thursday = date("2026-08-13");
    let completion = source.toggle_occurrence(monday).unwrap().updated.unwrap();
    let excluded = completion
        .delete_occurrence(tuesday, ScheduleDeleteScope::Occurrence)
        .unwrap()
        .updated
        .unwrap();
    let result = excluded
        .delete_occurrence(thursday, ScheduleDeleteScope::FromThisDate)
        .unwrap()
        .updated
        .unwrap();
    assert_eq!(result.recurrence_end, Some(midnight(date("2026-08-12"))));
    let rest_day = |value| value == date("2026-08-12") || weekend(value);
    let occurrences = query_schedules(
        [&result],
        midnight(monday),
        midnight(date("2026-08-17")),
        None,
        rest_day,
    );
    assert_eq!(occurrences.len(), 1);
    assert_eq!(occurrences[0].start.date(), monday);
    assert!(occurrences[0].completed);
    assert!(!source.completed);
}

// Both drag scopes follow test/week_schedule_change_test.dart.
#[test]
fn a_week_range_change_updates_the_rule_or_creates_an_isolated_override() {
    let source = weekly_schedule();
    let mut replacement = source.clone();
    replacement.start = time("2026-08-11T08:30:00");
    replacement.end = time("2026-08-11T10:00:00");
    let original = [date("2026-08-10"), date("2026-08-11")];
    let target = [date("2026-08-11"), date("2026-08-12")];
    let change = source
        .replace_range(&original, &replacement, &target, ScheduleChangeScope::All)
        .unwrap();
    assert!(change.added.is_none());
    let updated = change.updated.unwrap();
    assert_eq!(updated.weekdays, [2, 3]);
    assert_eq!(updated.end - updated.start, Duration::minutes(90));
    assert_eq!(updated.extra, source.extra);
    assert_eq!(updated.background_image.as_deref(), Some("training.png"));

    let change = source
        .replace_range(
            &original,
            &replacement,
            &target,
            ScheduleChangeScope::Occurrence,
        )
        .unwrap();
    let updated = change.updated.unwrap();
    let override_item = change.added.unwrap();
    assert_eq!(updated.excluded_dates, ["2026-08-10", "2026-08-11"]);
    assert_eq!(override_item.weekdays, [2, 3]);
    assert_eq!(override_item.span, ScheduleSpan::Week);
    assert!(!override_item.repeats);
    let occurrences = query_schedules(
        [&updated, &override_item],
        midnight(original[0]),
        midnight(date("2026-08-17")),
        None,
        weekend,
    );
    assert_eq!(occurrences.len(), 2);
    assert!(
        occurrences
            .iter()
            .all(|item| item.source.id == override_item.id)
    );
    assert!(
        occurrences
            .iter()
            .all(|item| item.duration() == Duration::minutes(90))
    );
}

#[test]
fn a_single_occurrence_override_keeps_artwork_without_duplicating_its_rule() {
    let source = weekly_schedule();
    let mut replacement = source.clone();
    replacement.start = time("2026-08-11T11:00:00");
    replacement.end = time("2026-08-11T12:00:00");
    let change = source
        .replace_occurrence(
            date("2026-08-10"),
            &replacement,
            ScheduleChangeScope::Occurrence,
        )
        .unwrap();
    let stored = change.added.unwrap();
    assert_eq!(stored.id, "weekly@2026-08-10");
    assert_eq!(stored.start, replacement.start);
    assert_eq!(stored.custom_color_value, source.custom_color_value);
    assert_eq!(stored.background_image, source.background_image);
    assert!(!stored.is_series());
    let updated = change.updated.unwrap();
    assert_eq!(updated.excluded_dates, ["2026-08-10"]);
    let json = serde_json::to_value(&updated).unwrap();
    assert_eq!(json["futureSetting"], json!({"value": 8}));
    assert_eq!(json["span"], "week");
    assert!(json.get("seriesId").is_none());
}

#[test]
fn bills_clamp_short_months_and_keep_payment_state_by_year_and_month() {
    let mut bill: FixedItem = serde_json::from_value(json!({
        "id": "rent", "name": "房租", "dueDay": 31, "amountFen": 280000,
        "reminderDays": 2, "paidMonths": ["2026-02"], "futureSetting": 3
    }))
    .unwrap();
    let february = date("2026-02-01");
    assert_eq!(bill.due_date(february), date("2026-02-28"));
    assert_eq!(bill.due_date(date("2028-02-01")), date("2028-02-29"));
    assert!(bill.is_paid(february));
    assert!(!bill.is_paid(date("2027-02-01")));
    let mut summary = billing_summary([&bill], february, date("2026-02-26"));
    assert_eq!(summary.paid_fen, 280_000);
    assert!(summary.next.is_none());
    bill.toggle_paid(february);
    summary = billing_summary([&bill], february, date("2026-02-26"));
    assert_eq!(summary.pending_count, 1);
    assert_eq!(summary.next.unwrap().id, "rent");
    assert!(bill.is_due_soon(february, date("2026-02-26")));
    assert_eq!(serde_json::to_value(&bill).unwrap()["futureSetting"], 3);
}
