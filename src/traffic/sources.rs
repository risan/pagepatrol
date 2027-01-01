//! Where a visit came from: the channel, the names of known websites, and the SQL that gives old rows today's names.

use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use serde::Serialize;
use url::Url;

use super::text::{has_control, is_scheme, length, strip_www, trim, utm};

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Direct,
    Internal,
    Search,
    Social,
    Ai,
    Campaign,
    Other,
}

impl Channel {
    const ALL: [Channel; 7] = [
        Channel::Direct,
        Channel::Internal,
        Channel::Search,
        Channel::Social,
        Channel::Ai,
        Channel::Campaign,
        Channel::Other,
    ];

    /// As it is stored and in the API.
    pub fn name(self) -> &'static str {
        match self {
            Channel::Direct => "direct",
            Channel::Internal => "internal",
            Channel::Search => "search",
            Channel::Social => "social",
            Channel::Ai => "ai",
            Channel::Campaign => "campaign",
            Channel::Other => "other",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Channel::Direct => "Direct",
            Channel::Internal => "Internal",
            Channel::Search => "Search",
            Channel::Social => "Social",
            Channel::Ai => "AI assistants",
            Channel::Campaign => "Campaigns",
            Channel::Other => "Other websites",
        }
    }

    pub fn parse(name: &str) -> Option<Channel> {
        Channel::ALL.into_iter().find(|channel| channel.name() == name)
    }
}

impl FromSql for Channel {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Channel::parse(value.as_str()?).ok_or(FromSqlError::InvalidType)
    }
}

/// A website or an app with a name of its own, and the hosts that belong to it.
#[derive(Debug, PartialEq)]
struct Known {
    name: &'static str,
    channel: Channel,
    exact: &'static [&'static str],
    /// With all subdomains.
    domains: &'static [&'static str],
    /// The first label, with any ending.
    prefix: Option<&'static str>,
    /// The same in every country, such as `google` for google.com and google.co.id.
    country_root: Option<&'static str>,
}

const fn known(
    name: &'static str,
    channel: Channel,
    exact: &'static [&'static str],
    domains: &'static [&'static str],
) -> Known {
    Known { name, channel, exact, domains, prefix: None, country_root: None }
}

use Channel::{Ai, Other, Search, Social};

