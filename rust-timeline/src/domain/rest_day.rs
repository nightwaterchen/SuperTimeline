use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RegionMode {
    Manual,
    #[default]
    #[serde(other)]
    Auto,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScheduleMode {
    Rotation,
    Calendar,
    #[default]
    #[serde(other)]
    Weekly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RestDayType {
    RestDay,
    #[default]
    #[serde(other)]
    Workday,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestDaySettings {
    #[serde(default = "schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub region_mode: RegionMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual_region_code: Option<String>,
    #[serde(default = "enabled")]
    pub statutory_enabled: bool,
    #[serde(default)]
    pub schedule_mode: ScheduleMode,
    #[serde(default, deserialize_with = "weekdays")]
    pub weekly_rest_weekdays: BTreeSet<u32>,
    #[serde(
        default,
        deserialize_with = "optional_date",
        skip_serializing_if = "Option::is_none"
    )]
    pub rotation_anchor_date: Option<NaiveDate>,
    #[serde(default = "default_pattern", deserialize_with = "rotation_pattern")]
    pub rotation_pattern: Vec<RestDayType>,
    #[serde(default, deserialize_with = "date_set")]
    pub calendar_rest_dates: BTreeSet<NaiveDate>,
    #[serde(default, deserialize_with = "date_overrides")]
    pub date_overrides: BTreeMap<NaiveDate, RestDayType>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for RestDaySettings {
    fn default() -> Self {
        Self {
            schema_version: schema_version(),
            region_mode: RegionMode::Auto,
            manual_region_code: None,
            statutory_enabled: true,
            schedule_mode: ScheduleMode::Weekly,
            weekly_rest_weekdays: BTreeSet::from([6, 7]),
            rotation_anchor_date: None,
            rotation_pattern: default_pattern(),
            calendar_rest_dates: BTreeSet::new(),
            date_overrides: BTreeMap::new(),
            extra: BTreeMap::new(),
        }
    }
}

impl RestDaySettings {
    pub fn from_legacy_json(value: Value) -> Result<Self, serde_json::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct LegacySettings {
            #[serde(default)]
            region_mode: RegionMode,
            #[serde(default)]
            manual_region_code: Option<String>,
            #[serde(default = "enabled")]
            statutory_enabled: bool,
            #[serde(default, deserialize_with = "weekdays")]
            custom_rest_weekdays: BTreeSet<u32>,
            #[serde(default, deserialize_with = "date_set")]
            custom_rest_dates: BTreeSet<NaiveDate>,
            #[serde(flatten)]
            extra: BTreeMap<String, Value>,
        }

        let legacy: LegacySettings = serde_json::from_value(value)?;
        let mut settings = Self {
            region_mode: legacy.region_mode,
            manual_region_code: (legacy.region_mode == RegionMode::Manual)
                .then_some(legacy.manual_region_code)
                .flatten(),
            statutory_enabled: legacy.statutory_enabled,
            ..Self::default()
        };
        settings
            .weekly_rest_weekdays
            .extend(legacy.custom_rest_weekdays);
        settings.date_overrides.extend(
            legacy
                .custom_rest_dates
                .into_iter()
                .map(|date| (date, RestDayType::RestDay)),
        );
        let owned_fields = [
            "schemaVersion",
            "scheduleMode",
            "weeklyRestWeekdays",
            "rotationAnchorDate",
            "rotationPattern",
            "calendarRestDates",
            "dateOverrides",
        ];
        settings.extra = legacy
            .extra
            .into_iter()
            .filter(|(key, _)| !owned_fields.contains(&key.as_str()))
            .collect();
        Ok(settings)
    }

    pub fn region_code(&self, locale: Option<&str>) -> String {
        if self.region_mode == RegionMode::Manual
            && let Some(code) = self.manual_region_code.as_deref().and_then(valid_region)
        {
            return code;
        }
        resolve_region_code(locale)
    }

    pub fn is_rest_day(
        &self,
        date: NaiveDate,
        region_code: &str,
        year_data: Option<&RestDayYearData>,
    ) -> bool {
        if self.statutory_enabled {
            if let Some(data) =
                year_data.filter(|data| data.year == date.year() && data.region_code == region_code)
            {
                if data.workday_overrides.contains(&date) {
                    return false;
                }
                if data.rest_days.contains(&date) {
                    return true;
                }
            }
            return date.weekday().number_from_monday() >= 6;
        }

        if self.schedule_mode == ScheduleMode::Calendar {
            return self.calendar_rest_dates.contains(&date);
        }
        if let Some(day_type) = self.date_overrides.get(&date) {
            return *day_type == RestDayType::RestDay;
        }
        match self.schedule_mode {
            ScheduleMode::Weekly => self
                .weekly_rest_weekdays
                .contains(&date.weekday().number_from_monday()),
            ScheduleMode::Rotation => self.rotation_anchor_date.is_some_and(|anchor| {
                let pattern = &self.rotation_pattern;
                if pattern.is_empty() {
                    return false;
                }
                let index = (date - anchor).num_days().rem_euclid(pattern.len() as i64) as usize;
                pattern[index] == RestDayType::RestDay
            }),
            ScheduleMode::Calendar => false,
        }
    }
}

fn schema_version() -> u32 {
    3
}

fn enabled() -> bool {
    true
}

fn default_pattern() -> Vec<RestDayType> {
    vec![
        RestDayType::Workday,
        RestDayType::Workday,
        RestDayType::RestDay,
    ]
}

fn weekdays<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BTreeSet<u32>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .map(|day| day as u32)
        .filter(|day| (1..=7).contains(day))
        .collect())
}

