//! Cleans what browsers and people send. What `slug` returns for an address names the counter of that page, so it
//! must never change.

use std::borrow::Cow;

use serde_json::Value;
use url::Url;

/// Spaces as browsers trim them.
fn is_space(character: char) -> bool {
    (character.is_whitespace() && character != '\u{85}') || character == '\u{feff}'
}

pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// The length as browsers count it.
pub fn length(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The first `max` units of `length`. A character that does not fit completely becomes U+FFFD.
fn cut(text: &str, max: usize) -> Cow<'_, str> {
    let mut used = 0;

    for (index, character) in text.char_indices() {
        used += character.len_utf16();

        if used == max + 1 && character.len_utf16() == 2 {
            return Cow::Owned(format!("{}\u{fffd}", &text[..index]));
        }

        if used > max {
            return Cow::Borrowed(&text[..index]);
        }
    }

    Cow::Borrowed(text)
}

/// Trimmed and cut. Empty when it is not text.
pub fn short(value: Option<&Value>, max: usize) -> String {
    short_text(value.and_then(Value::as_str).unwrap_or_default(), max)
}

pub fn short_text(text: &str, max: usize) -> String {
    // The cut can leave a space at the end.
    trim(&cut(trim(text), max)).to_string()
}

pub fn has_control(text: &str) -> bool {
    text.chars().any(char::is_control)
}

/// A cleaned tag stays the same when it is cleaned again: a report filters by the stored value.
pub fn utm(text: &str) -> Option<String> {
    let clean: String = text.to_lowercase().chars().map(|c| if c.is_control() { ' ' } else { c }).collect();

    Some(short_text(&clean, 64)).filter(|tag| !tag.is_empty())
}

/// The name of a button in one line, up to 64 characters.
pub fn button(text: &str) -> Option<String> {
    let words = text.split(|c: char| is_space(c) || c.is_control()).filter(|word| !word.is_empty());
    let line: String = words.collect::<Vec<_>>().join(" ").chars().take(64).collect();

    Some(line.trim_end().to_string()).filter(|name| !name.is_empty())
}

fn push_escaped(result: &mut String, byte: u8) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";

    result.push('%');
    result.push(HEX[(byte >> 4) as usize] as char);
    result.push(HEX[(byte & 15) as usize] as char);
}

/// The ID of a page. Percent signs are dropped, so "%E6%97%A5" and "日" both give "e697a5".
pub fn slug(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len().min(160));

    // Lowercase first, because "Ж" and "ж" escape differently. The cut comes before characters are dropped, as it
    // did for the IDs that are stored.
    for byte in trim(text).to_lowercase().bytes() {
        if escaped.len() >= 128 {
            break;
        }

        if byte.is_ascii() {
            escaped.push(byte as char);
        } else {
            push_escaped(&mut escaped, byte);
        }
    }

    escaped.truncate(128);
    escaped.retain(|c| c.is_ascii_alphanumeric() || "_-/.~+@!$&'()*;=".contains(c));
    escaped.make_ascii_lowercase();

    escaped
}

/// A path as browsers send it: without query, fragment and control characters, and escaped.
fn clean_path(raw: &str) -> String {
    let raw = raw.trim_matches(['\t', '\n', '\u{c}', '\r', ' ']);
    let mut path = String::with_capacity(raw.len().min(260));

    for byte in raw.split(['?', '#']).next().unwrap_or_default().bytes() {
        // Escaping comes before the cut, so a raw path and its escaped form end up the same.
        if path.len() >= 256 {
            break;
        }

        match byte {
            0..0x20 | 0x7f => {}
            b' ' | b'"' | b'<' | b'>' | b'{' | b'}' | b'^' | b'`' | 0x80.. => push_escaped(&mut path, byte),
            _ => path.push(byte as char),
        }
    }

    path.truncate(256);

    path
}

/// A page path, or None when it does not start with a slash.
pub fn path(text: &str) -> Option<String> {
    Some(clean_path(text)).filter(|path| path.starts_with('/'))
}

pub fn slug_from_path(path: &str) -> String {
    match path.trim_matches('/') {
        "" => "index".to_string(),
        trimmed => slug(trimmed),
    }
}