/// Search engines match only their bare host (google.de, not docs.google.com), so other products on the same domain
/// never count as search.
///
/// The order matters: an entry above wins over a broader one below. Exact names that start with "com." are Android
/// apps, which send android-app://<package> as the referrer.
const KNOWN: &[Known] = &[
    known("ChatGPT", Ai, &["com.openai.chatgpt"], &["chatgpt.com", "chat.openai.com"]),
    known("Perplexity", Ai, &[], &["perplexity.ai"]),
    known("Claude", Ai, &[], &["claude.ai"]),
    known("Gemini", Ai, &[], &["gemini.google.com"]),
    known("Copilot", Ai, &[], &["copilot.microsoft.com", "copilot.com"]),
    known("Grok", Ai, &[], &["grok.com"]),
    known("DeepSeek", Ai, &[], &["deepseek.com"]),
    known("Mistral", Ai, &[], &["chat.mistral.ai"]),
    known("Meta AI", Ai, &[], &["meta.ai"]),
    known("NotebookLM", Ai, &[], &["notebooklm.google.com"]),
    known("Gmail", Other, &["com.google.android.gm"], &["mail.google.com"]),
    known("Google News", Other, &[], &["news.google.com"]),
    known("Yahoo Mail", Other, &[], &["mail.yahoo.com"]),
    Known {
        country_root: Some("google"),
        ..known("Google", Search, &["com.google.android.googlequicksearchbox"], &[])
    },
    known("Bing", Search, &[], &["bing.com"]),
    known("DuckDuckGo", Search, &[], &["duckduckgo.com"]),
    known("Yahoo", Search, &["yahoo.com"], &["search.yahoo.com"]),
    known("Baidu", Search, &[], &["baidu.com"]),
    Known { country_root: Some("yandex"), ..known("Yandex", Search, &["ya.ru"], &[]) },
    known("Ecosia", Search, &[], &["ecosia.org"]),
    known("Qwant", Search, &[], &["qwant.com"]),
    known("Kagi", Search, &[], &["kagi.com"]),
    known("Brave Search", Search, &[], &["search.brave.com"]),
    known("Startpage", Search, &[], &["startpage.com"]),
    known("X", Social, &["com.twitter.android"], &["t.co", "twitter.com", "x.com"]),
    known("GitHub", Social, &[], &["github.com"]),
    known("Reddit", Social, &["com.reddit.frontpage"], &["reddit.com", "redd.it"]),
    known("Hacker News", Social, &[], &["news.ycombinator.com"]),
    known("Lobsters", Social, &[], &["lobste.rs"]),
    known("LinkedIn", Social, &["com.linkedin.android"], &["linkedin.com", "lnkd.in"]),
    known("Facebook", Social, &["com.facebook.katana", "com.facebook.lite"], &["facebook.com", "fb.me"]),
    known("Instagram", Social, &["com.instagram.android"], &["instagram.com"]),
    known("Threads", Social, &["com.instagram.barcelona"], &["threads.net", "threads.com"]),
    known("Bluesky", Social, &[], &["bsky.app"]),
    known("YouTube", Social, &["com.google.android.youtube"], &["youtube.com", "youtu.be"]),
    known("DEV", Social, &[], &["dev.to"]),
    known("Medium", Social, &[], &["medium.com"]),
    known("daily.dev", Social, &[], &["daily.dev"]),
    known("Substack", Social, &[], &["substack.com"]),
    known("Hashnode", Social, &[], &["hashnode.dev"]),
    Known {
        prefix: Some("mastodon"),
        ..known("Mastodon", Social, &["mastodon.social", "mastodon.online", "mstdn.social"], &[])
    },
];

fn below<'a>(host: &'a str, end: &str) -> Option<&'a str> {
    host.strip_suffix(end)?.strip_suffix('.')
}

impl Known {
    /// Without the names that only have the same start.
    fn has_host(&self, host: &str) -> bool {
        self.exact.contains(&host) || self.domains.iter().any(|domain| host == *domain || below(host, domain).is_some())
    }

    fn matches(&self, host: &str) -> bool {
        let ending = |root: Option<&str>| host.strip_prefix(root?)?.strip_prefix('.');

        self.has_host(host)
            || self.prefix == Some(host)
            || ending(self.prefix).is_some()
            || ending(self.country_root).is_some_and(|ending| {
                (2..=8).contains(&ending.len()) && ending.bytes().all(|b| b.is_ascii_lowercase() || b == b'.')
            })
    }
}

fn find(host: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|known| known.matches(host))
}

/// What is stored of a visit's source.
#[derive(Debug, PartialEq)]
pub struct Source {
    pub referrer: String,
    pub channel: Channel,
}

/// From the browser's `document.referrer`. Only the host is kept.
pub fn classify(referrer: Option<&str>, site_domain: &str) -> Source {
    let source = |referrer: &str, channel| Source { referrer: referrer.to_string(), channel };
    let referrer = trim(referrer.unwrap_or_default());

    if referrer.is_empty() {
        return source("direct", Channel::Direct);
    }

    let host = Url::parse(referrer).ok().and_then(|url| url.host_str().map(strip_www)).unwrap_or_default();

    if host.is_empty() {
        return source("other", Channel::Other);
    }

    if host == strip_www(site_domain) {
        return source("internal", Channel::Internal);
    }

    let channel = find(&host).map_or(Channel::Other, |known| known.channel);

    Source { referrer: host, channel }
}

