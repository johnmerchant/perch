use cxx_qt_lib::{DateFormat, QDateTime, QString};
use time::{Date, Month, Time};

type YearMonthDay = (i32, u32, u32);
type HourMinuteSecond = (u32, u32, u32);

pub fn time_of_day(text: &str) -> Option<HourMinuteSecond> {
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
    if parts.next().is_some() {
        return None;
    }
    Time::from_hms(
        u8::try_from(time.0).ok()?,
        u8::try_from(time.1).ok()?,
        u8::try_from(time.2).ok()?,
    )
    .ok()?;
    Some(time)
}

fn date_from((year, month, day): YearMonthDay) -> Option<Date> {
    let month = u8::try_from(month)
        .ok()
        .and_then(|m| Month::try_from(m).ok())?;
    Date::from_calendar_date(year, month, u8::try_from(day).ok()?).ok()
}

pub fn date(text: &str) -> Option<YearMonthDay> {
    let mut parts = text.trim().split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1970..=9999).contains(&year) {
        return None;
    }
    date_from((year, month, day))?;
    Some((year, month, day))
}

pub fn next_day(day: YearMonthDay) -> Option<YearMonthDay> {
    let next = date_from(day)?.next_day()?;
    Some((
        next.year(),
        u32::from(u8::from(next.month())),
        u32::from(next.day()),
    ))
}

fn local_iso((year, month, day): YearMonthDay, (hour, min, sec): HourMinuteSecond) -> String {
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}")
}

pub fn period(day: &str, from: &str, to: &str) -> Option<(String, String)> {
    let day = date(day)?;
    let (from, to) = (time_of_day(from)?, time_of_day(to)?);
    let end_day = if to <= from { next_day(day)? } else { day };
    Some((local_iso(day, from), local_iso(end_day, to)))
}

pub fn local_secs(iso: &str) -> f64 {
    QDateTime::from_string(&QString::from(iso), DateFormat::ISODate)
        .filter(QDateTime::is_valid)
        .map_or(f64::NAN, |d| {
            crate::frigate::secs_f64(d.to_secs_since_epoch())
        })
}

pub fn local_period(day: &str, from: &str, to: &str) -> (f64, f64) {
    period(day, from, to).map_or((f64::NAN, f64::NAN), |(a, b)| {
        (local_secs(&a), local_secs(&b))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_of_day_may_have_seconds() {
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
    fn only_real_days_are_dates() {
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
    fn an_end_at_or_before_the_start_is_on_the_next_day() {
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

    #[test]
    fn what_is_no_time_is_nan_in_unix_seconds() {
        assert!(local_secs("nonsense").is_nan());
        let (start, end) = local_period("2026-12-20", "nine", "10:00");
        assert!(start.is_nan() && end.is_nan());
    }
}