/// The page that a report is about: a stored ID, and the path when that is what was given.
#[derive(Debug, Clone, PartialEq)]
pub struct PageParam {
    pub slug: String,
    pub path: Option<String>,
}

fn strip_scheme(text: &str) -> Option<&str> {
    ["https://", "http://"]
        .iter()
        .find(|scheme| text.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme)))
        .map(|scheme| &text[scheme.len()..])
}

/// A page ID, a pasted path or address, or `slug:` and exactly a page ID.
pub fn page_param(raw: &str) -> Option<PageParam> {
    let pasted = raw.trim_start_matches(is_space);
    let trimmed = trim(pasted);

    if let Some(exact) = trimmed.strip_prefix("slug:") {
        return (!exact.is_empty() && exact == slug(exact)).then(|| PageParam { slug: exact.to_string(), path: None });
    }

    let path = if trimmed.starts_with('/') {
        Some(Cow::Borrowed(pasted))
    } else if strip_scheme(trimmed).is_some() {
        Some(Cow::Owned(Url::parse(pasted).ok()?.path().to_string()))
    } else {
        None
    };
    let page = match path {
        Some(path) => {
            let path = format!("/{}", clean_path(&path).trim_start_matches('/'));

            PageParam { slug: slug_from_path(&path), path: Some(path) }
        }
        None => {
            let id = slug(trimmed.split(['?', '#']).next().unwrap_or_default());

            PageParam { slug: id.trim_matches('/').to_string(), path: None }
        }
    };

    Some(page).filter(|page| !page.slug.is_empty())
}

/// As above for a report over all sites: the site comes first, such as `example.com/blog/hello/`.
pub fn site_page_param(raw: &str) -> Option<PageParam> {
    let value = trim(raw);

    if value.is_empty() {
        return None;
    }

    if let Some((site, page)) = value.strip_prefix("slug:").and_then(|exact| exact.split_once('/'))
        && !site.is_empty()
        && !page.is_empty()
    {
        return Some(PageParam { slug: format!("{}/{}", strip_www(site), slug(page)), path: None });
    }

    let address = format!("https://{}", strip_scheme(value).unwrap_or(value));
    let host = Url::parse(&address).ok().and_then(|url| url.host_str().map(strip_www));

    Some(match (page_param(&address), host) {
        (Some(PageParam { slug, path: Some(path) }), Some(host)) => {
            PageParam { slug: format!("{host}/{slug}"), path: Some(host + &path) }
        }
        // No page has this name, so the report is empty, and not one of all pages.
        _ => PageParam { slug: slug(value), path: None },
    })
}

pub fn strip_www(host: &str) -> String {
    let host = host.to_lowercase();

    match host.strip_prefix("www.") {
        Some(rest) => rest.to_string(),
        None => host,
    }
}

/// Without a leading `scheme://`.
fn without_any_scheme(text: &str) -> &str {
    match text.split_once("://") {
        Some((scheme, rest)) if is_scheme(scheme) => rest,
        _ => text,
    }
}

pub fn is_scheme(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"+.-".contains(&byte))
}

/// The domain in what the owner typed, in lowercase and without `www.`. Other letters become what browsers send, such as
/// xn--mller-kva.de for müller.de.
pub fn domain(raw: &str) -> Option<String> {
    let host = without_any_scheme(trim(raw)).split(['/', '?', '#']).next().unwrap_or_default();
    let host = strip_www(&url::Host::parse(host).ok()?.to_string());
    let (_, ending) = host.rsplit_once('.')?;
    let is_label = |label: &str| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && (!label.contains("--") || label.starts_with("xn--"))
            && label.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    };

    (host.len() <= 253
        && ending.len() >= 2
        && (ending.starts_with("xn--") || ending.bytes().all(|byte| byte.is_ascii_lowercase()))
        // `origin_matches` would take it for the same website as the domain without it.
        && !host.starts_with("www.")
        && host.split('.').all(is_label))
    .then_some(host)
}