/// The channel of a tagged link that sent no referrer. AI assistants add their own host as utm_source to the links
/// they show, so those are not the owner's campaigns.
pub fn tagged_channel(utm_source: &str) -> Channel {
    let host = strip_www(utm_source);

    if is_host(&host) && find(&host).is_some_and(|known| known.channel == Ai) { Ai } else { Channel::Campaign }
}

/// Whether it is a hostname as `classify` stores it.
fn is_host(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 || host.starts_with("www.") {
        return false;
    }

    if let Some(address) = host.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        return !address.is_empty() && address.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f' | b':' | b'.'));
    }

    host.split('.').all(|label| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

enum Hosts {
    Known,
    /// The name is the host itself.
    Itself,
}

/// The hosts behind a name in a report. None for a name that is no host, such as a campaign.
fn hosts(name: &str) -> Option<Hosts> {
    if KNOWN.iter().any(|known| known.name == name) {
        return Some(Hosts::Known);
    }

    (is_host(name) && find(name).is_none()).then_some(Hosts::Itself)
}

/// Whether it starts like an address, and not like the name of a campaign.
fn looks_like_url(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let has_host_first = || {
        lower.split_once('/').is_some_and(|(host, _)| {
            host.contains('.')
                && host
                    .split('.')
                    .all(|label| !label.is_empty() && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        })
    };

    lower.split_once("://").is_some_and(|(scheme, _)| is_scheme(scheme))
        || lower.starts_with("//")
        || lower.starts_with("www.")
        || has_host_first()
}

/// The referrer of a filter, as a report shows it: a known name, a host, or a campaign. `channel` is the channel
/// that is filtered at the same time.
pub fn parse_referrer(raw: &str, channel: Option<Channel>) -> Option<String> {
    let name = trim(raw);

    if name.is_empty() || has_control(name) {
        return None;
    }

    if hosts(name).is_some() {
        return Some(name.to_string());
    }

    let is_campaign = channel == Some(Channel::Campaign);

    // Another name of a known website is wrong here, because a report never shows it.
    if !is_campaign && (name == "Direct" || is_host(name) || looks_like_url(name)) {
        return None;
    }

    if length(name) > 64 { None } else { utm(name) }
}

/// The first version stored an empty name for an address without a host, such as file:///article.
pub const REFERRER_SQL: &str = "COALESCE(NULLIF(referrer, ''), 'other')";
/// The name of a row's source.
pub const LABEL_SQL: &str = "COALESCE(known_source(referrer), NULLIF(referrer, ''), 'other')";
/// The channel of a row by today's rules.
pub const CHANNEL_SQL: &str = "source_channel(source_group, referrer, utm_source)";

/// Adds the functions that the SQL here uses. As plain SQL, the names of all known websites made a report several times
/// slower.
pub fn add_functions(connection: &Connection) -> rusqlite::Result<()> {
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;

    connection.create_scalar_function("known_source", 1, flags, |values| {
        let referrer = values.get_raw(0).as_str_or_null()?;

        Ok(referrer.and_then(|referrer| find(&strip_www(referrer))).map(|known| known.name))
    })?;
    connection.create_scalar_function("referrer_host", 1, flags, |values| {
        Ok(values.get_raw(0).as_str_or_null()?.map(strip_www))
    })?;
    connection.create_scalar_function("source_channel", 3, flags, |values| {
        let [stored, referrer, utm_source] = [0, 1, 2].map(|index| values.get_raw(index).as_str_or_null());
        let (referrer, utm_source) = (referrer?, utm_source?);

        Ok(stored?.map(|stored| channel_today(stored, referrer, utm_source).to_string()))
    })
}

/// Rows keep the channel they were stored with, but the rules have changed since: the first version matched parts of
/// names (it stored chatgpt.com as social), and new sources were added later. So reports give every known website its
/// present channel. Direct, internal and campaign rows keep theirs.
fn channel_today<'a>(stored: &'a str, referrer: Option<&str>, utm_source: Option<&str>) -> &'a str {
    let Some(referrer) = referrer else {
        return stored;
    };

    match stored {
        // A host that only looks like a known one, such as google.co.id, was matched when it was stored.
        "other" | "search" | "social" => {
            // Imported rows can have capitals.
            let host = referrer.to_ascii_lowercase();

            KNOWN.iter().find(|known| known.has_host(&host)).map_or(stored, |known| known.channel.name())
        }
        // Assistants tag links with their own host, and a tagged view without a referrer stores the tag as its
        // referrer. Such views were once campaigns. Their outbound clicks have no utm_source.
        "campaign" if utm_source.is_none_or(|source| source == referrer) => tagged_channel(referrer).name(),
        _ => stored,
    }
}