fn parse_date(value: &Value) -> Option<NaiveDate> {
    let raw = value.as_str()?;
    raw.parse().ok().or_else(|| {
        raw.parse::<chrono::NaiveDateTime>()
            .ok()
            .map(|time| time.date())
    })
}

fn optional_date<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<NaiveDate>, D::Error> {
    Ok(parse_date(&Value::deserialize(deserializer)?))
}

fn date_set<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BTreeSet<NaiveDate>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(parse_date)
        .collect())
}

fn date_overrides<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<NaiveDate, RestDayType>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(key, value)| {
            let day_type = match value.as_str()? {
                "workday" => RestDayType::Workday,
                "restDay" => RestDayType::RestDay,
                _ => return None,
            };
            Some((key.parse().ok()?, day_type))
        })
        .collect())
}

fn rotation_pattern<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<RestDayType>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    let pattern = value
        .as_array()
        .into_iter()
        .flatten()
        .take(31)
        .map(|item| {
            if item.as_str() == Some("restDay") {
                RestDayType::RestDay
            } else {
                RestDayType::Workday
            }
        })
        .collect::<Vec<_>>();
    Ok(if pattern.is_empty() {
        default_pattern()
    } else {
        pattern
    })
}

fn valid_region(code: &str) -> Option<String> {
    let code = code.trim();
    (code.len() == 2 && code.bytes().all(|c| c.is_ascii_alphabetic()))
        .then(|| code.to_ascii_uppercase())
}

pub fn resolve_region_code(locale: Option<&str>) -> String {
    locale
        .and_then(|locale| {
            locale
                .split(['-', '_'])
                .skip(1)
                .filter_map(valid_region)
                .last()
        })
        .unwrap_or_else(|| "CN".to_owned())
}

