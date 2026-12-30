//! The texts of the emails about errors, late jobs and websites that are down. Anyone with a public key chooses the
//! captured text in them, and mail clients turn even bare domains and addresses into links. In the text part brackets
//! prevent that, in the HTML part an invisible space does.

use std::collections::HashSet;

use jiff::Timestamp;

use super::grouped;
use crate::config::Config;
use crate::mail::Email;

const MAX_LISTED: usize = 20;
const NO_MESSAGE: &str = "(no message)";
const TABLE: &str = r#"role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0""#;
const CELL: &str = "padding:10px 0;border-top:1px solid #e4e4e8";
const SMALL: &str = "font-size:13px;line-height:19px;color:#60616b";

/// An issue that waits for an email.
pub struct Waiting {
    pub id: i64,
    pub alert: String,
    pub project_name: String,
    pub level: String,
    pub kind: Option<String>,
    pub message: String,
    pub count: i64,
    pub first_seen: i64,
    pub last_release: Option<String>,
    pub regressed_at: Option<i64>,
    pub ignore_ended_at: Option<i64>,
    pub environments: Vec<String>,
    pub is_bot: bool,
    pub grown_at: Option<i64>,
    /// Events on the day it grew, and on the busiest day of the week before.
    pub grown_to: Option<i64>,
    pub grown_from: Option<i64>,
    pub visits: Option<i64>,
    pub visit_events: i64,
}

pub struct LateJob {
    pub name: String,
    pub every: i64,
    pub last_at: i64,
    pub project_name: String,
}

/// Something that keeps the tracker from recording. The title can hold a project name, the detail is our own text.
pub struct Problem {
    pub key: String,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Reason {
    New,
    Returned,
    Unignored,
    Growing,
}

impl Reason {
    /// The latest reason is the one that the issue waits for.
    fn of(issue: &Waiting) -> Reason {
        let returned = issue.regressed_at.unwrap_or(0);
        let unignored = issue.ignore_ended_at.unwrap_or(0);

        if issue.grown_at.is_some_and(|grown| grown > issue.first_seen.max(returned).max(unignored)) {
            Reason::Growing
        } else if unignored > returned {
            Reason::Unignored
        } else if returned > 0 {
            Reason::Returned
        } else {
            Reason::New
        }
    }

    /// The label, its color and its background.
    fn label(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Reason::New => ("New", "#c43630", "#fdeceb"),
            Reason::Returned => ("Came back", "#92400e", "#fef3c7"),
            Reason::Unignored => ("Ignore ended", "#1e40af", "#dbeafe"),
            Reason::Growing => ("Growing", "#5b21b6", "#ede9fe"),
        }
    }
}

/// Characters that nobody can see, or that turn the direction of the text.
fn is_hidden(character: char) -> bool {
    character.is_control()
        || character.is_whitespace()
        || matches!(character,
            '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}' | '\u{890}'..='\u{891}' | '\u{8e2}'
            | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
            | '\u{e000}'..='\u{f8ff}' | '\u{fdd0}'..='\u{fdef}' | '\u{feff}' | '\u{fff0}'..='\u{fffb}'
            | '\u{fffe}'..='\u{ffff}' | '\u{110bd}' | '\u{110cd}' | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{10ffff}')
}

/// The plain form of a character that looks like, and works like, one of ASCII.
fn plain_form(character: char) -> char {
    match character {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(character as u32 - 0xfee0).unwrap_or(character),
        '\u{ff61}' => '。',
        '\u{2024}' | '\u{fe52}' => '.',
        '\u{fe13}' | '\u{fe55}' => ':',
        '\u{fe6b}' => '@',
        other => other,
    }
}

fn one_line(text: &str) -> String {
    let mut line = String::with_capacity(text.len());

    for character in text.chars().map(plain_form) {
        if !is_hidden(character) {
            line.push(character);
        } else if !line.is_empty() && !line.ends_with(' ') {
            line.push(' ');
        }
    }

    line.truncate(line.trim_end().len());

    line
}

/// One line of at most `max` characters, in which `around` puts something at each dot, colon and @ inside a word.
fn broken(text: &str, max: usize, around: (&str, &str)) -> String {
    let characters: Vec<char> = one_line(text).chars().take(max).collect();
    let mut broken = String::with_capacity(text.len());

    for (index, character) in characters.iter().enumerate() {
        let is_word = |index: Option<usize>| {
            index.and_then(|index| characters.get(index)).is_some_and(|character| *character != ' ')
        };

        if matches!(character, ':' | '@' | '.' | '。') && is_word(index.checked_sub(1)) && is_word(Some(index + 1)) {
            broken.push_str(around.0);
            broken.push(*character);
            broken.push_str(around.1);
        } else {
            broken.push(*character);
        }
    }

    broken
}

fn plain(text: &str, max: usize) -> String {
    broken(text, max, ("[", "]"))
}

fn safe(text: &str, max: usize) -> String {
    let text = break_numbers(&broken(text, max, ("", "\u{200b}")));
    let mut escaped = String::with_capacity(text.len());

    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }

    escaped
}