/// Whether a row came from `name`. `bind` puts a value in the statement and returns the SQL for it.
pub fn referrer_predicate(name: &str, bind: &mut dyn FnMut(&str) -> String) -> String {
    let value = bind(name);

    match hosts(name) {
        None => format!("{REFERRER_SQL} = {value}"),
        Some(Hosts::Itself) => format!("referrer_host({REFERRER_SQL}) = {value}"),
        Some(Hosts::Known) => format!("known_source(referrer) IS {value}"),
    }
}

/// Views of each source, and of each `part` such as a day. One source can have many hosts, such as google.com and
/// google.co.id, so they are joined here, before a caller cuts the list. The inner query leaves one row for each
/// host, so each name and channel is looked up once.
pub fn source_views_sql(events_where: &str, part: &str) -> String {
    format!(
        "SELECT part, CASE WHEN channel IN ('direct', 'internal') THEN 'other' ELSE {LABEL_SQL} END AS name,
          channel, SUM(views) AS views
        FROM (
          SELECT part, referrer, {CHANNEL_SQL} AS channel, views
          FROM (
            SELECT {part} AS part, referrer, source_group, utm_source, COUNT(*) AS views
            FROM {events_where}
            GROUP BY 1, 2, 3, 4
          )
        ) GROUP BY 1, 2, 3"
    )
}