pub const HOLIDAY_REGIONS: [(&str, &str); 12] = [
    ("CN", "中国大陆"),
    ("HK", "中国香港"),
    ("MO", "中国澳门"),
    ("TW", "中国台湾"),
    ("JP", "日本"),
    ("KR", "韩国"),
    ("SG", "新加坡"),
    ("US", "美国"),
    ("GB", "英国"),
    ("DE", "德国"),
    ("FR", "法国"),
    ("AU", "澳大利亚"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestDayYearData {
    pub year: i32,
    pub region_code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched_at: Option<String>,
    #[serde(default, deserialize_with = "date_set")]
    pub rest_days: BTreeSet<NaiveDate>,
    #[serde(default, deserialize_with = "date_set")]
    pub workday_overrides: BTreeSet<NaiveDate>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl RestDayYearData {
    pub fn empty(year: i32, region_code: String) -> Self {
        Self {
            year,
            region_code,
            fetched_at: None,
            rest_days: BTreeSet::new(),
            workday_overrides: BTreeSet::new(),
            extra: BTreeMap::new(),
        }
    }

    pub fn from_china_response(year: i32, response: &Value, fetched_at: String) -> Option<Self> {
        let entries = response.get("holiday")?.as_object()?;
        let mut data = Self::empty(year, "CN".to_owned());
        for (key, entry) in entries {
            let date = entry
                .get("date")
                .and_then(parse_date)
                .or_else(|| format!("{year}-{key}").parse().ok());
            if let Some(date) = date.filter(|date| date.year() == year)
                && let Some(holiday) = entry.get("holiday").and_then(Value::as_bool)
            {
                if holiday {
                    data.rest_days.insert(date);
                } else {
                    data.workday_overrides.insert(date);
                }
            }
        }
        data.fetched_at = Some(fetched_at);
        Some(data)
    }

    pub fn from_nager_response(
        year: i32,
        region_code: String,
        response: &Value,
        fetched_at: String,
    ) -> Option<Self> {
        let entries = response.as_array()?;
        let mut data = Self::empty(year, region_code);
        data.rest_days.extend(
            entries
                .iter()
                .filter_map(|entry| entry.get("date").and_then(parse_date))
                .filter(|date| date.year() == year),
        );
        data.fetched_at = Some(fetched_at);
        Some(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn date(value: &str) -> NaiveDate {
        value.parse().unwrap()
    }

    #[test]
    fn statutory_priority_and_region_isolation_match_the_flutter_controller() {
        let mut settings = RestDaySettings::default();
        let makeup = date("2026-02-14");
        let holiday = date("2026-02-16");
        settings
            .date_overrides
            .insert(holiday, RestDayType::Workday);
        let data = RestDayYearData::from_china_response(
            2026,
            &json!({"holiday": {
                "02-14": {"date": "2026-02-14", "holiday": false},
                "02-16": {"date": "2026-02-16", "holiday": true},
            }}),
            "2026-02-01T00:00:00Z".to_owned(),
        )
        .unwrap();
        assert!(!settings.is_rest_day(makeup, "CN", Some(&data)));
        assert!(settings.is_rest_day(holiday, "CN", Some(&data)));
        assert!(settings.is_rest_day(makeup, "TW", Some(&data)));
        assert!(!settings.is_rest_day(holiday, "TW", Some(&data)));
        assert!(settings.is_rest_day(makeup, "CN", None));
    }

    #[test]
    fn personal_calendar_and_rotation_apply_their_own_rules() {
        let anchor = date("2026-08-10");
        let before = date("2026-08-09");
        let mut settings = RestDaySettings {
            statutory_enabled: false,
            schedule_mode: ScheduleMode::Rotation,
            rotation_anchor_date: Some(anchor),
            ..RestDaySettings::default()
        };
        assert!(settings.is_rest_day(before, "CN", None));
        assert!(!settings.is_rest_day(anchor, "CN", None));
        assert!(settings.is_rest_day(date("2026-08-12"), "CN", None));
        settings.date_overrides.insert(before, RestDayType::Workday);
        assert!(!settings.is_rest_day(before, "CN", None));
        settings.schedule_mode = ScheduleMode::Calendar;
        settings.calendar_rest_dates.insert(before);
        settings.date_overrides.insert(anchor, RestDayType::RestDay);
        assert!(settings.is_rest_day(before, "CN", None));
        assert!(!settings.is_rest_day(anchor, "CN", None));
        settings.schedule_mode = ScheduleMode::Weekly;
        settings.weekly_rest_weekdays.clear();
        assert!(!settings.is_rest_day(date("2026-08-15"), "CN", None));
    }

    #[test]
    fn v1_personal_rules_upgrade_to_schema_three_and_preserve_unknowns() {
        let settings = RestDaySettings::from_legacy_json(json!({
            "regionMode": "manual", "manualRegionCode": "HK", "statutoryEnabled": false,
            "customRestWeekdays": [2, 7, 8], "customRestDates": ["2026-08-10"], "future": true
        }))
        .unwrap();
        assert_eq!(settings.region_code(Some("zh-TW")), "HK");
        assert_eq!(settings.weekly_rest_weekdays, BTreeSet::from([2, 6, 7]));
        assert!(settings.is_rest_day(date("2026-08-10"), "HK", None));
        let encoded = serde_json::to_value(&settings).unwrap();
        assert_eq!(encoded["schemaVersion"], 3);
        assert_eq!(encoded["future"], true);
        assert_eq!(
            serde_json::from_value::<RestDaySettings>(encoded).unwrap(),
            settings
        );
        assert_eq!(resolve_region_code(Some("zh-Hant-TW")), "TW");
        assert_eq!(resolve_region_code(Some("zh")), "CN");
    }
}
