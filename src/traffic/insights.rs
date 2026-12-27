//! Short notes about what stands out in a report.

use serde::Serialize;

use super::report::{Breakdown, PAGE_LIST_LIMIT, PageRow, PointWithTop, TopPage};
use super::sources::Channel;
use super::text::{fixed, month, number, percent, round, short_month};
use super::time::{Granularity, Period};

const MAX_INSIGHTS: usize = 5;
/// Shares are floats, so "at least" gets a tiny margin: 0.45 - 0.35 must pass 0.10.
const MARGIN: f64 = 1e-9;
const BEST_TIME_HOURS: usize = 3;

#[derive(Debug, Serialize)]
pub struct Insight {
    pub kind: &'static str,
    pub tone: Tone,
    /// A short opener that the page shows in bold. It ends with a period.
    pub lead: String,
    pub text: String,
    /// The slug of a page that the note links to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Good,
    Bad,
    Neutral,
}

fn insight(kind: &'static str, tone: Tone, lead: impl Into<String>, text: String) -> Insight {
    Insight { kind, tone, lead: lead.into(), text, page: None }
}

impl Insight {
    fn about(mut self, page: &str) -> Insight {
        self.page = Some(page.to_string());

        self
    }
}

/// The first notes, the most important ones first. `previous_pages` are the top pages of the period before.
pub fn insights(data: &Breakdown, previous_pages: &[TopPage]) -> Vec<Insight> {
    let rules: [&dyn Fn() -> Option<Insight>; 14] = [
        &|| peak(data),
        &|| new_source(data),
        &|| rising_page(data),
        &|| ai_assistants(data),
        &|| deep_read(data),
        &|| read_to_end(data),
        &|| channel_shift(data),
        &|| fading_page(data, previous_pages),
        &|| device_gap(data),
        &|| channel_gap(data),
        &|| top_page_share(data),
        &|| quick_exits(data),
        &|| early_dropoff(data),
        &|| best_time(data),
    ];

    rules.iter().filter_map(|rule| rule()).take(MAX_INSIGHTS).collect()
}

fn at_least(value: f64, threshold: f64) -> bool {
    value >= threshold - MARGIN
}

fn share(part: i64, whole: i64) -> f64 {
    part as f64 / whole as f64
}

fn times(ratio: f64) -> String {
    format!("{}×", fixed(ratio, 1))
}

fn duration(seconds: f64) -> String {
    match round(seconds) {
        seconds @ ..60 => format!("{seconds}s"),
        seconds => format!("{}m {:02}s", seconds / 60, seconds % 60),
    }
}

/// The first of the largest ones.
fn largest<T>(rows: impl Iterator<Item = T>, value: impl Fn(&T) -> f64) -> Option<T> {
    rows.reduce(|best, row| if value(&row) > value(&best) { row } else { best })
}

/// The name of the period before. All time has none.
fn previous_period(period: Period) -> Option<&'static str> {
    Some(match period {
        Period::All => return None,
        Period::Custom => "previous period",
        Period::Hours24 => "previous 24 hours",
        Period::Days7 => "previous 7 days",
        Period::Days30 => "previous 30 days",
        Period::Days90 => "previous 90 days",
        Period::Months12 => "previous 12 months",
    })
}

fn channel_name(channel: Channel) -> &'static str {
    match channel {
        Channel::Direct => "direct visits",
        Channel::Internal => "internal visits",
        Channel::Search => "search",
        Channel::Social => "social",
        Channel::Ai => "AI assistants",
        Channel::Campaign => "campaigns",
        Channel::Other => "other websites",
    }
}

pub fn median(mut values: Vec<i64>) -> f64 {
    values.sort_unstable();

    let middle = values.len() / 2;

    match values.len() {
        0 => 0.0,
        length if length % 2 == 1 => values[middle] as f64,
        _ => (values[middle - 1] + values[middle]) as f64 / 2.0,
    }
}

