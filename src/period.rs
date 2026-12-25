//! A stretch of time typed as a day and two times of day ("2026-12-20",
//! "21:00", "06:30"), as the export and motion search forms take it. An end
//! at or before the start is on the next day. Local time is Qt's: these give
//! ISO texts for `QDateTime` to read.

use cxx_qt_lib::{DateFormat, QDateTime, QString};

/// "9:05", "09:05" or "09:05:30" as (hours, minutes, seconds).
pub fn time_of_day(text: &str) -> Option<(u32, u32, u32)> {
    let mut parts = text.trim().split(':');
    let mut next = |max: u32, needed: bool| -> Option<u32> {
        match parts.next() {
            None if !needed => Some(0),
            None => None,
            Some(p) if p.is_empty() || p.len() > 2 || !p.bytes().all(|b| b.is_ascii_digit()) => {
                None
            }
            Some(p) => p.parse().ok().filter(|v| *v <= max),
        }
    };
    let time = (next(23, true)?, next(59, true)?, next(59, false)?);
    parts.next().is_none().then_some(time)
}

/// "2026-12-20" as (year, month, day), if it is a real day.
pub fn date(text: &str) -> Option<(i32, u32, u32)> {
    let mut parts = text.trim().split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1970..=9999).contains(&year) {
        return None;
    }
    ((1..=12).contains(&month) && (1..=days_in(year, month)).contains(&day))
        .then_some((year, month, day))
}

fn days_in(year: i32, month: u32) -> u32 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

pub fn next_day((y, m, d): (i32, u32, u32)) -> (i32, u32, u32) {
    if d < days_in(y, m) {
        (y, m, d + 1)
    } else if m < 12 {
        (y, m + 1, 1)
    } else {
        (y + 1, 1, 1)
    }
}

fn iso((year, month, day): (i32, u32, u32), (hour, min, sec): (u32, u32, u32)) -> String {
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}")
}

/// The period's start and end as local ISO date-times; the end rolls to the
/// next day when it is not after the start.
pub fn period(day: &str, from: &str, to: &str) -> Option<(String, String)> {
    let day = date(day)?;
    let (from, to) = (time_of_day(from)?, time_of_day(to)?);
    let end_day = if to <= from { next_day(day) } else { day };
    Some((iso(day, from), iso(end_day, to)))
}

/// A local ISO date-time in Unix seconds; NaN if it isn't one.
pub fn local_secs(iso: &str) -> f64 {
    QDateTime::from_string(&QString::from(iso), DateFormat::ISODate)
        .filter(QDateTime::is_valid)
        .map_or(f64::NAN, |d| {
            crate::frigate::secs_f64(d.to_secs_since_epoch())
        })
}

/// `period` in Unix seconds, or NaNs.
pub fn local_period(day: &str, from: &str, to: &str) -> (f64, f64) {
    period(day, from, to).map_or((f64::NAN, f64::NAN), |(a, b)| {
        (local_secs(&a), local_secs(&b))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_of_day() {
        assert_eq!(time_of_day("9:05"), Some((9, 5, 0)));
        assert_eq!(time_of_day(" 09:05:30 "), Some((9, 5, 30)));
        assert_eq!(time_of_day("23:59:59"), Some((23, 59, 59)));
        for bad in [
            "", "9", "24:00", "12:60", "1:2:3:4", "a:00", "-1:00", "123:00", "12::",
        ] {
            assert_eq!(time_of_day(bad), None, "{bad}");
        }
    }

    #[test]
    fn dates() {
        assert_eq!(date("2026-12-20"), Some((2026, 12, 20)));
        assert_eq!(date("2024-02-29"), Some((2024, 2, 29)));
        for bad in [
            "2026-02-29",
            "1900-02-29",
            "2026-13-01",
            "2026-04-31",
            "2026-12",
            "x",
            "",
        ] {
            assert_eq!(date(bad), None, "{bad}");
        }
    }

    #[test]
    fn periods_roll_over_midnight() {
        assert_eq!(
            period("2026-12-20", "9:00", "10:30"),
            Some(("2026-12-20T09:00:00".into(), "2026-12-20T10:30:00".into()))
        );
        assert_eq!(
            period("2026-12-31", "22:00", "02:00"),
            Some(("2026-12-31T22:00:00".into(), "2027-01-01T02:00:00".into()))
        );
        assert_eq!(
            period("2026-02-28", "10:00", "10:00"),
            Some(("2026-02-28T10:00:00".into(), "2026-03-01T10:00:00".into()))
        );
        assert_eq!(period("2026-12-20", "nine", "10:00"), None);
    }
}
