//! Days and weeks on the owner's clock, for the emails.

use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp, ToSpan};

use super::text::short_month;

const SEND_HOUR: i64 = 8;

fn local(at: i64, zone: &TimeZone) -> DateTime {
    zone.to_datetime(Timestamp::from_millisecond(at).expect("a time from the clock"))
}

/// The first moment the clock in the zone shows this time. When the clock skips it, the moment of the change.
fn instant(local: DateTime, zone: &TimeZone) -> i64 {
    zone.to_timestamp(local).expect("a time near the clock").as_millisecond()
}

fn back(from: DateTime, span: Span) -> DateTime {
    from.checked_sub(span).expect("a time near the clock")
}

/// The starts of the days before `end`, newest first. Each day starts at the local time of `end`.
pub fn days_before(end: i64, count: i64, zone: &TimeZone) -> Vec<i64> {
    let end = local(end, zone);

    (1..=count).map(|days| instant(back(end, days.days()), zone)).collect()
}

/// `14:05`
pub fn clock(at: i64, zone: &TimeZone) -> String {
    let at = local(at, zone);

    format!("{:02}:{:02}", at.hour(), at.minute())
}

/// `Jun 1`
pub fn date_label(date: Date) -> String {
    format!("{} {}", short_month(date.month()), date.day())
}

/// `Jun 1, 14:05`
pub fn time_label(at: i64, zone: &TimeZone) -> String {
    format!("{}, {}", date_label(local(at, zone).date()), clock(at, zone))
}

#[derive(Debug, Clone)]
pub struct Week {
    /// The Monday and the Sunday, in the owner's time zone.
    pub first: Date,
    pub last: Date,
    pub previous_from: i64,
    /// The start of each day, and the end of the last one.
    pub days: Vec<i64>,
}

/// The last full week whose email is due: a week is due from the next Monday, 08:00 local time.
pub fn due_week(now: i64, zone: &TimeZone) -> Week {
    let today = back(local(now, zone), SEND_HOUR.hours()).date();
    let monday = today.to_datetime(Time::midnight());
    let monday = back(monday, i64::from(today.weekday().to_monday_zero_offset()).days());
    let start = |days: i64| instant(back(monday, days.days()), zone);

    Week {
        first: back(monday, 7.days()).date(),
        last: back(monday, 1.days()).date(),
        previous_from: start(14),
        days: (0..=7).rev().map(start).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traffic::time::{HOUR, iso};

    fn at(text: &str) -> i64 {
        text.parse::<Timestamp>().unwrap().as_millisecond()
    }

    #[test]
    fn a_week_is_due_from_monday_at_eight() {
        let berlin = TimeZone::get("Europe/Berlin").unwrap();
        let first = |now: &str| due_week(at(now), &berlin).first.to_string();

        assert_eq!(first("2026-06-08T05:59:59Z"), "2026-05-25");
        assert_eq!(first("2026-06-08T06:00:00Z"), "2026-06-01");

        // The clock goes forward on Sunday, March 29.
        let week = due_week(at("2026-03-30T08:00:00Z"), &berlin);

        assert_eq!((week.first.to_string(), week.last.to_string()), ("2026-03-23".into(), "2026-03-29".into()));
        assert_eq!(iso(week.previous_from), "2026-03-15T23:00:00.000Z");
        assert_eq!(iso(week.days[0]), "2026-03-22T23:00:00.000Z");
        assert_eq!(iso(week.days[7]), "2026-03-29T22:00:00.000Z");
        assert_eq!(week.days[7] - week.days[6], 23 * HOUR);
    }

    #[test]
    fn a_day_starts_at_the_change_when_the_clock_skips_midnight() {
        let beirut = TimeZone::get("Asia/Beirut").unwrap();
        let end = at("2026-03-29T21:00:00Z");

        assert_eq!(days_before(end, 1, &beirut), [at("2026-03-28T22:00:00Z")]);
    }

    #[test]
    fn labels() {
        let new_york = TimeZone::get("America/New_York").unwrap();

        assert_eq!(time_label(at("2026-06-10T04:05:00Z"), &new_york), "Jun 10, 00:05");
    }
}