/// `label` is one that `Granularity::label` made.
fn bucket_name(label: &str, granularity: Granularity, with_year: bool) -> String {
    match granularity {
        Granularity::Hour => label[11..].to_string(),
        Granularity::Month => {
            let name = month(label[5..7].parse().unwrap_or(1));

            if with_year { format!("{name} {}", &label[..4]) } else { name.to_string() }
        }
        Granularity::Day => {
            let Ok(date) = label.parse::<jiff::civil::Date>() else {
                return label.to_string();
            };
            let weekday =
                ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][date.weekday().to_monday_zero_offset() as usize];

            format!("{weekday}, {} {}", short_month(date.month()), date.day())
        }
    }
}

fn offset_name(minutes: i64) -> String {
    if minutes == 0 {
        return "UTC".to_string();
    }

    let sign = if minutes > 0 { '+' } else { '−' };
    let (hours, rest) = (minutes.abs() / 60, minutes.abs() % 60);
    let fraction = if rest == 0 { String::new() } else { format!(":{rest:02}") };

    format!("UTC{sign}{hours}{fraction}")
}

fn peak(data: &Breakdown) -> Option<Insight> {
    let by_visitors = data.summary.totals.visitors > 0;
    let value = |point: &PointWithTop| if by_visitors { point.point.visitors } else { point.point.views };
    let points = &data.series.points;

    if points.len() < 2 {
        return None;
    }

    let (index, bucket) = largest(points.iter().enumerate(), |(_, point)| value(point) as f64)?;
    let highest = value(bucket);
    let others = points.iter().enumerate().filter(|(other, _)| *other != index).map(|(_, point)| value(point));
    let typical = median(others.collect());
    let base = typical.max(1.0);

    if highest < 10 || (highest as f64) < 2.0 * base {
        return None;
    }

    let unit = match data.series.granularity {
        Granularity::Hour => "hour",
        Granularity::Day => "day",
        Granularity::Month => "month",
    };
    let noun = if by_visitors { "visitors" } else { "views" };
    let mut text = if typical == 0.0 {
        format!("{} {noun}. A typical {unit} had none.", number(highest))
    } else {
        format!("{} {noun}, {} a typical {unit}.", number(highest), times(highest as f64 / base))
    };
    let views = bucket.point.views;
    let page = bucket.top_page.as_ref().filter(|page| page.views > 0);
    let source = bucket
        .top_source
        .as_ref()
        .filter(|source| source.channel != Channel::Direct && views > 0 && at_least(share(source.views, views), 0.3));

    if let Some(page) = page {
        text += &format!(" {} led with {} views.", page.path, number(page.views));
    }

    if let Some(source) = source {
        let of = if page.is_some() { "all views" } else { "the views" };

        text += &format!(" {} sent {} of {of}.", source.name, percent(share(source.views, views)));
    }

    let name = bucket_name(&bucket.point.bucket, data.series.granularity, data.period == Period::All);
    let note = insight("peak", Tone::Good, format!("Busiest {unit}: {name}."), text);

    Some(match page {
        Some(page) => note.about(&page.slug),
        None => note,
    })
}

fn new_source(data: &Breakdown) -> Option<Insight> {
    let before = previous_period(data.period).filter(|_| data.previous.views > 0)?;
    let new = data.referrers.iter().filter(|source| source.previous_views == 0 && source.views >= 5);
    let best = largest(new, |source| source.views as f64)?;
    let text = format!("It sent {} views. It sent none in the {before}.", number(best.views));

    Some(insight("new_source", Tone::Good, format!("New source: {}.", best.name), text))
}