/// The first sources of each part, as they are shown. Equal views have one fixed order everywhere.
pub fn top_sources_sql(events_where: &str, limit: usize, part: &str) -> String {
    let labels: String =
        Channel::ALL.iter().map(|channel| format!(" WHEN '{}' THEN '{}'", channel.name(), channel.label())).collect();
    let views = source_views_sql(events_where, part);

    format!(
        "SELECT part, name, channel, views FROM (
          SELECT *, ROW_NUMBER() OVER (PARTITION BY part ORDER BY views DESC, name COLLATE NOCASE, channel) AS position
          FROM (
            SELECT part, CASE WHEN name = 'other' THEN CASE channel{labels} END ELSE name END AS name, channel, views
            FROM ({views})
          )
        ) WHERE position <= {limit} ORDER BY part, position"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SITE: &str = "risanb.com";

    fn channel(referrer: &str) -> Channel {
        classify(Some(referrer), SITE).channel
    }

    #[test]
    fn known_websites_and_apps() {
        for (referrer, name, channel) in [
            ("https://t.co/abc", "X", Social),
            ("https://www.google.co.id/", "Google", Search),
            ("https://google.de/", "Google", Search),
            ("https://gemini.google.com/", "Gemini", Ai),
            ("https://chatgpt.com/", "ChatGPT", Ai),
            ("https://grok.com/", "Grok", Ai),
            ("https://chat.deepseek.com/", "DeepSeek", Ai),
            ("https://notebooklm.google.com/", "NotebookLM", Ai),
            ("https://mail.google.com/", "Gmail", Other),
            ("https://news.google.com/", "Google News", Other),
            ("https://mail.yahoo.com/", "Yahoo Mail", Other),
            ("https://uk.search.yahoo.com/", "Yahoo", Search),
            ("https://yahoo.com/", "Yahoo", Search),
            ("https://ya.ru/", "Yandex", Search),
            ("https://yandex.ru/", "Yandex", Search),
            ("https://old.reddit.com/r/x", "Reddit", Social),
            ("https://l.threads.com/", "Threads", Social),
            ("https://mstdn.social/@a", "Mastodon", Social),
            ("https://mastodon.example.org/@a", "Mastodon", Social),
            ("android-app://com.google.android.googlequicksearchbox/", "Google", Search),
            ("android-app://com.google.android.gm/", "Gmail", Other),
            ("android-app://com.openai.chatgpt/", "ChatGPT", Ai),
        ] {
            let source = classify(Some(referrer), SITE);

            assert_eq!(source.channel, channel, "{referrer}");
            assert_eq!(find(&source.referrer).unwrap().name, name, "{referrer}");
        }
    }

    #[test]
    fn similar_hosts_are_other_websites() {
        for host in [
            "about.com",
            "dropbox.com",
            "docs.google.com",
            "groups.google.com",
            "notmastodon.example.org",
            "blog.mastodon.example.org",
            "blog.risanb.com",
        ] {
            let source = classify(Some(&format!("https://{host}/x")), SITE);

            assert_eq!(source, Source { referrer: host.to_string(), channel: Other });
            assert!(find(host).is_none(), "{host}");
        }
    }

    #[test]
    fn visits_without_another_website() {
        assert_eq!(channel("https://www.risanb.com/blog"), Channel::Internal);
        assert_eq!(classify(Some("https://risanb.com/"), "www.risanb.com").channel, Channel::Internal);
        assert_eq!(classify(None, SITE), Source { referrer: "direct".to_string(), channel: Channel::Direct });
        assert_eq!(channel(" "), Channel::Direct);

        for referrer in ["not a url", "file:///article"] {
            assert_eq!(classify(Some(referrer), SITE), Source { referrer: "other".to_string(), channel: Other });
        }
    }

    #[test]
    fn only_the_host_of_an_assistant_makes_a_tag_an_assistant() {
        assert_eq!(tagged_channel("chatgpt.com"), Ai);
        assert_eq!(tagged_channel("www.perplexity.ai"), Ai);

        for source in [
            "chatgpt",
            "newsletter",
            "reddit.com",
            "notchatgpt.com",
            "newsletter/chat.chatgpt.com",
            "promo@news.claude.ai",
            "my chatgpt.com",
            ".chatgpt.com",
            "promo..chatgpt.com",
            "email-.chatgpt.com",
        ] {
            assert_eq!(tagged_channel(source), Channel::Campaign, "{source}");
        }
    }

    #[test]
    fn a_referrer_filter_is_a_name_from_a_report() {
        for (raw, value) in [
            ("Hacker News", "Hacker News"),
            ("unknown.example", "unknown.example"),
            ("constructor", "constructor"),
            ("Weekly Digest", "weekly digest"),
            ("weekly/digest", "weekly/digest"),
            ("Müsli Digest", "müsli digest"),
        ] {
            assert_eq!(parse_referrer(raw, None).as_deref(), Some(value), "{raw}");
        }

        let long = "a".repeat(254);

        for raw in [
            "https://unknown.example/path",
            "unknown.example/path",
            "news.ycombinator.com",
            "Direct",
            "campaign\nsource",
            " ",
            &long,
        ] {
            assert_eq!(parse_referrer(raw, None), None, "{raw}");
        }

        let campaign = |raw| parse_referrer(raw, Some(Channel::Campaign));

        assert_eq!(campaign("https://newsletter.example/weekly").unwrap(), "https://newsletter.example/weekly");
        assert_eq!(campaign("news.ycombinator.com").unwrap(), "news.ycombinator.com");
        assert_eq!(campaign("Google").unwrap(), "Google");
        assert_eq!(campaign(&format!("{}/", "a".repeat(64))), None);
    }
}
