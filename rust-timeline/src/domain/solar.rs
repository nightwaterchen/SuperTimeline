use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};
use std::f64::consts::PI;

#[derive(Clone, Debug, PartialEq)]
pub struct DeviceLocation {
    pub latitude: f64,
    pub longitude: f64,
    pub region_label: String,
}

impl DeviceLocation {
    pub fn fallback(region_code: Option<&str>, utc_offset_minutes: i32) -> Self {
        let region = region_code.and_then(|code| {
            REGIONS
                .iter()
                .find(|region| region.0.eq_ignore_ascii_case(code))
        });
        let (label, latitude, longitude) = match region {
            Some((_, label, latitude, longitude)) => (*label, *latitude, *longitude),
            None => match utc_offset_minutes / 60 {
                8 => ("本机地区", 22.3193, 114.1694),
                9 => ("本机地区", 35.6762, 139.6503),
                0 => ("本机地区", 51.5072, -0.1276),
                hours => ("本机地区", 0.0, f64::from(hours) * 15.0),
            },
        };
        Self {
            latitude,
            longitude,
            region_label: label.to_owned(),
        }
    }

    pub fn with_coordinates(&self, latitude: f64, longitude: f64) -> Self {
        if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
            return self.clone();
        }
        let label = if (22.13..=22.58).contains(&latitude) && (113.80..=114.52).contains(&longitude)
        {
            "香港"
        } else if (22.06..=22.23).contains(&latitude) && (113.52..=113.60).contains(&longitude) {
            "澳门"
        } else {
            &self.region_label
        };
        Self {
            latitude,
            longitude,
            region_label: label.to_owned(),
        }
    }
}