fn rising_page(data: &Breakdown) -> Option<Insight> {
    let before = previous_period(data.period).filter(|_| data.page.is_none() && data.previous.views > 0)?;
    let growth = |page: &&PageRow| page.views - page.previous_views;
    let rising = data.pages.iter().filter(|page| page.views >= 2 * page.previous_views && growth(page) >= 10);
    let best = largest(rising, |page| growth(page) as f64)?;
    let text = if best.previous_views == 0 {
        format!("It had no views in the {before}. It has {} now.", number(best.views))
    } else {
        format!("Views went from {} to {}.", number(best.previous_views), number(best.views))
    };

    Some(insight("rising_page", Tone::Good, format!("Rising: {}.", best.path), text).about(&best.slug))
}

fn ai_assistants(data: &Breakdown) -> Option<Insight> {
    let channel = data.channels.iter().find(|row| row.channel == Channel::Ai && row.views >= 3)?;
    let assistants = data.referrers.iter().filter(|source| source.channel == Channel::Ai);
    let external = data.summary.totals.external_views.max(channel.views);
    let mut text = format!(
        "{} views ({}) came from AI assistants",
        number(channel.views),
        percent(share(channel.views, external))
    );

    match largest(assistants, |source| source.views as f64) {
        Some(top) => text += &format!(", most from {}.", top.name),
        None => text.push('.'),
    }

    if data.period != Period::All && channel.previous_views > 0 && channel.previous_views < channel.views {
        text += &format!(" Up from {}.", number(channel.previous_views));
    }

    Some(insight("ai_assistants", Tone::Good, "AI assistants send readers.", text))
}

fn deep_read(data: &Breakdown) -> Option<Insight> {
    let average = data.summary.totals.avg_engaged_seconds.filter(|_| data.page.is_none())?;
    let threshold = (1.5 * average).max(60.0);
    let read = data
        .pages
        .iter()
        .enumerate()
        .filter(|(_, page)| page.timed_views >= 10)
        .filter_map(|(index, page)| Some((index, page, page.avg_engaged_seconds?)))
        .filter(|(_, _, seconds)| at_least(*seconds, threshold));
    let (index, page, seconds) = largest(read, |(_, _, seconds)| *seconds)?;
    let mut text = format!("Readers stay {} on it, {} your average.", duration(seconds), times(seconds / average));

    if index >= 3 {
        text += &format!(" It is only #{} by views.", index + 1);
    }

    Some(insight("deep_read", Tone::Good, format!("Read closely: {}.", page.path), text).about(&page.slug))
}

/// Pages with enough measured views, and how far their readers scroll.
fn scrolled(data: &Breakdown) -> impl Iterator<Item = (&PageRow, f64)> {
    data.pages.iter().filter(|page| page.scroll_views >= 10).filter_map(|page| Some((page, page.avg_scroll_depth?)))
}

fn scroll_text(page: &PageRow, depth: f64) -> String {
    let depth = percent(depth / 100.0);

    format!("Average depth was {depth} across {} measured page views.", number(page.scroll_views))
}

fn read_to_end(data: &Breakdown) -> Option<Insight> {
    let deep = scrolled(data).filter(|(_, depth)| at_least(*depth, 75.0));
    let (page, depth) = largest(deep, |(_, depth)| *depth)?;
    let lead = format!("Deep scrolling on {}.", page.path);

    Some(insight("read_to_end", Tone::Good, lead, scroll_text(page, depth)).about(&page.slug))
}

fn early_dropoff(data: &Breakdown) -> Option<Insight> {
    let short = scrolled(data).filter(|(_, depth)| *depth < 35.0);
    let (page, depth) = largest(short, |(_, depth)| -depth)?;
    let lead = format!("Short scrolls on {}.", page.path);

    Some(insight("early_dropoff", Tone::Bad, lead, scroll_text(page, depth)).about(&page.slug))
}

