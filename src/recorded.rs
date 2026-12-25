//! What Frigate has recorded: which days, and a camera's day by the hour,
//! from its two recording summaries. Frigate cuts days and hours in the
//! time zone it is asked for, which it wants by name.

use crate::health::number;
use crate::period;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The most days listed, the latest.
const MOST_DAYS: usize = 92;

/// A zone's name in the path of its file, as `/etc/localtime` links to.
fn zone_in(path: &str) -> Option<String> {
    let (_, name) = path.split_once("zoneinfo/")?;
    let name = name
        .strip_prefix("posix/")
        .or_else(|| name.strip_prefix("right/"))
        .unwrap_or(name);
    is_zone(name).then(|| name.to_owned())
}

fn is_zone(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_+-".contains(&b))
}

/// This computer's time zone ("Australia/Adelaide"), or "utc".
pub fn time_zone() -> String {
    let set = std::env::var("TZ").ok().and_then(|tz| {
        let tz = tz.trim_start_matches(':');
        zone_in(tz).or_else(|| (tz.contains('/') && is_zone(tz)).then(|| tz.to_owned()))
    });
    set.or_else(|| zone_in(std::fs::read_link("/etc/localtime").ok()?.to_str()?))
        .or_else(|| {
            let name = std::fs::read_to_string("/etc/timezone").ok()?;
            is_zone(name.trim()).then(|| name.trim().to_owned())
        })
        .unwrap_or_else(|| "utc".to_owned())
}

/// The days from the first recorded to the last, newest first, and whether
/// each has any: {day, start, recorded}. And how many of all of them do.
pub fn days(answer: &Value) -> (Vec<Value>, usize, usize) {
    let mut recorded: Vec<(i32, u32, u32)> = answer
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, any)| any.as_bool() == Some(true))
        .filter_map(|(day, _)| period::date(day))
        .collect();
    recorded.sort_unstable();
    recorded.dedup();
    let (Some(first), Some(last)) = (recorded.first(), recorded.last()) else {
        return (Vec::new(), 0, 0);
    };
    let mut all = Vec::new();
    let mut day = *first;
    // A clock once set wrong can leave a day decades off: not all between.
    while day <= *last && all.len() < 20_000 {
        all.push(day);
        day = period::next_day(day);
    }
    let rows = all
        .iter()
        .rev()
        .take(MOST_DAYS)
        .map(|d| {
            let (year, month, of_month) = *d;
            let name = format!("{year:04}-{month:02}-{of_month:02}");
            json!({
                "start": start_of(&name, 0),
                "recorded": recorded.binary_search(d).is_ok(),
                "day": name,
            })
        })
        .collect();
    (rows, recorded.len(), all.len())
}

/// When an hour of a day starts (Unix seconds), or 0.
fn start_of(day: &str, hour: u32) -> f64 {
    let at = period::local_period(day, &format!("{hour}:00"), "0:00").0;
    if at.is_finite() {
        at
    } else {
        0.0
    }
}

/// What a camera has of a stretch of time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tally {
    /// Recorded.
    pub seconds: f64,
    pub events: f64,
    pub objects: f64,
    pub motion: f64,
}

impl Tally {
    fn add(&mut self, hour: &Value) {
        let of = |key: &str| number(&hour[key]).unwrap_or(0.0).max(0.0);
        self.seconds += of("duration");
        self.events += of("events");
        self.objects += of("objects");
        self.motion += of("motion");
    }
}

/// A day of a camera's summary: all 24 hours, and the day in all.
pub fn hours(answer: &Value, day: &str) -> (Vec<Value>, Tally) {
    let mut by_hour: BTreeMap<u32, Tally> = BTreeMap::new();
    let mut whole = Tally::default();
    let listed = answer.as_array().into_iter().flatten();
    for hour in listed
        .filter(|d| d["day"] == day)
        .filter_map(|d| d["hours"].as_array())
        .flatten()
    {
        // An hour is there twice as the clocks go back.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Saturates.
        if let Some(h) = number(&hour["hour"]).map(|h| h as u32).filter(|h| *h < 24) {
            by_hour.entry(h).or_default().add(hour);
            whole.add(hour);
        }
    }
    let rows = (0..24)
        .map(|h| {
            let t = by_hour.get(&h).copied().unwrap_or_default();
            json!({
                "start": start_of(day, h),
                "fraction": (t.seconds / 3600.0).min(1.0),
                "seconds": t.seconds,
                "events": t.events,
                "objects": t.objects,
                "motion": t.motion,
            })
        })
        .collect();
    (rows, whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_zones_by_name() {
        let zone = |p: &str| zone_in(p);
        assert_eq!(
            zone("../usr/share/zoneinfo/Australia/Adelaide").as_deref(),
            Some("Australia/Adelaide")
        );
        assert_eq!(
            zone("/etc/zoneinfo/posix/Etc/GMT+3").as_deref(),
            Some("Etc/GMT+3")
        );
        assert_eq!(zone("/etc/adjtime"), None);
        assert_eq!(zone("/usr/share/zoneinfo/a&b=c"), None);
        assert!(!time_zone().is_empty());
    }

    #[test]
    fn days_with_the_gaps_between() {
        let (rows, recorded, all) = days(&json!({
            "2026-02-27": true, "2026-03-02": true, "2026-03-01": true, "rubbish": true, "2026-03-05": false,
        }));
        let got: Vec<_> = rows
            .iter()
            .map(|r| (r["day"].as_str().unwrap(), r["recorded"] == true))
            .collect();
        assert_eq!(
            got,
            [
                ("2026-03-02", true),
                ("2026-03-01", true),
                ("2026-02-28", false),
                ("2026-02-27", true)
            ]
        );
        assert_eq!((recorded, all), (3, 4));
        assert_eq!(days(&json!({})), (Vec::new(), 0, 0));
        let (rows, _, all) = days(&json!({"1970-01-01": true, "2026-01-01": true}));
        assert_eq!(rows.len(), MOST_DAYS);
        assert!(all <= 20_000);
    }

    #[test]
    fn a_day_by_the_hour() {
        let answer = json!([
            {"day": "2026-12-24", "events": 9, "hours": [{"hour": "00", "duration": 3600}]},
            {"day": "2026-12-25", "events": 3, "hours": [
                {"hour": "22", "duration": 780, "events": 1, "objects": 4, "motion": 100},
                {"hour": "02", "duration": 3600, "events": 2, "objects": null, "motion": 50},
                {"hour": "02", "duration": 1800, "events": 0, "objects": 1, "motion": 5},
                {"hour": "31", "duration": 5},
            ]},
        ]);
        let (rows, day) = hours(&answer, "2026-12-25");
        assert_eq!(rows.len(), 24);
        assert_eq!(rows[2]["fraction"], 1.0);
        assert_eq!(rows[2]["motion"], 55.0);
        assert_eq!(rows[0]["seconds"], 0.0);
        assert_eq!(
            day,
            Tally {
                seconds: 6180.0,
                events: 3.0,
                objects: 5.0,
                motion: 155.0
            }
        );
        assert_eq!(hours(&json!(null), "2026-12-25").1, Tally::default());
    }
}