/// What an outbound click may name: the hostname of another website, or a GitHub repository.
pub fn is_destination(value: &str, site: &str) -> bool {
    let Some(domain) = domain(value) else {
        return false;
    };
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
    let is_repository = || {
        value.strip_prefix("github.com/").and_then(|rest| rest.split_once('/')).is_some_and(|(owner, name)| {
            (1..=39).contains(&owner.len())
                && owner.bytes().all(is_word)
                && (1..=100).contains(&name.len())
                && name.bytes().all(|byte| is_word(byte) || byte == b'.')
        })
    };

    domain != site && (value == domain || is_repository())
}

pub fn origin_matches(origin: &str, domain: &str) -> bool {
    Url::parse(origin).ok().and_then(|url| url.host_str().map(strip_www)).is_some_and(|host| host == strip_www(domain))
}

/// Old rows can hold any text as a path, such as "@other.example", which would change the website of the link.
pub fn page_link(domain: &str, path: &str) -> Option<String> {
    (path.starts_with('/') && length(path) <= 256).then(|| format!("https://{domain}{path}"))
}

pub fn escape_html(text: &str) -> String {
    let mut result = String::with_capacity(text.len());

    for character in text.chars() {
        match character {
            '&' => result.push_str("&amp;"),
            '<' => result.push_str("&lt;"),
            '>' => result.push_str("&gt;"),
            '"' => result.push_str("&quot;"),
            '\'' => result.push_str("&#39;"),
            _ => result.push(character),
        }
    }

    result
}

/// `4,300`
pub fn number(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut result = String::from(if value < 0 { "-" } else { "" });

    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            result.push(',');
        }

        result.push(digit);
    }

    result
}

/// With `digits` after the point. A number exactly in the middle goes up, as in JavaScript, where `format!` picks
/// the even one.
pub fn fixed(value: f64, digits: usize) -> String {
    let scale = 10f64.powi(digits as i32);
    let in_the_middle = (value * scale).fract() == 0.5 && (value * 2f64.powi(digits as i32 + 1)).fract() == 0.0;
    let value = if in_the_middle { ((value * scale).floor() + 1.0) / scale } else { value };

    format!("{value:.digits$}")
}

/// `62%`
pub fn percent(share: f64) -> String {
    format!("{}%", round(share * 100.0))
}

/// The nearest whole number, and the higher one in the middle.
pub fn round(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// `month` counts from 1.
pub fn month(month: i8) -> &'static str {
    MONTHS[month as usize - 1]
}

