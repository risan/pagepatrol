//! The text and the HTML of the emails.

use super::email_dates::{Week, clock, date_label, time_label};
use super::report::{TopPage, TopSource};
use super::speed::{Change, Metric, SlowerPage};
use super::text::{escape_html, fixed, number, page_link, round};
use super::time::{DAY, HOUR};
use crate::config::Config;
use crate::mail::Email;

#[derive(Debug, PartialEq)]
pub struct WeekTotals {
    pub views: i64,
    pub visitors: i64,
    pub likes: i64,
    /// Views that carry a visitor hash. Older rows have none, so their visitors are unknown.
    pub hashed_views: i64,
}

pub struct SiteWeek {
    pub id: String,
    pub name: String,
    pub domain: String,
    pub current: WeekTotals,
    pub previous: WeekTotals,
    pub pages: Vec<TopPage>,
    pub sources: Vec<TopSource>,
    /// Views on each day, Monday first.
    pub days: Vec<i64>,
    pub slower: Vec<SlowerPage>,
}

pub struct Spike {
    pub id: String,
    pub name: String,
    pub domain: String,
    pub views: i64,
    /// Views on the median day of the 28 days before, or since the first view when that is later.
    pub usual: f64,
    pub pages: Vec<TopPage>,
    pub sources: Vec<TopSource>,
    /// Views in each of the 24 hours, oldest first.
    pub hours: Vec<i64>,
}

/// A number with what to show next to it, such as "+23%", and the color of that.
struct Stat {
    label: &'static str,
    value: String,
    note: String,
    color: &'static str,
}

struct Chart {
    title: &'static str,
    bars: Vec<(String, i64)>,
    /// Names under the bars. Each one covers the same number of bars.
    axis: Vec<String>,
}

struct Row {
    name: String,
    views: i64,
    link: Option<String>,
}

