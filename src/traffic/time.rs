//! Dates of reports. An instant is a number of milliseconds since 1970 in UTC. A "local" number is an instant plus
//! the reader's offset, so that its UTC calendar fields show the reader's clock.

use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::tz::Offset;
use serde::{Serialize, Serializer};

pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

pub fn civil(ms: i64) -> DateTime {
    Offset::UTC.to_datetime(Timestamp::from_millisecond(ms).expect("a date between the years 1 and 9999"))
}

/// `2026-12-20T12:00:00.000Z`
pub fn iso(ms: i64) -> String {
    let at = civil(ms);

    format!("{}T{:02}:{:02}:{:02}.{:03}Z", at.date(), at.hour(), at.minute(), at.second(), at.millisecond())
}

/// `2026-12-20 12:00:00`, as SQLite writes it, so stored rows compare as text.
pub fn sql_time(ms: i64) -> String {
    let at = civil(ms);

    format!("{} {:02}:{:02}:{:02}", at.date(), at.hour(), at.minute(), at.second())
}

/// `2026-12-20`
pub fn day(ms: i64) -> String {
    civil(ms).date().to_string()
}

/// The first moment of a month. `month` counts from 0 and may be outside of the year.
fn month_start(year: i64, month: i64) -> i64 {
    let first = Date::constant((year + month.div_euclid(12)) as i16, (month.rem_euclid(12) + 1) as i8, 1);

    date_start(first)
}

fn date_start(date: Date) -> i64 {
    date.duration_since(Date::constant(1970, 1, 1)).as_secs() * 1000
}

/// The start of a `YYYY-MM-DD` day from 1970 on.
fn parse_day(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    let shape = bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        });

    if !shape || text < "1970-01-01" {
        return None;
    }

    Date::new(text[..4].parse().ok()?, text[5..7].parse().ok()?, text[8..].parse().ok()?).ok().map(date_start)
}

/// An instant exactly as `iso` writes it.
pub fn parse_iso(text: &str) -> Option<i64> {
    let ms = text.parse::<Timestamp>().ok()?.as_millisecond();

    (iso(ms) == text).then_some(ms)
}