fn channel_shift(data: &Breakdown) -> Option<Insight> {
    let (now, before) = (data.summary.totals.external_views, data.previous.external_views);

    if data.period == Period::All || before < 20 || now < 20 {
        return None;
    }

    let shifts = data
        .channels
        .iter()
        .filter(|row| row.channel != Channel::Internal && (row.views >= 10 || row.previous_views >= 10))
        .map(|row| (row.channel, share(row.views, now), share(row.previous_views, before)));
    let (channel, now, before) = largest(shifts, |(_, now, before)| (now - before).abs())?;

    if !at_least((now - before).abs(), 0.1) {
        return None;
    }

    let up = now > before;
    let name = channel_name(channel);
    let more = if up { "More" } else { "Fewer" };
    let lead = match channel {
        Channel::Direct => format!("{more} direct visits."),
        _ => format!("{more} visits from {name}."),
    };
    let text = format!(
        "{}{} brought {} of views, {} from {}.",
        name[..1].to_uppercase(),
        &name[1..],
        percent(now),
        if up { "up" } else { "down" },
        percent(before)
    );

    Some(insight("channel_shift", if up { Tone::Good } else { Tone::Neutral }, lead, text))
}

fn fading_page(data: &Breakdown, previous_pages: &[TopPage]) -> Option<Insight> {
    if data.period == Period::All || data.page.is_some() {
        return None;
    }

    let list_is_complete = data.pages.len() < PAGE_LIST_LIMIT;
    let fading = previous_pages
        .iter()
        .filter_map(|page| match data.pages.iter().find(|row| row.slug == page.slug) {
            Some(row) => Some((page, row.views)),
            // A page that is not in a full list can still have views.
            None => list_is_complete.then_some((page, 0)),
        })
        .filter(|(page, now)| page.views >= 20 && 2 * now <= page.views);
    let (page, now) = largest(fading, |(page, now)| (page.views - now) as f64)?;
    let text = format!("Views fell from {} to {}.", number(page.views), number(now));

    Some(insight("fading_page", Tone::Bad, format!("Fading: {}.", page.path), text).about(&page.slug))
}

fn device_gap(data: &Breakdown) -> Option<Insight> {
    let average =
        |name: &str| data.devices.iter().find(|row| row.name == name && row.timed_views >= 10)?.avg_engaged_seconds;
    let (desktop, mobile) = (average("desktop")?, average("mobile")?);
    let (shorter, longer) = (desktop.min(mobile), desktop.max(mobile));

    if !at_least(longer / shorter, 1.5) {
        return None;
    }

    let (first, second) = if mobile < desktop { ("Mobile", "Desktop") } else { ("Desktop", "Mobile") };
    let text = format!("They stay {} on average. {second} readers stay {}.", duration(shorter), duration(longer));

    Some(insight("device_gap", Tone::Neutral, format!("{first} readers leave sooner."), text))
}

fn channel_gap(data: &Breakdown) -> Option<Insight> {
    let timed = || {
        data.channels
            .iter()
            .filter(|row| !matches!(row.channel, Channel::Internal | Channel::Direct) && row.timed_views >= 10)
            .filter_map(|row| Some((row.channel, row.avg_engaged_seconds?)))
    };
    let (longest, long) = largest(timed(), |(_, seconds)| *seconds)?;
    let (shortest, short) = largest(timed(), |(_, seconds)| -seconds)?;

    if short <= 0.0 || !at_least(long / short, 2.0) {
        return None;
    }

    let text = format!(
        "They stay {}, {} longer than visitors from {} ({}).",
        duration(long),
        times(long / short),
        channel_name(shortest),
        duration(short)
    );

    Some(insight("channel_gap", Tone::Neutral, format!("Visitors from {} read longest.", channel_name(longest)), text))
}

fn top_page_share(data: &Breakdown) -> Option<Insight> {
    let views = data.summary.totals.views;

    if data.page.is_some() || data.pages.len() < 3 || views <= 0 {
        return None;
    }

    let top = &data.pages[0];
    let share = share(top.views, views);

    if !at_least(share, 0.4) {
        return None;
    }

    let text = format!("{} brought {} of all views.", top.path, percent(share));

    Some(insight("top_page_share", Tone::Neutral, "One page brings a large share of views.", text).about(&top.slug))
}