struct Section {
    title: String,
    domain: String,
    link: Option<String>,
    /// The numbers as sentences, for the plain text.
    lines: Vec<String>,
    stats: Vec<Stat>,
    intro: Option<String>,
    chart: Option<Chart>,
    lists: Vec<(&'static str, Vec<Row>)>,
    /// One sentence for each page that became slower.
    slower: Vec<String>,
}

const INK: &str = "#132238";
const MUTED: &str = "#56657a";
const LINE: &str = "#dce2eb";
/// Links have the dark shade, because yellow is too light for text on white.
const ACCENT: &str = "#855400";
const ACCENT_FILL: &str = "#ffcf47";
/// Page views have the same color in the dashboard.
const BAR: &str = "#f38d7b";
const UP: &str = "#08734d";
const DOWN: &str = "#b42828";
const CHART_HEIGHT: f64 = 44.0;
/// Gmail cuts an email at about 102 KB. Sites that do not fit get one line each.
const MAX_BYTES: usize = 94_000;
const SUMMARY_BYTES: usize = 600;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

fn count(value: i64, one: &str) -> String {
    format!("{} {one}{}", number(value), if value == 1 { "" } else { "s" })
}

/// Such as `+23%`. None when there was nothing before.
fn change(current: i64, previous: i64) -> Option<(i64, String)> {
    if previous == 0 {
        return None;
    }

    let percent = round((current - previous) as f64 / previous as f64 * 100.0);

    Some((percent, format!("{}{percent}%", if percent > 0 { "+" } else { "" })))
}

fn count_and_change(current: i64, previous: i64, one: &str) -> String {
    let count = count(current, one);

    match change(current, previous) {
        Some((_, change)) => format!("{count} ({change})"),
        None if current == 0 => count,
        None => format!("{count} (0 the week before)"),
    }
}

fn stat(label: &'static str, current: i64, previous: i64) -> Stat {
    let (note, color) = match change(current, previous) {
        Some((percent, note)) => (
            note,
            match percent {
                0 => MUTED,
                1.. => UP,
                _ => DOWN,
            },
        ),
        None if current == 0 => (String::new(), MUTED),
        None => ("was 0".to_string(), MUTED),
    };

    Stat { label, value: number(current), note, color }
}

/// The visitors of a week as a line and as a number. Older views have no visitor ID, so their visitors are unknown.
fn visitors(current: &WeekTotals, previous: &WeekTotals) -> (String, Stat) {
    let label = "Visitors";
    let plain = |value: String, note: &str| Stat { label, value, note: note.to_string(), color: MUTED };
    let known = number(current.visitors);

    if current.views > 0 && current.hashed_views == 0 {
        return ("Visitors: not known".to_string(), plain("–".to_string(), "not known"));
    }

    if current.hashed_views < current.views {
        return (format!("At least {}", count(current.visitors, "visitor")), plain(known, "or more"));
    }

    if previous.hashed_views < previous.views {
        return (count(current.visitors, "visitor"), plain(known, ""));
    }

    (count_and_change(current.visitors, previous.visitors, "visitor"), stat(label, current.visitors, previous.visitors))
}

fn report_link(config: &Config, query: &[(&str, &str)]) -> Option<String> {
    if config.public_url.is_empty() {
        return None;
    }

    let query = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(query).finish();

    Some(format!("{}/dashboard?{query}", config.public_url))
}

fn top_lists(domain: &str, pages: &[TopPage], sources: &[TopSource]) -> Vec<(&'static str, Vec<Row>)> {
    let pages = pages.iter().map(|page| Row {
        name: if page.path == "/" { "Home page".to_string() } else { page.path.clone() },
        views: page.views,
        link: page_link(domain, &page.path),
    });
    let source_rows = sources.iter().map(|source| {
        // "Reddit" can be a link on Reddit and also the name of a campaign.
        let is_twice = sources.iter().filter(|other| other.name == source.name).count() > 1;
        let name = if is_twice { format!("{} ({})", source.name, source.channel.label()) } else { source.name.clone() };

        Row { name, views: source.views, link: None }
    });
    let mut lists = vec![("Top pages", pages.collect::<Vec<_>>()), ("Top sources", source_rows.collect())];

    lists.retain(|(_, rows)| !rows.is_empty());

    lists
}

/// Visitors choose addresses and campaign names, which must not add lines to the email.
fn one_line(text: &str) -> String {
    let is_break = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    let mut parts = text.split(is_break);
    let mut result = parts.next().unwrap_or_default().to_string();
    let mut rest = parts.peekable();

    while let Some(part) = rest.next() {
        // Several breaks become one space.
        if !part.is_empty() || rest.peek().is_none() {
            result.push(' ');
            result.push_str(part);
        }
    }

    result
}

/// Cuts the middle, because the end often tells two long names apart.
fn shorten(text: &str) -> String {
    let characters: Vec<char> = one_line(text).chars().collect();

    if characters.len() <= 100 {
        return characters.into_iter().collect();
    }

    let end = &characters[characters.len() - 49..];

    characters[..50].iter().chain(['…'].iter()).chain(end).collect()
}

/// Mail programs turn names such as "news.example.com" into links. The invisible character stops that.
fn plain_name(name: &str) -> String {
    escape_html(name).replace('.', "&zwnj;.&zwnj;")
}

fn render_stats(stats: &[Stat]) -> String {
    let mut cells = String::new();

    for Stat { label, value, note, color } in stats {
        let note = if note.is_empty() {
            String::new()
        } else {
            format!(r#" <span style="color:{color};font-size:12px;white-space:nowrap">{note}</span>"#)
        };

        cells += &format!(
            r#"<td valign="top" style="padding:0 16px 0 0"><span style="color:{MUTED};font-size:12px">{label}</span><br><b style="font-size:19px;line-height:24px;white-space:nowrap">{value}</b>{note}</td>"#
        );
    }

    format!(r#"<table role="presentation" cellpadding="0" cellspacing="0"><tr>{cells}</tr></table>"#)
}

/// Bars made of table cells: unlike an image, they show when a mail program blocks images.
fn render_chart(Chart { title, bars, axis }: &Chart) -> String {
    let most = bars.iter().map(|(_, views)| *views).max().unwrap_or_default().max(1);
    // Many narrow bars have no room for numbers.
    let is_wide = bars.len() <= 7;
    let (width, padding) = (fixed(100.0 / bars.len() as f64, 2), if is_wide { 3 } else { 1 });
    let mut cells = String::new();
    let mut names = String::new();

    for (name, views) in bars {
        let (height, color) = match views {
            0 => (1, LINE),
            _ => (round(*views as f64 / most as f64 * CHART_HEIGHT).max(2), BAR),
        };
        let views = number(*views);
        let label = if is_wide { &views } else { "" };

        cells += &format!(
            r#"<td valign="bottom" title="{name}: {views}" style="width:{width}%;padding:0 {padding}px;text-align:center;font-size:11px;line-height:15px">{label}<table role="presentation" width="100%" cellpadding="0" cellspacing="0"><tr><td height="{height}" bgcolor="{color}" style="height:{height}px;background:{color};font-size:0;line-height:0">&nbsp;</td></tr></table></td>"#
        );
    }

    let align = if axis.len() == bars.len() { "center" } else { "left" };

    for name in axis {
        names += &format!(
            r#"<td colspan="{}" style="padding:2px 0 0;border-top:1px solid {LINE};color:{MUTED};text-align:{align};font-size:11px;line-height:14px">{name}</td>"#,
            bars.len() / axis.len()
        );
    }

    format!(
        r#"<div style="margin:10px 0 2px;color:{MUTED};font-size:12px">{title}</div>
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="table-layout:fixed"><tr>{cells}</tr><tr>{names}</tr></table>"#
    )
}

/// Side by side when there is room, below each other on a phone. A space between the two would push the second one to
/// the next line.
fn render_lists(lists: &[(&str, Vec<Row>)]) -> String {
    let mut result = String::new();

    for (index, (title, rows)) in lists.iter().enumerate() {
        let (width, margin) = match index {
            0 if lists.len() > 1 => (340, 20),
            0 => (340, 0),
            _ => (200, 0),
        };
        let mut lines = Vec::new();

        for Row { name, views, link } in rows {
            let label = match link {
                Some(link) => format!(
                    r#"<a href="{}" style="color:{ACCENT};text-decoration:none">{}</a>"#,
                    escape_html(link),
                    escape_html(name)
                ),
                None => plain_name(name),
            };

            lines.push(format!(
                r#"<tr><td style="padding:3px 8px 3px 0;border-top:1px solid {LINE};word-break:break-word">{label}</td><td valign="top" style="padding:3px 0;border-top:1px solid {LINE};text-align:right">{}</td></tr>"#,
                number(*views)
            ));
        }

        result += &format!(
            r#"<div class="list" style="display:inline-block;width:100%;max-width:{width}px;margin:10px {margin}px 0 0;vertical-align:top">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="font-size:13px;line-height:18px"><tr><td style="padding:0 0 3px;font-weight:600">{title}</td><td style="padding:0 0 3px;color:{MUTED};text-align:right;font-size:12px">Views</td></tr>
{}
</table></div>"#,
            lines.join("\n")
        );
    }

    result
}

fn panel(style: &str) -> String {
    format!(
        r#"<div style="margin:0 0 8px;padding:12px 14px;border:1px solid {LINE};border-radius:4px;background:#ffffff;word-break:break-word{style}">"#
    )
}

fn render_section(section: &Section) -> String {
    let Section { title, domain, link, stats, intro, chart, lists, slower, .. } = section;
    let below_title = if title.contains(domain) {
        String::new()
    } else {
        format!(r#" <span style="color:{MUTED};font-size:12px">{}</span>"#, plain_name(domain))
    };
    let button = link.as_ref().map(|link| {
        format!(
            r#"<td valign="top" style="padding:0 0 0 12px"><table role="presentation" cellpadding="0" cellspacing="0" align="right"><tr><td bgcolor="{ACCENT_FILL}" style="border-radius:4px;background:{ACCENT_FILL}"><a href="{}" style="display:inline-block;padding:4px 10px;color:#132238;font-size:12px;font-weight:600;line-height:16px;text-decoration:none;white-space:nowrap">Open dashboard</a></td></tr></table></td>"#,
            escape_html(link)
        )
    });
    let mut parts = vec![format!(
        r#"{}
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="margin:0 0 8px"><tr><td style="word-break:break-word"><b style="font-size:15px">{}</b>{below_title}</td>{}</tr></table>"#,
        panel(""),
        escape_html(title),
        button.unwrap_or_default()
    )];

    parts.extend(intro.as_ref().map(|intro| format!("<div>{}</div>", escape_html(intro))));

    if !stats.is_empty() {
        parts.push(render_stats(stats));
    }

    parts.extend(chart.as_ref().map(render_chart));
    parts.push(render_lists(lists));

    if !slower.is_empty() {
        parts.push(format!(
            r#"<div style="margin:10px 0 0;padding:6px 0 0;border-top:1px solid {LINE};font-size:13px;line-height:18px"><b>Slower than the week before</b>{}</div>"#,
            slower_rows(slower)
        ));
    }

    parts.retain(|part| !part.is_empty());

    parts.join("\n") + "\n</div>"
}

fn site_name(Section { title, link, .. }: &Section) -> String {
    match link {
        Some(link) => format!(
            r#"<a href="{}" style="color:{ACCENT};text-decoration:none">{}</a>"#,
            escape_html(link),
            escape_html(title)
        ),
        None => escape_html(title),
    }
}

fn render_text(section: &Section) -> String {
    let mut lines = vec![section.title.clone()];

    lines.extend(section.lines.iter().cloned());

    if let Some(Chart { title, bars, .. }) = section.chart.as_ref().filter(|chart| chart.bars.len() <= 7) {
        let bars: Vec<_> = bars.iter().map(|(name, views)| format!("{name} {}", number(*views))).collect();

        lines.push(format!("\n{title}: {}", bars.join(", ")));
    }

    for (title, rows) in &section.lists {
        lines.push(format!("\n{title}:"));
        lines.extend(rows.iter().map(|row| format!("- {}: {}", row.name, number(row.views))));
    }

    if !section.slower.is_empty() {
        lines.push("\nSlower than the week before:".to_string());
        lines.extend(section.slower.iter().map(|line| format!("- {line}")));
    }

    lines.extend(section.link.as_ref().map(|link| format!("\nDashboard: {link}")));

    lines.join("\n")
}

fn slower_rows(slower: &[String]) -> String {
    slower.iter().map(|line| format!("<div>{}</div>", plain_name(line))).collect::<Vec<_>>().join("\n")
}

/// A site that gets no panel, because the email would become too large.
fn render_short(section: &Section) -> String {
    let mut html = format!("<div>{}: {}</div>", site_name(section), escape_html(&section.lines.join(", ")));

    if !section.slower.is_empty() {
        html.push_str(&format!("<div>Slower than the week before:</div>{}", slower_rows(&section.slower)));
    }

    html
}

fn render(subject: &str, heading: &str, mut sections: Vec<Section>, note: &str) -> Email {
    for section in &mut sections {
        section.title = shorten(&section.title);

        for row in section.lists.iter_mut().flat_map(|(_, rows)| rows) {
            row.name = shorten(&row.name);
        }
    }

    let mut text: Vec<String> = sections.iter().map(render_text).collect();

    text.push(note.to_string());

    // Sites without traffic need no panel each.
    let (active, quiet): (Vec<_>, Vec<_>) =
        sections.iter().partition(|section| !section.stats.is_empty() || section.intro.is_some());
    let short: Vec<_> = active.iter().map(|section| render_short(section)).collect();
    let mut panels = Vec::new();
    let mut used = quiet.len() * SUMMARY_BYTES;

    for (index, section) in active.iter().enumerate() {
        let panel = render_section(section);

        used += panel.len();

        if used + short[index + 1..].iter().map(String::len).sum::<usize>() > MAX_BYTES {
            break;
        }

        panels.push(panel);
    }

    let short = &short[panels.len()..];

    if !short.is_empty() {
        panels.push(format!("{}<b>More sites</b>{}</div>", panel(";font-size:13px"), short.join("\n")));
    }

    if !quiet.is_empty() {
        let names: Vec<_> = quiet.iter().map(|section| site_name(section)).collect();

        panels.push(format!(
            "{}<b>No views or likes, as in the week before:</b> {}</div>",
            panel(";font-size:13px"),
            names.join(", ")
        ));
    }

    let subject = one_line(subject);
    let html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<meta name="color-scheme" content="light">
<title>{}</title>
<style>@media (max-width:600px){{.list{{max-width:none!important;margin-right:0!important}}}}</style>
</head>
<body style="margin:0;padding:10px;background:#f3f5f8;color:{INK};font:14px/20px -apple-system,'Segoe UI',Roboto,Helvetica,Arial,sans-serif">
<div style="max-width:590px;margin:0 auto">
<div style="margin:0 2px 8px"><b>PagePatrol</b> <span style="color:{MUTED}">{}</span></div>
{}
<div style="margin:0 2px;color:{MUTED};font-size:12px;line-height:16px">{}</div>
</div>
</body>
</html>"#,
        escape_html(&subject),
        escape_html(heading),
        panels.join("\n"),
        escape_html(note)
    );

    Email { subject, text: text.join("\n\n"), html }
}

fn week_section(site: &SiteWeek, sites: &[SiteWeek], week: &Week, config: &Config) -> Section {
    let SiteWeek { id, name, domain, current, previous, .. } = site;
    let is_quiet = [current, previous].iter().all(|totals| totals.views == 0 && totals.likes == 0);
    let has_same_name = sites.iter().any(|other| other.id != *id && other.name == *name);
    let (visitor_line, visitor_stat) = visitors(current, previous);
    let (lines, stats) = if is_quiet {
        (vec!["No page views or likes, as in the week before.".to_string()], Vec::new())
    } else {
        (
            vec![
                count_and_change(current.views, previous.views, "page view"),
                visitor_line,
                count_and_change(current.likes, previous.likes, "like"),
            ],
            vec![
                stat("Page views", current.views, previous.views),
                visitor_stat,
                stat("Likes", current.likes, previous.likes),
            ],
        )
    };
    let chart = Chart {
        title: "Page views per day",
        bars: WEEKDAYS.iter().zip(&site.days).map(|(day, views)| (day.to_string(), *views)).collect(),
        axis: WEEKDAYS.map(String::from).to_vec(),
    };
    let (first, last) = (week.first.to_string(), week.last.to_string());

    Section {
        title: if has_same_name { format!("{name} ({domain})") } else { title(name, domain) },
        domain: domain.clone(),
        link: report_link(config, &[("site", id), ("period", "custom"), ("from", &first), ("to", &last)]),
        lines,
        stats,
        intro: None,
        chart: (current.views > 0).then_some(chart),
        lists: top_lists(domain, &site.pages, &site.sources),
        slower: site.slower.iter().map(slower_line).collect(),
    }
}

fn slower_line(SlowerPage { path, changes }: &SlowerPage) -> String {
    let page = if path == "/" { "Home page".to_string() } else { shorten(path) };
    let changes: Vec<_> = changes
        .iter()
        .map(|Change { metric, before, now }| {
            let what = match metric {
                Metric::Content => "main content after",
                Metric::Response => "answers a click after",
                Metric::Jumps => "page jumps",
            };

            format!("{what} {}, was {}", metric.text(*now), metric.text(*before))
        })
        .collect();

    format!("{page}: {}", changes.join("; "))
}

fn title(name: &str, domain: &str) -> String {
    if name.is_empty() { domain.to_string() } else { name.to_string() }
}

pub fn weekly_email(week: &Week, sites: &[SiteWeek], config: &Config) -> Email {
    let range = format!("{} – {}", date_label(week.first), date_label(week.last));
    let total = sites.iter().map(|site| site.current.views).sum();

    render(
        &format!("Weekly report: {}, {range}", count(total, "view")),
        &format!("Weekly report, {range}"),
        sites.iter().map(|site| week_section(site, sites, week, config)).collect(),
        &format!("{range} ({} time), compared with the week before. Sent by PagePatrol.", config.time_zone_name),
    )
}

/// `end` is the end of the 24 hours.
pub fn spike_email(spike: &Spike, end: i64, config: &Config) -> Email {
    let Spike { id, name, domain, views, usual, .. } = spike;
    let usual = if usual.fract() == 0.0 { number(*usual as i64) } else { fixed(*usual, 1) };
    let hour_name = |hour: usize| clock(end - DAY + hour as i64 * HOUR, &config.time_zone);
    let bars: Vec<_> = spike.hours.iter().enumerate().map(|(hour, views)| (hour_name(hour), *views)).collect();
    let (busiest, most) =
        bars.iter().reduce(|best, bar| if bar.1 > best.1 { bar } else { best }).expect("a day has 24 hours");
    let lines = vec![
        format!("{} in 24 hours. A usual day has {usual}.", count(*views, "page view")),
        format!("The busiest hour started at {busiest}, with {}.", count(*most, "page view")),
    ];
    let section = Section {
        title: title(name, domain),
        domain: domain.clone(),
        link: report_link(config, &[("site", id), ("period", "24h")]),
        intro: Some(lines.join(" ")),
        lines,
        stats: Vec::new(),
        chart: Some(Chart { title: "Page views per hour", bars, axis: [0, 6, 12, 18].map(hour_name).to_vec() }),
        lists: top_lists(domain, &spike.pages, &spike.sources),
        slower: Vec::new(),
    };

    render(
        &format!("{domain}: {} in 24 hours", count(*views, "view")),
        "Much more traffic than usual",
        vec![section],
        &format!(
            "Counted until {} ({} time). You get at most one such email per site in 48 hours. Sent by PagePatrol.",
            time_label(end, &config.time_zone),
            config.time_zone_name
        ),
    )
}