pub fn short_month(number: i8) -> &'static str {
    &month(number)[..3]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_the_path_without_its_symbols() {
        for (path, id) in [
            ("/", "index"),
            ("/Blog/My-First_Post/", "blog/my-first_post"),
            ("/a%20b/", "a20b"),
            ("/%E6%97%A5%E6%9C%AC/", "e697a5e69cac"),
            ("/v1.2/", "v1.2"),
            ("/@risan/c++/", "@risan/c++"),
            ("/a~b!$&'()*;=/", "a~b!$&'()*;="),
            ("/a,b:c/", "abc"),
        ] {
            assert_eq!(slug_from_path(path), id);
            assert_eq!(slug(id), id);
        }

        // The cut is at 128 characters before the percent signs go.
        assert_eq!(slug_from_path(&format!("/{}/", "%E6%97%A5".repeat(28))).len(), 128 - 43);
        assert_eq!(slug(" My Post "), "mypost");
        assert_eq!(slug("Жук"), slug("жук"));
        assert_eq!(slug_from_path(&path("/post-\u{fffd}").unwrap()), "post-efbfbd");
    }

    #[test]
    fn a_raw_path_is_the_same_page_as_the_form_that_browsers_send() {
        let long = format!("/{}/", "日".repeat(300));
        let cut_inside = format!("/{}{}x", "日".repeat(14), "/".repeat(129));

        for raw in ["/日本語/", "/東京 駅/", "/Привет/", "/naïve{x}^/", "/日\u{3000}", "/👋🏽/", &long, &cut_inside]
        {
            let sent = Url::parse("https://example.com").unwrap().join(raw).unwrap().path().to_string();

            assert_eq!(path(raw), path(&sent), "{raw}");
            assert_eq!(page_param(&format!("\u{a0}{raw}")), page_param(&sent), "{raw}");
            assert_eq!(page_param(&format!("\u{a0}https://example.com{raw}")), page_param(&sent), "{raw}");
        }

        assert_eq!(path("/blog/Post?utm=x#top").unwrap(), "/blog/Post");
        assert_eq!(path("/a\u{0}b").unwrap(), "/ab");
        assert_eq!(path("no-slash"), None);
    }

    fn page(slug: &str, path: Option<&str>) -> Option<PageParam> {
        Some(PageParam { slug: slug.to_string(), path: path.map(String::from) })
    }

    #[test]
    fn a_page_is_an_id_a_path_or_an_address() {
        for empty in ["", "   ", "???", "https://", "http://[invalid"] {
            assert_eq!(page_param(empty), None, "{empty}");
        }

        assert_eq!(page_param("Blog/Post"), page("blog/post", None));
        assert_eq!(page_param("my-post/"), page("my-post", None));
        assert_eq!(page_param("slug:/article"), page("/article", None));
        assert_eq!(page_param("//posts/x/?a=1#b"), page("posts/x", Some("/posts/x/")));
        assert_eq!(page_param("https://example.com/posts/x/?utm=1#top"), page("posts/x", Some("/posts/x/")));
        assert_eq!(page_param("https://example.com/"), page("index", Some("/")));
    }

    #[test]
    fn a_page_of_all_sites_starts_with_its_site() {
        assert_eq!(site_page_param(" "), None);
        assert_eq!(site_page_param("a.com/blog/Hello"), page("a.com/blog/hello", Some("a.com/blog/Hello")));
        assert_eq!(site_page_param("slug:www.A.com/index"), page("a.com/index", None));
        assert_eq!(site_page_param("slug:a.com//x/"), page("a.com//x/", None));
        assert_eq!(site_page_param("https://www.a.com/x/?q=1"), page("a.com/x", Some("a.com/x/")));
        assert_eq!(site_page_param("hello"), page("hello/index", Some("hello/")));

        for wrong in ["slug:hello", "http://[invalid", "???"] {
            assert!(site_page_param(wrong).is_some(), "{wrong}");
        }
    }

    #[test]
    fn a_tag_stays_the_same_when_it_is_cleaned_again() {
        let long = "x".repeat(63);

        for (raw, stored) in [
            (format!("{long} sale"), long.clone()),
            ("spring\tsale".to_string(), "spring sale".to_string()),
            ("İ".repeat(64), "i̇".repeat(32)),
            (format!("{long}🎉"), format!("{long}\u{fffd}")),
        ] {
            assert_eq!(utm(&raw).as_ref(), Some(&stored));
            assert_eq!(utm(&stored), Some(stored));
        }

        assert_eq!(utm(" \n"), None);
    }

    #[test]
    fn domains_are_cleaned_and_checked() {
        assert_eq!(domain(" https://www.My-Blog.dev/posts?x=1 ").unwrap(), "my-blog.dev");
        assert_eq!(domain("https://www.Müller.de/").unwrap(), "xn--mller-kva.de");
        assert_eq!(domain("пример.рф").unwrap(), "xn--e1afmkfd.xn--p1ai");
        assert_eq!(domain("www。example。com").unwrap(), "example.com");
        assert!(origin_matches("https://ΟΣ-shop.gr", &domain("ΟΣ-shop.gr").unwrap()));

        let long = format!("{}.com", "x".repeat(260));

        for bad in [
            "",
            "localhost",
            "not a domain",
            "-bad.com",
            "a..com",
            "<script>.com",
            "a--b.com",
            "a.c1",
            "a.xn--",
            "xn--a.com",
            "example.xn--a",
            "127.0.0.1",
            "www.www.example.com",
            &format!("example.{}", "a".repeat(64)),
            "a b.de",
            "ü/b",
            &long,
        ] {
            assert_eq!(domain(bad), None, "{bad}");
        }
    }

    #[test]
    fn numbers_look_as_in_javascript() {
        assert_eq!([number(0), number(999), number(4300), number(1_234_567)], ["0", "999", "4,300", "1,234,567"]);
        assert_eq!([fixed(0.25, 1), fixed(4.35, 1), fixed(0.125, 2), fixed(2.0, 1)], ["0.3", "4.3", "0.13", "2.0"]);
        assert_eq!([round(2.5), round(-2.5), round(-0.3)], [3, -2, 0]);
    }
}
