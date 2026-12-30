use crate::{layout, model::*};
use chrono::{Duration, NaiveDate, NaiveDateTime};
use serde_json::{Value, json};
const SAMPLE: &str = include_str!("../fixtures/d5-v6.json");
fn sample() -> Snapshot {
    Snapshot::decode(SAMPLE).unwrap()
}
fn now() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 9, 24)
        .unwrap()
        .and_hms_opt(13, 10, 0)
        .unwrap()
}

#[test]
fn matches_original_dart_oracle_for_every_d5_task() {
    let s = sample();
    let oracle: Vec<Value> =
        serde_json::from_str(include_str!("../fixtures/dart-oracle.json")).unwrap();
    assert!(oracle.len() > 80);
    for row in oracle {
        let id = row["id"].as_str().unwrap();
        let t = s.task(id).unwrap();
        let pi = s.plan_of(id).unwrap();
        assert_eq!(
            format!("{:?}", t.range.phase(now())).to_lowercase(),
            row["phase"],
            "phase {id}"
        );
        assert_eq!(t.range.label(), row["label"], "label {id}");
        assert_eq!(s.resolved_color(pi, id), row["color"], "color {id}");
        let c = s.constraint(pi, Some(id));
        let expected = &row["below"];
        assert_eq!(
            serde_json::to_value(&c.grains).unwrap(),
            expected["grains"],
            "grains {id}"
        );
        assert_eq!(json!(c.start), expected["start"], "start {id}");
        assert_eq!(json!(c.end), expected["end"], "end {id}");
        assert_eq!(json!(c.min), expected["min"], "min {id}");
        assert_eq!(json!(c.max), expected["max"], "max {id}");
    }
}
#[test]
fn v6_roundtrip_preserves_all_fields_and_unknown_data() {
    let mut raw: Value = serde_json::from_str(SAMPLE).unwrap();
    raw["schedules"] = json!([{"id":"schedule-original","futureField":{"x":[1,2,3]}}]);
    raw["unknownRoot"] = json!({"opaque":true});
    raw["timelines"][0]["futurePlan"] = json!(["keep"]);
    raw["timelines"][0]["tasks"][0]["futureTask"] = json!({"opaque":"保持"});
    let s = Snapshot::decode(&raw.to_string()).unwrap();
    let actual = serde_json::to_value(&s).unwrap();
    assert_eq!(actual, raw);
}
#[test]
fn reads_preferences_wrapper_without_writing() {
    let wrapper = json!({"flutter.super_timeline.snapshot.v1":SAMPLE});
    assert_eq!(
        Snapshot::decode(&wrapper.to_string())
            .unwrap()
            .timelines
            .len(),
        7
    );
}
#[test]
fn malformed_input_and_unsupported_versions_are_rejected() {
    let mut raw: Value = serde_json::from_str(SAMPLE).unwrap();
    raw["version"] = json!(5);
    assert!(Snapshot::decode(&raw.to_string()).is_err());
    raw["version"] = json!(6);
    raw["timelines"][0]["tasks"][0]["start"] = json!("2026-02-30");
    assert!(Snapshot::decode(&raw.to_string()).is_err());
    assert!(Snapshot::decode("not JSON").is_err());
}
#[test]
fn parses_compact_ranges_and_leap_dates() {
    let c = Constraint::default();
    let d = now().date();
    assert_eq!(
        parse_input(Grain::Day, "12.14—20", &c, d).unwrap().label(),
        "12.14—20"
    );
    assert_eq!(
        parse_input(Grain::Month, "03—05月", &c, d).unwrap().label(),
        "03—05月"
    );
    assert!(parse_input(Grain::Day, "2026.02.29", &c, d).is_err());
    assert!(parse_input(Grain::Day, "2028.02.29", &c, d).is_ok());
    assert!(parse_input(Grain::Day, "12.20—14", &c, d).is_err());
}
#[test]
fn root_time_and_parent_overflow_are_blocked() {
    let s = sample();
    let c = s.constraint(3, Some("ride"));
    assert!(parse_input(Grain::Time, "13:59—14:20", &c, now().date()).is_err());
    assert!(parse_input(Grain::Time, "14:00—16:31", &c, now().date()).is_err());
    assert!(parse_input(Grain::Time, "14:00—16:30", &c, now().date()).is_ok());
    assert!(parse_input(Grain::Time, "14:00", &Constraint::default(), now().date()).is_err());
}
#[test]
fn shortening_parent_cannot_remove_existing_children_time() {
    let mut s = sample();
    let original = serde_json::to_value(&s).unwrap();
    let mut t = s.task("ride").unwrap().clone();
    t.range.end_time = Some("15:00".into());
    assert!(s.save_task(3, None, t).is_err());
    assert_eq!(serde_json::to_value(s).unwrap(), original);
}
#[test]
fn moving_next_sibling_cannot_squeeze_point_children() {
    let mut s = sample();
    let c = s.constraint(3, Some("sunset"));
    assert_eq!(c.max, 1230);
    let mut child = s.task("sunrise").unwrap().clone();
    child.id = "point-child".into();
    child.range = parse_input(Grain::Time, "19:00—20:15", &c, now().date()).unwrap();
    child.children.clear();
    s.save_task(3, Some("sunset"), child).unwrap();
    let mut next = s.task("bonfire").unwrap().clone();
    next.range.start_time = Some("20:00".into());
    assert!(
        s.save_task(3, None, next)
            .unwrap_err()
            .contains("琵琶湖日出")
    );
    assert_eq!(
        s.task("bonfire").unwrap().range.start_time.as_deref(),
        Some("20:30")
    );
}
#[test]
fn metadata_edits_preserve_children_provenance_and_inherited_color() {
    let mut s = sample();
    let count = s.task("ulan").unwrap().children.len();
    let mut t = s.task("ulan").unwrap().clone();
    t.title = "已编辑".into();
    t.color = Some("pink".into());
    s.save_task(3, None, t).unwrap();
    assert_eq!(s.task("ulan").unwrap().children.len(), count);
    assert_eq!(s.resolved_color(3, "ride"), "pink");
}
#[test]
fn today_times_only_depend_on_clock_on_today() {
    let s = sample();
    let r = &s.task("ride").unwrap().range;
    assert_eq!(r.phase(now()), Phase::Future);
    assert_eq!(r.phase(now() + Duration::hours(2)), Phase::Now);
    assert_eq!(r.phase(now() + Duration::days(1)), Phase::Past);
}
#[test]
fn layout_keeps_single_cross_self_card_and_browse_bounds() {
    let s = sample();
    let mut v = layout::View {
        path: vec!["ulan".into(), "day5".into()],
        focus: Some(3),
        ..Default::default()
    };
    let result = layout::compute(&s, &mut v, now(), 1440., 844.);
    assert!(
        result
            .items
            .iter()
            .any(|i| i.is_self && i.id == "day5" && !i.dim)
    );
    assert!(!result.items.iter().any(|i| !i.is_self && i.id == "day5"));
    assert!(
        result
            .items
            .iter()
            .filter(|i| !i.dim)
            .all(|i| i.stream == "kids:ulan" || i.stream == "kids:day5")
    );
    assert!(result.items.iter().any(|i| i.dim && i.plan != 3));
    v.drill_pan = -1e9;
    layout::compute(&s, &mut v, now(), 960., 664.);
    assert!(v.drill_pan > -1e6);
    v.path.clear();
    v.focus = None;
    v.pan = 1e9;
    v.scroll = -1e9;
    layout::compute(&s, &mut v, now(), 960., 664.);
    assert!(v.pan < 1e6 && v.scroll > -1e6);
}
#[test]
fn empty_and_deep_trees_layout_without_data_loss() {
    let mut s = sample();
    s.timelines.clear();
    let mut v = layout::View::default();
    assert!(
        layout::compute(&s, &mut v, now(), 960., 664.)
            .items
            .is_empty()
    );
    let mut s = sample();
    let mut v = layout::View {
        path: vec!["ulan".into(), "day5".into(), "ride".into()],
        ..Default::default()
    };
    let l = layout::compute(&s, &mut v, now(), 960., 664.);
    assert!(l.items.iter().any(|i| i.is_self && i.id == "ride"));
    let id = s.task("ride").unwrap().children[0].id.clone();
    assert!(remove(&mut s.timelines[3].tasks, "ride"));
    assert!(s.task(&id).is_none());
}