fn quick_exits(data: &Breakdown) -> Option<Insight> {
    let shortest = data.engagement.bins.first().filter(|_| data.engagement.total >= 20)?;
    let share = share(shortest.views, data.engagement.total);

    if !at_least(share, 0.4) {
        return None;
    }

    let text = format!("{} of page views ended within 10 seconds.", percent(share));

    Some(insight("quick_exits", Tone::Bad, "Quick exits.", text))
}

fn best_time(data: &Breakdown) -> Option<Insight> {
    const DAYS: [&str; 7] = ["Mondays", "Tuesdays", "Wednesdays", "Thursdays", "Fridays", "Saturdays", "Sundays"];

    if data.series.granularity == Granularity::Hour {
        return None;
    }

    let mut by_day = [0; 7];
    let mut by_hour = [0; 24];

    for row in &data.hours {
        by_day[row.day] += row.views;
        by_hour[row.hour] += row.views;
    }

    if by_day.iter().sum::<i64>() < 50 {
        return None;
    }

    let day = largest(0..7, |day| by_day[*day] as f64)?;
    let hours = |start: &usize| (0..BEST_TIME_HOURS).map(|hour| by_hour[(start + hour) % 24]).sum::<i64>() as f64;
    let start = largest(0..24, hours)?;
    let text = format!(
        "Most views come on {}, between {start:02}:00 and {:02}:00 ({}).",
        DAYS[day],
        (start + BEST_TIME_HOURS) % 24,
        offset_name(data.tz_offset)
    );

    Some(insight("best_time", Tone::Neutral, "Best time to publish.", text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traffic::report::{ChannelRow, Device, EngagementBin, HourRow, Point, Referrer, TopSource, Totals};

    fn report() -> Breakdown {
        let mut data = Breakdown { period: Period::Days30, ..Breakdown::default() };

        data.previous.views = 100;

        data
    }

    fn row(path: &str, views: i64, previous_views: i64) -> PageRow {
        PageRow {
            slug: path.trim_matches('/').to_string(),
            path: path.to_string(),
            views,
            previous_views,
            ..PageRow::default()
        }
    }

    #[track_caller]
    fn assert_note(note: Option<Insight>, tone: Tone, words: &str) {
        let note = note.expect("a note");

        assert_eq!((format!("{} {}", note.lead, note.text).as_str(), note.tone), (words, tone));
    }

    fn with_points(visitors: &[i64]) -> Breakdown {
        let mut data = report();

        data.summary.totals.visitors = visitors.iter().sum();
        data.series.points = visitors
            .iter()
            .enumerate()
            .map(|(index, visitors)| {
                let bucket = format!("2026-06-{:02}", index + 1);

                PointWithTop {
                    point: Point { bucket, visitors: *visitors, views: 100, ..Point::default() },
                    ..PointWithTop::default()
                }
            })
            .collect();

        data
    }

    #[test]
    fn the_busiest_point() {
        let mut data = with_points(&[10, 0, 30, 10]);

        assert_note(peak(&data), Tone::Good, "Busiest day: Wed, Jun 3. 30 visitors, 3.0× a typical day.");

        let busiest = &mut data.series.points[2];

        busiest.top_page = Some(TopPage { slug: "a".into(), path: "/a/".into(), views: 1200 });
        busiest.top_source = Some(TopSource { name: "X".into(), channel: Channel::Social, views: 30 });
        assert_note(
            peak(&data),
            Tone::Good,
            "Busiest day: Wed, Jun 3. 30 visitors, 3.0× a typical day. /a/ led with 1,200 views. X sent 30% of all views.",
        );
        assert_eq!(peak(&data).unwrap().page.as_deref(), Some("a"));
        assert_note(
            peak(&with_points(&[0, 0, 10])),
            Tone::Good,
            "Busiest day: Wed, Jun 3. 10 visitors. A typical day had none.",
        );

        for quiet in [&[0, 9][..], &[19, 10, 10], &[50]] {
            assert!(peak(&with_points(quiet)).is_none(), "{quiet:?}");
        }

        assert_eq!(bucket_name("2026-06", Granularity::Month, true), "June 2026");
        assert_eq!(bucket_name("2026-06-01 14:00", Granularity::Hour, false), "14:00");
    }

    #[test]
    fn new_sources_and_assistants() {
        let source = |name: &str, channel, views, previous_views| Referrer {
            name: name.to_string(),
            channel,
            views,
            previous_views,
        };
        let mut data = report();

        data.referrers = vec![
            source("Google", Channel::Search, 90, 1),
            source("Claude", Channel::Ai, 5, 0),
            source("ChatGPT", Channel::Ai, 7, 2),
        ];
        assert_note(
            new_source(&data),
            Tone::Good,
            "New source: Claude. It sent 5 views. It sent none in the previous 30 days.",
        );

        data.summary.totals.external_views = 48;
        data.channels =
            vec![ChannelRow { channel: Channel::Ai, views: 12, previous_views: 2, ..ChannelRow::default() }];
        assert_note(
            ai_assistants(&data),
            Tone::Good,
            "AI assistants send readers. 12 views (25%) came from AI assistants, most from ChatGPT. Up from 2.",
        );

        data.referrers[1].views = 4;
        data.channels[0].views = 2;
        assert!(new_source(&data).is_none() && ai_assistants(&data).is_none());
    }

    #[test]
    fn rising_and_fading_pages() {
        let mut data = report();

        data.pages = vec![row("/a/", 60, 45), row("/b/", 24, 12), row("/c/", 10, 0)];
        assert_note(rising_page(&data), Tone::Good, "Rising: /b/. Views went from 12 to 24.");
        data.pages.remove(1);
        assert_note(
            rising_page(&data),
            Tone::Good,
            "Rising: /c/. It had no views in the previous 30 days. It has 10 now.",
        );

        let before = |slug: &str, views| TopPage { slug: slug.into(), path: format!("/{slug}/"), views };
        let previous = [before("a", 119), before("c", 20), before("gone", 30)];

        assert_note(fading_page(&data, &previous), Tone::Bad, "Fading: /gone/. Views fell from 30 to 0.");

        // A page can be behind the end of a full list.
        data.pages.resize_with(PAGE_LIST_LIMIT, || row("/x/", 1, 1));
        assert_note(fading_page(&data, &previous), Tone::Bad, "Fading: /c/. Views fell from 20 to 10.");

        data.page = Some("a".to_string());
        assert!(rising_page(&data).is_none() && fading_page(&data, &previous).is_none());
        data = Breakdown { period: Period::All, page: None, ..data };
        assert!(rising_page(&data).is_none() && fading_page(&data, &previous).is_none());
    }

    #[test]
    fn how_people_read() {
        let mut data = report();
        let read = |path: &str, seconds, depth| PageRow {
            timed_views: 10,
            avg_engaged_seconds: Some(seconds),
            scroll_views: 10,
            avg_scroll_depth: Some(depth),
            ..row(path, 10, 10)
        };

        data.summary.totals.avg_engaged_seconds = Some(50.0);
        data.pages =
            vec![read("/a/", 74.9, 34.9), read("/b/", 10.0, 35.0), read("/c/", 10.0, 74.0), read("/d/", 125.0, 80.4)];
        assert_note(
            deep_read(&data),
            Tone::Good,
            "Read closely: /d/. Readers stay 2m 05s on it, 2.5× your average. It is only #4 by views.",
        );
        assert_note(
            read_to_end(&data),
            Tone::Good,
            "Deep scrolling on /d/. Average depth was 80% across 10 measured page views.",
        );
        assert_note(
            early_dropoff(&data),
            Tone::Bad,
            "Short scrolls on /a/. Average depth was 35% across 10 measured page views.",
        );

        data.pages.pop();
        data.pages.remove(0);
        assert!(deep_read(&data).is_none() && read_to_end(&data).is_none() && early_dropoff(&data).is_none());

        data.engagement.bins = vec![EngagementBin { views: 8, ..EngagementBin::default() }];
        data.engagement.total = 20;
        assert_note(quick_exits(&data), Tone::Bad, "Quick exits. 40% of page views ended within 10 seconds.");
        data.engagement.total = 21;
        assert!(quick_exits(&data).is_none());
    }

    #[test]
    fn gaps_and_shifts() {
        let mut data = report();
        let channel = |channel, views, previous_views, seconds| ChannelRow {
            channel,
            views,
            previous_views,
            timed_views: 10,
            avg_engaged_seconds: Some(seconds),
            ..ChannelRow::default()
        };

        data.summary.totals = Totals { external_views: 100, views: 100, ..Totals::default() };
        data.previous.external_views = 100;
        data.channels = vec![channel(Channel::Search, 45, 35, 30.0), channel(Channel::Ai, 5, 14, 61.0)];
        assert_note(
            channel_shift(&data),
            Tone::Good,
            "More visits from search. Search brought 45% of views, up from 35%.",
        );
        assert_note(
            channel_gap(&data),
            Tone::Neutral,
            "Visitors from AI assistants read longest. They stay 1m 01s, 2.0× longer than visitors from search (30s).",
        );
        data.channels = vec![channel(Channel::Direct, 20, 50, 90.0), channel(Channel::Search, 45, 36, 30.0)];
        assert_note(
            channel_shift(&data),
            Tone::Neutral,
            "Fewer direct visits. Direct visits brought 20% of views, down from 50%.",
        );
        assert!(channel_gap(&data).is_none());

        let device = |name: &str, seconds| Device {
            name: name.to_string(),
            views: 10,
            timed_views: 10,
            avg_engaged_seconds: Some(seconds),
        };

        data.devices = vec![device("desktop", 45.0), device("mobile", 30.0)];
        assert_note(
            device_gap(&data),
            Tone::Neutral,
            "Mobile readers leave sooner. They stay 30s on average. Desktop readers stay 45s.",
        );
        data.devices[0].avg_engaged_seconds = Some(44.0);
        assert!(device_gap(&data).is_none());

        data.pages = vec![row("/a/", 40, 0), row("/b/", 1, 0), row("/c/", 1, 0)];
        assert_note(
            top_page_share(&data),
            Tone::Neutral,
            "One page brings a large share of views. /a/ brought 40% of all views.",
        );
        data.pages.pop();
        assert!(top_page_share(&data).is_none());
    }

    #[test]
    fn the_best_time() {
        let mut data = report();
        let hour = |day, hour, views| HourRow { day, hour, views };

        data.tz_offset = -210;
        data.hours = vec![hour(1, 23, 20), hour(1, 0, 20), hour(4, 10, 10)];
        assert_note(
            best_time(&data),
            Tone::Neutral,
            "Best time to publish. Most views come on Tuesdays, between 22:00 and 01:00 (UTC−3:30).",
        );
        data.hours[2].views = 9;
        assert!(best_time(&data).is_none());
    }

    #[test]
    fn at_most_five_notes_in_a_fixed_order() {
        let mut data = with_points(&[0, 0, 50]);

        data.summary.totals.views = 100;
        data.referrers = vec![Referrer { name: "X".into(), channel: Channel::Social, views: 9, previous_views: 0 }];
        data.pages = vec![row("/a/", 50, 0), row("/b/", 5, 5), row("/c/", 5, 5)];
        data.engagement.bins = vec![EngagementBin { views: 20, ..EngagementBin::default() }];
        data.engagement.total = 20;
        data.hours = vec![HourRow { day: 0, hour: 9, views: 60 }];

        let kinds: Vec<_> = insights(&data, &[]).iter().map(|note| note.kind).collect();

        assert_eq!(kinds, ["peak", "new_source", "rising_page", "top_page_share", "quick_exits"]);
    }
}