/// Phones make a call link of seven or more digits, so an invisible space follows each digit of such a number.
fn break_numbers(text: &str) -> String {
    let is_between = |c: char| matches!(c, ' ' | '(' | ')' | '+' | '.' | '/' | '-' | '\u{200b}');
    let mut broken = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        let run = &rest[start..];
        let end = run.find(|c: char| !c.is_ascii_digit() && !is_between(c)).unwrap_or(run.len());
        let is_long = run[..end].bytes().filter(u8::is_ascii_digit).count() >= 7;

        broken.push_str(&rest[..start]);

        for character in run[..end].chars() {
            broken.push(character);

            if is_long && character.is_ascii_digit() {
                broken.push('\u{200b}');
            }
        }

        rest = &run[end..];
    }

    broken + rest
}

pub fn quantity(count: i64, noun: &str) -> String {
    format!("{} {noun}{}", grouped(count), if count == 1 { "" } else { "s" })
}

pub fn time(config: &Config, at: i64) -> String {
    let at = Timestamp::from_millisecond(at).unwrap_or_default().to_zoned_datetime(config.time_zone.clone());

    at.strftime("%-d %b, %H:%M").to_string()
}

/// The address of a page of the dashboard. None when the server does not know its own.
fn page_url(config: &Config, path: &str) -> Option<String> {
    (!config.public_url.is_empty()).then(|| format!("{}/dashboard/{path}", config.public_url))
}