pub fn next_second(ms: i64) -> i64 {
    (ms.div_euclid(1000) + 1) * 1000
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Period {
    Hours24,
    #[default]
    Days7,
    Days30,
    Days90,
    Months12,
    All,
    Custom,
}

impl Period {
    /// Missing means 7 days, and `1d` is an older name of `24h`.
    pub fn parse(raw: Option<&str>) -> Option<Period> {
        Some(match raw.unwrap_or_default() {
            "24h" | "1d" => Period::Hours24,
            "" | "7d" => Period::Days7,
            "30d" => Period::Days30,
            "90d" => Period::Days90,
            "12mo" => Period::Months12,
            "all" => Period::All,
            "custom" => Period::Custom,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Period::Hours24 => "24h",
            Period::Days7 => "7d",
            Period::Days30 => "30d",
            Period::Days90 => "90d",
            Period::Months12 => "12mo",
            Period::All => "all",
            Period::Custom => "custom",
        }
    }

    fn days(self) -> i64 {
        match self {
            Period::Days30 => 30,
            Period::Days90 => 90,
            _ => 7,
        }
    }

    /// How many whole periods fit between 1970 and now.
    pub fn max_back(self, now: i64, offset: i64) -> i64 {
        let local = now + offset * MINUTE;
        let periods = match self {
            Period::All | Period::Custom => return 0,
            Period::Months12 => {
                let at = civil(local);

                ((at.year() as i64 - 1970) * 12 + at.month() as i64) / 12
            }
            Period::Hours24 => (local.div_euclid(HOUR) + 1) / 24,
            _ => (local.div_euclid(DAY) + 1) / self.days(),
        };

        (periods - 1).max(0)
    }
}

impl Serialize for Period {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

/// The first and the last day of a custom report, as local numbers.
#[derive(Debug, Clone, Copy)]
pub struct Dates {
    pub from: i64,
    pub to: i64,
}

impl Dates {
    pub fn parse(from: &str, to: &str, now: i64, offset: i64) -> Result<Dates, &'static str> {
        let (Some(from), Some(to)) = (parse_day(from), parse_day(to)) else {
            return Err("Choose valid start and end dates.");
        };

        if from > to {
            return Err("The end date must be on or after the start date.");
        }

        if to > now + offset * MINUTE {
            return Err("Choose an end date no later than today.");
        }

        if to - from >= 366 * DAY {
            return Err("Choose a range of up to 366 days.");
        }

        Ok(Dates { from, to })
    }
}

/// Minutes ahead of UTC. Missing means 0.
pub fn parse_offset(raw: Option<&str>) -> Option<i64> {
    let raw = raw.unwrap_or_default();

    if raw.is_empty() {
        return Some(0);
    }

    let digits = raw.strip_prefix('-').unwrap_or(raw);

    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    raw.parse().ok().filter(|minutes| (-720..=840).contains(minutes))
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Granularity {
    Hour,
    #[default]
    Day,
    Month,
}

impl Granularity {
    /// How SQLite writes `label`.
    pub fn sql_format(self) -> &'static str {
        match self {
            Granularity::Hour => "%Y-%m-%d %H:00",
            Granularity::Day => "%Y-%m-%d",
            Granularity::Month => "%Y-%m",
        }
    }

    pub fn label(self, local: i64) -> String {
        let at = civil(local);

        match self {
            Granularity::Hour => format!("{} {:02}:00", at.date(), at.hour()),
            Granularity::Day => at.date().to_string(),
            Granularity::Month => format!("{:04}-{:02}", at.year(), at.month()),
        }
    }

    fn next(self, local: i64) -> i64 {
        match self {
            Granularity::Hour => local + HOUR,
            Granularity::Day => local + DAY,
            Granularity::Month => {
                let at = civil(local);

                month_start(at.year() as i64, at.month() as i64)
            }
        }
    }
}

/// The time of a report in whole buckets of the reader's clock, and the same length just before it.
#[derive(Debug)]
pub struct Window {
    pub granularity: Granularity,
    pub from: i64,
    pub end: i64,
    pub previous_from: i64,
    pub previous_end: i64,
    /// The exclusive ends for SQL: they include the second of now, but nothing after it.
    pub current_limit: i64,
    pub previous_limit: i64,
    /// The local start of each bucket.
    pub buckets: Vec<i64>,
    pub previous_buckets: Vec<i64>,
    offset: i64,
}

impl Window {
    /// `dates` is needed for a custom period, and only used there.
    pub fn new(period: Period, now: i64, offset: i64, dates: Option<Dates>, back: i64) -> Window {
        let offset = offset * MINUTE;
        let local = now + offset;
        let at = civil(local);
        let (year, month) = (at.year() as i64, at.month() as i64 - 1);
        let today = local.div_euclid(DAY) * DAY;
        let next_hour = (local.div_euclid(HOUR) + 1) * HOUR;
        let (granularity, from, end, previous_from) = match (period, dates) {
            (Period::Custom, Some(Dates { from, to })) => {
                let end = to + DAY;
                let previous_from = from - (end - from);

                if from == to {
                    let end = if end > local { next_hour } else { end };

                    (Granularity::Hour, from, end, previous_from)
                } else {
                    (Granularity::Day, from, end, previous_from)
                }
            }
            (Period::All, _) => (Granularity::Month, offset, local, offset),
            (Period::Hours24, _) => {
                let end = next_hour - back * DAY;

                (Granularity::Hour, end - DAY, end, end - 2 * DAY)
            }
            (Period::Months12, _) => {
                let start = |month| month_start(year - back, month);

                (Granularity::Month, start(month - 11), start(month + 1), start(month - 23))
            }
            _ => {
                let length = period.days() * DAY;
                let end = today + DAY - back * length;

                (Granularity::Day, end - length, end, end - 2 * length)
            }
        };
        let starts = |from: i64, end: i64| {
            std::iter::successors(Some(from), |start| Some(granularity.next(*start)))
                .take_while(move |start| *start < end)
        };
        let mut buckets: Vec<i64> = starts(from, end).collect();

        // The first moment of a month has no time in that month yet.
        if period == Period::All && buckets.last().is_none_or(|start| civil(*start).month() != at.month()) {
            buckets.push(month_start(year, month));
        }

        let running = local < end;
        let previous_end = match period {
            _ if !running => from,
            // The same calendar day and time. In a year without February 29, that is March 1.
            Period::Months12 => (month_start(year - 1, month) + (at.day() as i64 - 1) * DAY + local - today).min(from),
            _ => previous_from + local - from,
        };

        Window {
            granularity,
            from: from - offset,
            end: end - offset,
            previous_from: previous_from - offset,
            previous_end: previous_end - offset,
            current_limit: if running || period == Period::All { next_second(now) } else { end - offset },
            previous_limit: if previous_end < from { next_second(previous_end - offset) } else { from - offset },
            previous_buckets: starts(previous_from, from).take(buckets.len()).collect(),
            buckets,
            offset,
        }
    }

    /// The part of the window that a bucket of the chart covers.
    pub fn bucket(&self, label: &str) -> Option<(i64, i64)> {
        let index = self.buckets.iter().position(|start| self.granularity.label(*start) == label)?;
        let end = self.buckets.get(index + 1).map_or(self.current_limit, |next| next - self.offset);

        Some((self.buckets[index] - self.offset, end.min(self.current_limit)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> i64 {
        text.parse::<Timestamp>().unwrap().as_millisecond()
    }

    fn labels(window: &Window, starts: &[i64]) -> Vec<String> {
        starts.iter().map(|start| window.granularity.label(*start)).collect()
    }

    fn dates(from: &str, to: &str) -> Option<Dates> {
        Some(Dates { from: parse_day(from).unwrap(), to: parse_day(to).unwrap() })
    }

    #[test]
    fn offsets_are_whole_minutes_within_the_world() {
        for (raw, minutes) in [("", 0), ("420", 420), ("-720", -720), ("840", 840), ("-0", 0)] {
            assert_eq!(parse_offset(Some(raw)), Some(minutes), "{raw}");
        }

        for raw in ["841", "-721", "1.5", "abc", "4 20", "+420", "1e2", "0x10", "-"] {
            assert_eq!(parse_offset(Some(raw)), None, "{raw}");
        }
    }

    #[test]
    fn seven_days_end_at_the_next_local_midnight() {
        let window = Window::new(Period::Days7, at("2026-12-20T22:00:00Z"), 420, None, 0);

        assert_eq!(iso(window.end), "2026-12-21T17:00:00.000Z");
        assert_eq!(iso(window.from), "2026-12-14T17:00:00.000Z");
        assert_eq!(iso(window.previous_from), "2026-12-07T17:00:00.000Z");
        assert_eq!(labels(&window, &window.buckets)[0], "2026-12-15");
        assert_eq!(labels(&window, &window.buckets)[6], "2026-12-21");
        assert_eq!(labels(&window, &window.previous_buckets)[6], "2026-12-14");
    }

    #[test]
    fn hours_and_months_follow_the_local_clock() {
        let hours = Window::new(Period::Hours24, at("2026-12-20T22:00:00Z"), 330, None, 0);

        assert_eq!((hours.buckets.len(), hours.previous_buckets.len()), (24, 24));
        assert_eq!(labels(&hours, &hours.buckets)[23], "2026-12-21 03:00");
        assert_eq!(iso(hours.end), "2026-12-20T22:30:00.000Z");
        assert_eq!(labels(&hours, &hours.previous_buckets)[23], "2026-12-20 03:00");

        let months = Window::new(Period::Months12, at("2026-12-31T20:00:00Z"), 420, None, 0);

        assert_eq!((months.buckets.len(), months.previous_buckets.len()), (12, 12));
        assert_eq!(labels(&months, &months.buckets)[11], "2027-01");
        assert_eq!(labels(&months, &months.previous_buckets)[11], "2026-01");
    }

    #[test]
    fn all_time_starts_in_1970_and_includes_a_month_that_just_began() {
        let now = at("2026-12-20T22:00:00Z");
        let window = Window::new(Period::All, now, 420, None, 0);

        assert_eq!((window.from, window.end, window.previous_from), (0, now, 0));
        assert_eq!(labels(&window, &window.buckets).last().unwrap(), "2026-12");
        assert!(window.previous_buckets.is_empty());

        let new_year = Window::new(Period::All, at("2027-01-01T00:00:00Z"), 0, None, 0);

        assert_eq!(labels(&new_year, &new_year.buckets).last().unwrap(), "2027-01");
    }

    #[test]
    fn a_running_period_is_compared_up_to_the_same_time() {
        let now = at("2024-02-29T10:28:33Z");
        let previous_end = |period, offset| iso(Window::new(period, now, offset, None, 0).previous_end);

        assert_eq!(previous_end(Period::Months12, 330), "2023-02-28T18:30:00.000Z");
        assert_eq!(previous_end(Period::Days7, 330), "2024-02-22T10:28:33.000Z");
        assert_eq!(previous_end(Period::Hours24, -180), "2024-02-28T10:28:33.000Z");

        for period in [Period::Hours24, Period::Days7, Period::Days90, Period::Months12] {
            let stepped = Window::new(period, now, -360, None, 1);

            assert_eq!(stepped.previous_end, stepped.from);
            assert_eq!(stepped.end, Window::new(period, now, -360, None, 0).from);
        }
    }

    #[test]
    fn custom_dates_include_both_ends_and_one_day_shows_hours() {
        let now = at("2026-03-02T19:37:00Z");
        let window = Window::new(Period::Custom, now, 330, dates("2024-02-29", "2024-03-01"), 0);

        assert_eq!(iso(window.from), "2024-02-28T18:30:00.000Z");
        assert_eq!(iso(window.end), "2024-03-01T18:30:00.000Z");
        assert_eq!(labels(&window, &window.previous_buckets), ["2024-02-27", "2024-02-28"]);

        let past = Window::new(Period::Custom, now, -300, dates("2026-03-01", "2026-03-01"), 0);

        assert_eq!((past.granularity, past.buckets.len()), (Granularity::Hour, 24));

        let today = Window::new(Period::Custom, now, 330, dates("2026-03-03", "2026-03-03"), 0);

        assert_eq!(labels(&today, &today.buckets), ["2026-03-03 00:00", "2026-03-03 01:00"]);
        assert_eq!(labels(&today, &today.previous_buckets)[0], "2026-03-02 00:00");
    }

    #[test]
    fn a_bucket_covers_its_part_of_the_window() {
        let now = at("2026-03-12T00:00:00Z");
        let window = Window::new(Period::All, now, -300, None, 0);

        assert_eq!(window.bucket("2026-02"), Some((at("2026-02-01T05:00:00Z"), at("2026-03-01T05:00:00Z"))));
        assert_eq!(window.bucket("2026-03").unwrap().1, now + 1000);
        assert_eq!(window.bucket("1969-12").unwrap().0, 0);
        assert_eq!(window.bucket("2026-04"), None);
    }
}