const REGIONS: [(&str, &str, f64, f64); 11] = [
    ("CN", "中国", 31.2304, 121.4737),
    ("HK", "香港", 22.3193, 114.1694),
    ("MO", "澳门", 22.1987, 113.5439),
    ("TW", "台湾", 25.0330, 121.5654),
    ("JP", "日本", 35.6762, 139.6503),
    ("KR", "韩国", 37.5665, 126.9780),
    ("SG", "新加坡", 1.3521, 103.8198),
    ("GB", "英国", 51.5072, -0.1276),
    ("US", "美国", 38.9072, -77.0369),
    ("CA", "加拿大", 45.4215, -75.6972),
    ("AU", "澳大利亚", -33.8688, 151.2093),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SolarTimes {
    pub sunrise: NaiveDateTime,
    pub sunset: NaiveDateTime,
}

impl SolarTimes {
    pub fn calculate(date: NaiveDate, utc_offset_minutes: i32, location: &DeviceLocation) -> Self {
        let sunrise =
            solar_event_minutes(date, utc_offset_minutes, location, true).unwrap_or(6 * 60);
        let sunset =
            solar_event_minutes(date, utc_offset_minutes, location, false).unwrap_or(18 * 60);
        Self {
            sunrise: at_minutes(date, sunrise),
            sunset: at_minutes(date, sunset),
        }
    }

    pub fn is_daylight_at(&self, time: NaiveDateTime) -> bool {
        time >= self.sunrise && time < self.sunset
    }
}

fn solar_event_minutes(
    date: NaiveDate,
    utc_offset_minutes: i32,
    location: &DeviceLocation,
    sunrise: bool,
) -> Option<i64> {
    let longitude_hour = location.longitude / 15.0;
    let nominal_hour = if sunrise { 6.0 } else { 18.0 };
    let approximate_time = f64::from(date.ordinal()) + (nominal_hour - longitude_hour) / 24.0;
    let mean_anomaly = 0.9856 * approximate_time - 3.289;
    let true_longitude = (mean_anomaly
        + 1.916 * mean_anomaly.to_radians().sin()
        + 0.020 * (2.0 * mean_anomaly).to_radians().sin()
        + 282.634)
        .rem_euclid(360.0);

    let ascension = (0.91764 * true_longitude.to_radians().tan())
        .atan()
        .to_degrees()
        .rem_euclid(360.0);
    let longitude_quadrant = (true_longitude / 90.0).floor() * 90.0;
    let ascension_quadrant = (ascension / 90.0).floor() * 90.0;
    let ascension_hours = (ascension + longitude_quadrant - ascension_quadrant) / 15.0;
    let sin_declination = 0.39782 * true_longitude.to_radians().sin();
    let cos_declination = sin_declination.asin().cos();
    let latitude = location.latitude.to_radians();
    let cosine_hour = (90.833_f64.to_radians().cos() - sin_declination * latitude.sin())
        / (cos_declination * latitude.cos());
    if !(-1.0..=1.0).contains(&cosine_hour) {
        return None;
    }

    let base_hour_angle = cosine_hour.acos().to_degrees();
    let hour_angle = if sunrise {
        360.0 - base_hour_angle
    } else {
        base_hour_angle
    };
    let local_mean_time = hour_angle / 15.0 + ascension_hours - 0.06571 * approximate_time - 6.622;
    let utc_hours = (local_mean_time - longitude_hour).rem_euclid(24.0);
    Some(((utc_hours * 60.0).round() as i64 + i64::from(utc_offset_minutes)).rem_euclid(1440))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LunarTimes {
    pub moonrise: NaiveDateTime,
    pub moonset: NaiveDateTime,
    pub phase: f64,
}

impl LunarTimes {
    pub fn calculate(
        local_time: NaiveDateTime,
        utc_offset_minutes: i32,
        location: &DeviceLocation,
        solar_times: SolarTimes,
    ) -> Self {
        const SYNODIC_MONTH_DAYS: f64 = 29.530588853;
        // 2000-01-06 18:14 UTC, the reference lunation used by the Flutter clock.
        let epoch = NaiveDate::from_ymd_opt(2000, 1, 6)
            .and_then(|date| date.and_hms_opt(18, 14, 0))
            .unwrap();
        let utc_time = local_time - Duration::minutes(i64::from(utc_offset_minutes));
        let days = (utc_time - epoch).num_milliseconds() as f64 / 86_400_000.0;
        let phase = (days / SYNODIC_MONTH_DAYS).rem_euclid(1.0);

        let date = local_time.date();
        let (observed_rise, observed_set) = lunar_events(date, utc_offset_minutes, location);
        let (estimated_rise, estimated_set) = estimated_lunar_minutes(phase, solar_times);
        Self {
            moonrise: observed_rise.unwrap_or_else(|| at_minutes(date, estimated_rise)),
            moonset: observed_set.unwrap_or_else(|| at_minutes(date, estimated_set)),
            phase,
        }
    }

    pub fn is_above_horizon_at(&self, time: NaiveDateTime) -> bool {
        let current = minutes_of_day(time);
        let rise = minutes_of_day(self.moonrise);
        let set = minutes_of_day(self.moonset);
        if rise <= set {
            current >= rise && current < set
        } else {
            current >= rise || current < set
        }
    }
}

pub fn lunar_illumination(phase: f64) -> f64 {
    (1.0 - (phase * 2.0 * PI).cos()) / 2.0
}

fn estimated_lunar_minutes(phase: f64, solar: SolarTimes) -> (i64, i64) {
    let sunrise = f64::from(minutes_of_day(solar.sunrise));
    let sunset = f64::from(minutes_of_day(solar.sunset));
    let solar_noon = (sunrise + sunset) / 2.0;
    let local_midnight = sunset + (1440.0 - sunset + sunrise) / 2.0;
    let phase_anchors = [
        sunrise,
        solar_noon,
        sunset,
        local_midnight,
        sunrise + 1440.0,
    ];
    let phase_position = phase * 4.0;
    let phase_index = (phase_position.floor() as usize).min(3);
    let phase_progress = phase_position - phase_index as f64;
    let rise = phase_anchors[phase_index]
        + (phase_anchors[phase_index + 1] - phase_anchors[phase_index]) * phase_progress;
    let rise = (rise.round() as i64).rem_euclid(1440);
    (rise, (rise + 720).rem_euclid(1440))
}

fn lunar_events(
    date: NaiveDate,
    utc_offset_minutes: i32,
    location: &DeviceLocation,
) -> (Option<NaiveDateTime>, Option<NaiveDateTime>) {
    let midnight = at_minutes(date, 0);
    let utc_offset = Duration::minutes(i64::from(utc_offset_minutes));
    let utc_midnight = midnight - utc_offset;
    let horizon_correction = 0.133_f64.to_radians();
    let altitude =
        |hours| moon_altitude(utc_midnight + Duration::hours(hours), location) - horizon_correction;
    let mut previous_altitude = altitude(0);
    let (mut rise, mut set) = (None, None);

    for hour in (1..=24).step_by(2) {
        let midpoint = altitude(hour);
        let next_altitude = altitude(hour + 1);
        let a = (previous_altitude + next_altitude) / 2.0 - midpoint;
        let b = (next_altitude - previous_altitude) / 2.0;
        let discriminant = b * b - 4.0 * a * midpoint;
        if a.abs() >= 1e-12 && discriminant >= 0.0 {
            let extremum = -b / (2.0 * a);
            let extremum_altitude = (a * extremum + b) * extremum + midpoint;
            let root_offset = discriminant.sqrt() / (2.0 * a.abs());
            let first = extremum - root_offset;
            let second = extremum + root_offset;
            let first_inside = first.abs() <= 1.0;
            let second_inside = second.abs() <= 1.0;
            let hour = hour as f64;
            if first_inside && second_inside {
                let (rise_root, set_root) = if extremum_altitude < 0.0 {
                    (second, first)
                } else {
                    (first, second)
                };
                rise = Some(hour + rise_root);
                set = Some(hour + set_root);
            } else if first_inside || second_inside {
                let root = if first_inside { first } else { second };
                if previous_altitude < 0.0 {
                    rise = Some(hour + root);
                } else {
                    set = Some(hour + root);
                }
            }
        }
        if rise.is_some() && set.is_some() {
            break;
        }
        previous_altitude = next_altitude;
    }

    let at_hour = |hour: f64| {
        midnight.checked_add_signed(Duration::milliseconds((hour * 3_600_000.0).round() as i64))
    };
    (rise.and_then(at_hour), set.and_then(at_hour))
}

fn moon_altitude(utc_time: NaiveDateTime, location: &DeviceLocation) -> f64 {
    let earth_obliquity = 23.4397_f64.to_radians();
    let julian_date =
        utc_time.and_utc().timestamp_millis() as f64 / 86_400_000.0 - 0.5 + 2_440_588.0;
    let days = julian_date - 2_451_545.0;
    let mean_longitude = (218.316 + 13.176396 * days).to_radians();
    let mean_anomaly = (134.963 + 13.064993 * days).to_radians();
    let mean_distance = (93.272 + 13.229350 * days).to_radians();
    let ecliptic_longitude = mean_longitude + 6.289_f64.to_radians() * mean_anomaly.sin();
    let ecliptic_latitude = 5.128_f64.to_radians() * mean_distance.sin();
    let right_ascension = (ecliptic_longitude.sin() * earth_obliquity.cos()
        - ecliptic_latitude.tan() * earth_obliquity.sin())
    .atan2(ecliptic_longitude.cos());
    let declination = (ecliptic_latitude.sin() * earth_obliquity.cos()
        + ecliptic_latitude.cos() * earth_obliquity.sin() * ecliptic_longitude.sin())
    .asin();
    let local_hour_angle = (280.16 + 360.9856235 * days).to_radians()
        + location.longitude.to_radians()
        - right_ascension;
    let latitude = location.latitude.to_radians();
    let altitude = (latitude.sin() * declination.sin()
        + latitude.cos() * declination.cos() * local_hour_angle.cos())
    .asin();
    let non_negative = altitude.max(0.0);
    altitude + 0.0002967 / (non_negative + 0.00312536 / (non_negative + 0.08901179)).tan()
}

fn at_minutes(date: NaiveDate, minutes: i64) -> NaiveDateTime {
    let minutes = minutes.rem_euclid(1440) as u32;
    date.and_hms_opt(minutes / 60, minutes % 60, 0).unwrap()
}

fn minutes_of_day(time: NaiveDateTime) -> u32 {
    time.hour() * 60 + time.minute()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hong_kong_july_reference_uses_a_fixed_offset_and_local_coordinates() {
        // test/solar_clock_test.dart uses the same reference date and ranges.
        let date = NaiveDate::from_ymd_opt(2026, 7, 30).unwrap();
        let location = DeviceLocation::fallback(Some("HK"), 8 * 60);
        let solar = SolarTimes::calculate(date, 8 * 60, &location);
        assert!((5..=6).contains(&solar.sunrise.hour()));
        assert!((18..=19).contains(&solar.sunset.hour()));
        assert!(solar.is_daylight_at(at_minutes(date, 12 * 60)));
        assert!(!solar.is_daylight_at(at_minutes(date, 23 * 60)));

        let lunar = LunarTimes::calculate(at_minutes(date, 0), 8 * 60, &location, solar);
        assert!((19 * 60 + 25..=19 * 60 + 55).contains(&minutes_of_day(lunar.moonrise)));
        assert!((6 * 60..=6 * 60 + 30).contains(&minutes_of_day(lunar.moonset)));
        assert!(lunar.is_above_horizon_at(at_minutes(date, 30)));
        assert!(!lunar.is_above_horizon_at(at_minutes(date, 12 * 60)));
        assert!((0.0..1.0).contains(&lunar.phase));
    }

    #[test]
    fn fallback_location_and_lunar_illumination_preserve_the_flutter_rules() {
        let local = DeviceLocation::fallback(None, 8 * 60);
        assert_eq!(local.latitude, 22.3193);
        assert_eq!(local.region_label, "本机地区");
        assert_eq!(local.with_coordinates(22.17, 113.55).region_label, "澳门");
        assert_eq!(local.with_coordinates(f64::NAN, 113.55), local);
        for (phase, expected) in [(0.0, 0.0), (0.25, 0.5), (0.5, 1.0), (0.75, 0.5), (1.0, 0.0)] {
            assert!((lunar_illumination(phase) - expected).abs() < 1e-10);
        }
    }
}