/// The text is never captured text: it could name another address.
fn html_link(url: &str, text: &str) -> String {
    format!(r#"<a href="{url}" style="text-decoration:none;color:#c43630;font-weight:600">{text}</a>"#)
}

fn joined(facts: impl IntoIterator<Item = Option<String>>, separator: &str) -> String {
    facts.into_iter().flatten().filter(|fact| !fact.is_empty()).collect::<Vec<String>>().join(separator)
}

fn since(config: &Config, issue: &Waiting) -> String {
    let (words, at) = match Reason::of(issue) {
        Reason::Growing => ("growing since", issue.grown_at),
        Reason::Returned => ("came back", issue.regressed_at),
        Reason::Unignored => ("ignored until", issue.ignore_ended_at),
        Reason::New => ("first seen", Some(issue.first_seen)),
    };

    format!("{words} {}", time(config, at.unwrap_or(0)))
}

fn events(issue: &Waiting) -> String {
    if let (Reason::Growing, Some(grown_to)) = (Reason::of(issue), issue.grown_to) {
        let before = grouped(issue.grown_from.unwrap_or(0));

        return format!("{} in one day, up from {before}", quantity(grown_to, "event"));
    }

    let events = quantity(issue.count, "event");

    // Only when every event came from a client that counts visits.
    match issue.visits {
        Some(visits) if visits > 0 && issue.visit_events == issue.count => {
            format!("{events} in {}", quantity(visits, "page visit"))
        }
        _ => events,
    }
}

/// Each name is cut by itself, so that a long one does not push the others out.
fn environments(issue: &Waiting, clean: fn(&str, usize) -> String) -> Option<String> {
    let names = joined(issue.environments.iter().map(|name| Some(clean(name, 30))), ", ");

    (!names.is_empty()).then(|| format!("in {names}"))
}

fn release(issue: &Waiting, clean: fn(&str, usize) -> String) -> Option<String> {
    let release = clean(issue.last_release.as_deref().unwrap_or_default(), 60);

    (!release.is_empty()).then(|| format!("release {release}"))
}

fn message(issue: &Waiting, clean: fn(&str, usize) -> String) -> String {
    let message = clean(&issue.message, 200);

    if message.is_empty() { NO_MESSAGE.to_string() } else { message }
}

fn place(projects: impl Iterator<Item = String>) -> (String, bool) {
    let mut names: Vec<String> = Vec::new();

    for name in projects {
        if !names.contains(&name) {
            names.push(name);
        }
    }

    match names.as_slice() {
        [only] => (only.clone(), false),
        _ => (format!("{} projects", names.len()), true),
    }
}

/// How many issues there are for each reason. No captured text in here: it also goes into the subject.
fn summary(issues: &[Waiting]) -> String {
    let number = |reason: Reason| issues.iter().filter(|issue| Reason::of(issue) == reason).count() as i64;
    let all = issues.len() as i64;
    let created = number(Reason::New);
    let returned = number(Reason::Returned);
    let unignored = number(Reason::Unignored);
    let growing = number(Reason::Growing);
    let counts = [
        (created > 0).then(|| quantity(created, "new issue")),
        (returned > 0).then(|| match created {
            0 => format!("{} came back", quantity(returned, "issue")),
            _ => format!("{returned} came back"),
        }),
        (unignored > 0).then(|| match unignored < all {
            true => format!("{unignored} no longer ignored"),
            false => format!("{} no longer ignored", quantity(unignored, "issue")),
        }),
        (growing > 0).then(|| match growing < all {
            true => format!("{growing} growing"),
            false => quantity(growing, "growing issue"),
        }),
    ];

    joined(counts, ", ")
}

fn text_issue(config: &Config, issue: &Waiting) -> String {
    let title =
        joined([Some(plain(issue.kind.as_deref().unwrap_or_default(), 100)), Some(message(issue, plain))], ": ");
    let facts = [
        Some(one_line(&issue.project_name)),
        Some(issue.level.clone()),
        Some(events(issue)),
        Some(since(config, issue)),
        environments(issue, plain),
        release(issue, plain),
        issue.is_bot.then(|| "likely bot".to_string()),
    ];
    let label = Reason::of(issue).label().0.to_uppercase();
    let link = page_url(config, &format!("errors/{}", issue.id)).map_or(String::new(), |url| format!("\n  {url}"));

    format!("{label}  {title}\n  {}{link}", joined(facts, " | "))
}

fn html_issue(config: &Config, issue: &Waiting, many_projects: bool) -> String {
    let (name, color, background) = Reason::of(issue).label();
    let kind = safe(issue.kind.as_deref().unwrap_or_default(), 100);
    let kind = if kind.is_empty() { kind } else { format!(r#"<span style="color:#c43630">{kind}:</span> "#) };
    let facts = [
        many_projects.then(|| format!(r#"<strong style="color:#19191c">{}</strong>"#, safe(&issue.project_name, 100))),
        (issue.level == "warning").then(|| "warning".to_string()),
        Some(events(issue)),
        Some(since(config, issue)),
        environments(issue, safe),
        release(issue, safe),
        issue.is_bot.then(|| "likely bot".to_string()),
        page_url(config, &format!("errors/{}", issue.id)).map(|url| html_link(&url, "View issue")),
    ];
    let label = format!(
        r#"<span style="padding:1px 6px;border-radius:4px;background:{background};color:{color};font-size:12px">{name}</span>"#
    );

    html_row(&format!("{label} {kind}{}", message(issue, safe)), &joined(facts, " &middot; "))
}

fn html_row(title: &str, facts: &str) -> String {
    format!(
        r#"<tr><td style="{CELL};word-break:break-word">
<div style="font-size:15px;line-height:21px;font-weight:600">{title}</div>
<div style="padding-top:3px;{SMALL}">{facts}</div>
</td></tr>"#
    )
}

/// The hidden preview is what the inbox shows next to the subject.
fn html_page(preview: &str, heading: &str, rows: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="format-detection" content="telephone=no,date=no,address=no,email=no,url=no"><meta name="viewport" content="width=device-width,initial-scale=1"><title>PagePatrol</title></head>
<body style="margin:0;padding:0;background:#ffffff">
<div style="display:none;max-height:0;overflow:hidden">{preview}</div>
<table {TABLE} style="max-width:680px;font-family:-apple-system,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;color:#19191c"><tr><td style="padding:12px 16px">
<table {TABLE}>
<tr><td style="padding-bottom:10px;font-size:15px;line-height:21px;word-break:break-word">{heading}</td></tr>
{rows}</table>
</td></tr></table>
</body></html>"#
    )
}

/// The email about issues, of which there is at least one.
pub fn compose(config: &Config, issues: &[Waiting]) -> Email {
    let counts = summary(issues);
    // A line break in a project name would break the subject.
    let (place, many_projects) = place(issues.iter().map(|issue| one_line(&issue.project_name)));
    let listed = &issues[..issues.len().min(MAX_LISTED)];
    let more = (issues.len() - listed.len()) as i64;
    let all_issues = page_url(config, "errors");
    let mut text: Vec<String> = listed.iter().map(|issue| text_issue(config, issue)).collect();
    let mut rows: Vec<String> = listed.iter().map(|issue| html_issue(config, issue, many_projects)).collect();

    if more > 0 {
        let link = all_issues.as_ref().map_or(String::new(), |url| format!(": {url}"));
        let html = [
            Some(format!("And {}", quantity(more, "more issue"))),
            all_issues.map(|url| html_link(&url, "View all issues")),
        ];

        text.push(format!("And {more} more{link}"));
        rows.push(format!(r#"<tr><td style="{CELL};{SMALL}">{}</td></tr>"#, joined(html, " &middot; ")));
    }

    let first = &issues[0];
    let preview =
        joined([Some(safe(first.kind.as_deref().unwrap_or_default(), 100)), Some(message(first, safe))], ": ");
    let heading = format!("<strong>{counts}</strong> in {}", safe(&place, 100));

    Email {
        subject: format!("{counts} in {place}"),
        text: format!("{}\n", text.join("\n\n")),
        html: html_page(&preview, &heading, &rows.join("\n")),
    }
}

fn interval(minutes: i64) -> String {
    const UNITS: [(i64, &str); 3] = [(24 * 60, "day"), (60, "hour"), (1, "minute")];
    let (size, name) = UNITS.into_iter().find(|(size, _)| minutes % size == 0).unwrap_or((1, "minute"));

    if minutes == size { format!("every {name}") } else { format!("every {}", quantity(minutes / size, name)) }
}

/// The email about late jobs, of which there is at least one. The name of a job is captured text, so the subject has only
/// their number.
pub fn compose_jobs(config: &Config, jobs: &[LateJob]) -> Email {
    let (place, _) = place(jobs.iter().map(|job| one_line(&job.project_name)));
    let count = quantity(jobs.len() as i64, "job");
    let url = page_url(config, "jobs");
    let facts = |job: &LateJob| format!("last good run {}, runs {}", time(config, job.last_at), interval(job.every));
    let mut text = Vec::new();
    let mut rows = Vec::new();

    for job in jobs {
        let link = url.as_ref().map_or(String::new(), |url| format!("\n  {url}"));
        let html =
            [Some(safe(&job.project_name, 100)), Some(facts(job)), url.as_ref().map(|url| html_link(url, "Open jobs"))];

        text.push(format!("{}\n  {} | {}{link}", plain(&job.name, 100), one_line(&job.project_name), facts(job)));
        rows.push(html_row(&safe(&job.name, 100), &joined(html, " &middot; ")));
    }

    Email {
        subject: format!("{count} did not run in {place}"),
        text: format!("{}\n", text.join("\n\n")),
        html: html_page(
            &format!("{}: {}", safe(&jobs[0].name, 100), facts(&jobs[0])),
            &format!("<strong>{count} did not run</strong>, or did not end well, in {}", safe(&place, 100)),
            &rows.join("\n"),
        ),
    }
}

pub struct Outage {
    pub id: i64,
    pub domain: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub reason: String,
}

/// Such as "2 hours 5 minutes": the largest unit and the next one.
fn duration(ms: i64) -> String {
    let minutes = (ms / 60_000).max(1);
    let units = [(minutes / 1440, "day"), (minutes / 60 % 24, "hour"), (minutes % 60, "minute")];
    let first = units.iter().position(|(count, _)| *count > 0).unwrap_or(2);
    let parts = units.iter().skip(first).take(2).filter(|(count, _)| *count > 0);

    parts.map(|(count, unit)| quantity(*count, unit)).collect::<Vec<_>>().join(" ")
}

/// The email about websites that are down, or about those that are up again. There is at least one, and all are of one
/// kind.
pub fn compose_outages(config: &Config, outages: &[Outage]) -> Email {
    let first = &outages[0];
    // One website can have several short outages in one email.
    let websites: HashSet<&str> = outages.iter().map(|outage| outage.domain.as_str()).collect();
    let (place, verb) = match websites.len() {
        1 => (one_line(&first.domain), "is"),
        number => (quantity(number as i64, "website"), "are"),
    };
    let what = match first.ended_at {
        Some(_) => format!("{verb} up again"),
        None => format!("{verb} down"),
    };
    let url = page_url(config, "uptime");
    let facts = |outage: &Outage| match outage.ended_at {
        Some(ended_at) => format!(
            "Was down for {}, from {} to {}",
            duration(ended_at - outage.started_at),
            time(config, outage.started_at),
            time(config, ended_at)
        ),
        None => format!("Down since {}", time(config, outage.started_at)),
    };
    let mut text = Vec::new();
    let mut rows = Vec::new();

    for outage in outages {
        let link = url.as_ref().map_or(String::new(), |url| format!("\n  {url}"));
        let html =
            [Some(facts(outage)), Some(outage.reason.clone()), url.as_ref().map(|url| html_link(url, "Open uptime"))];

        text.push(format!("{}\n  {} | {}{link}", plain(&outage.domain, 253), facts(outage), outage.reason));
        rows.push(html_row(&safe(&outage.domain, 253), &joined(html, " &middot; ")));
    }

    Email {
        subject: format!("{place} {what}"),
        text: format!("{}\n", text.join("\n\n")),
        html: html_page(
            &format!("{}. {}", facts(first), first.reason),
            &format!("<strong>{} {what}</strong>", safe(&place, 253)),
            &rows.join("\n"),
        ),
    }
}

/// The email about the tracker itself, with at least one problem.
pub fn compose_trouble(config: &Config, problems: &[Problem]) -> Email {
    let url = page_url(config, "sites");
    let more = match problems.len() as i64 - 1 {
        0 => String::new(),
        more => format!(" (and {})", quantity(more, "more problem")),
    };
    let mut text = Vec::new();
    let mut rows = Vec::new();

    for Problem { title, detail, .. } in problems {
        let link = url.as_ref().map_or(String::new(), |url| format!("\n  {url}"));
        let html_link = url.as_ref().map_or(String::new(), |url| format!(" {}", html_link(url, "Open sites")));

        text.push(format!("{}\n  {detail}{link}", plain(title, 200)));
        rows.push(html_row(&safe(title, 200), &format!("{detail}{html_link}")));
    }

    Email {
        subject: format!("{}{more}", one_line(&problems[0].title)),
        text: format!("{}\n", text.join("\n\n")),
        html: html_page(&problems[0].detail, "<strong>PagePatrol needs your attention</strong>", &rows.join("\n")),
    }
}
