//! Reads the browser, the system and the device from a User-Agent, and tells programs from people. All functions
//! take it in lowercase.

fn has(agent: &str, words: &[&str]) -> bool {
    words.iter().any(|word| agent.contains(word))
}

#[derive(Debug, PartialEq)]
pub struct Agent {
    pub browser: &'static str,
    pub os: &'static str,
    pub device: &'static str,
}

pub fn parse(agent: &str) -> Agent {
    let device = if has(agent, &["ipad", "tablet", "playbook", "silk"])
        || (agent.contains("android") && !agent.contains("mobile"))
    {
        "tablet"
    } else if has(agent, &["mobi", "iphone", "ipod", "android", "blackberry", "opera mini"]) {
        "mobile"
    } else {
        "desktop"
    };
    let os = if has(agent, &["iphone", "ipad", "ipod"]) {
        "iOS"
    } else if agent.contains("android") {
        "Android"
    } else if agent.contains("windows nt") {
        "Windows"
    } else if has_word(agent, "cros") {
        "ChromeOS"
    } else if has(agent, &["macintosh", "mac os x"]) {
        "macOS"
    } else if agent.contains("linux") {
        "Linux"
    } else {
        "Other"
    };
    let browser = if has(agent, &["edg/", "edge/", "edga/", "edgios/"]) {
        "Edge"
    } else if has(agent, &["opr/", "opera"]) {
        "Opera"
    } else if agent.contains("samsungbrowser") {
        "Samsung Internet"
    } else if has(agent, &["firefox", "fxios"]) {
        "Firefox"
    } else if has(agent, &["chrome", "crios", "chromium"]) {
        "Chrome"
    } else if agent.contains("safari") {
        "Safari"
    } else {
        "Other"
    };

    Agent { browser, os, device }
}

/// Whether `word` is there and is not a part of a longer word.
fn has_word(text: &str, word: &str) -> bool {
    let is_part = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_';

    text.match_indices(word).any(|(start, _)| {
        let (before, rest) = text.as_bytes().split_at(start);

        !before.last().is_some_and(is_part) && !rest.get(word.len()).is_some_and(is_part)
    })
}

const BOT_WORDS: &[&str] = &[
    "crawler",
    "spider",
    "crawling",
    "facebookexternalhit",
    "slurp",
    "yandex",
    "semrush",
    "ahrefs",
    "sogou",
    "ia_archiver",
    "headless",
    "lighthouse",
    "pingdom",
    "vercel-screenshot",
    "preview",
    "python-requests",
    "curl",
    "wget",
    "go-http-client",
    // An address for questions.
    "+http:",
    "+https:",
];

/// Crawlers that can come with nothing but their name. Whole names only: "-user/" alone can be a part of an app's name.
const BOT_NAMES: &[&str] = &[
    "googleother",
    "google-inspectiontool",
    "google-read-aloud",
    "google favicon",
    "apis-google",
    "duplexweb-google",
    "mediapartners-google",
    "meta-externalagent",
    "meta-externalfetcher",
    "meta-webindexer",
    "chatgpt-user",
    "claude-user",
    "mistralai-user",
    "perplexity-user",
];

pub fn is_bot(agent: &str) -> bool {
    has(agent, BOT_WORDS)
        || agent.match_indices("bot").any(|(start, _)| !is_cubot(&agent[..start]))
        // Of the real browsers, only old ones such as Internet Explorer say "compatible".
        || agent.split("compatible;").skip(1).any(|rest| !rest.strip_prefix(' ').unwrap_or(rest).starts_with("msie"))
        || BOT_NAMES.iter().any(|name| has_word(agent, name))
}

/// Cubot is a phone brand: "(Linux; Android 13; CUBOT P80)". `before` ends where "bot" starts.
fn is_cubot(before: &str) -> bool {
    before
        .strip_suffix("; cu")
        .is_some_and(|before| before.rsplit(')').next().is_some_and(|part| part.contains("android")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHROME: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";
    const PHONE: &str = "Mozilla/5.0 (Linux; Android 6.0.1; Nexus 5X Build/MMB29P) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Mobile Safari/537.36";
    const MAC: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Safari/605.1.15";
    const IPHONE: &str =
        "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)";

    #[test]
    fn known_agents() {
        for (agent, os, device, browser) in [
            (format!("{IPHONE} Version/17.5 Mobile/15E148 Safari/604.1"), "iOS", "mobile", "Safari"),
            (format!("{IPHONE} FxiOS/127.0 Mobile/15E148 Safari/605.1.15"), "iOS", "mobile", "Firefox"),
            (format!("{IPHONE} Version/17.0 EdgiOS/126.0 Mobile/15E148 Safari/605.1.15"), "iOS", "mobile", "Edge"),
            (
                "Mozilla/5.0 (iPad; CPU OS 17_5 like Mac OS X) Version/17.5 Mobile/15E148 Safari/604.1".into(),
                "iOS",
                "tablet",
                "Safari",
            ),
            (PHONE.into(), "Android", "mobile", "Chrome"),
            (format!("{PHONE} EdgA/126.0.2592.56"), "Android", "mobile", "Edge"),
            (
                "Mozilla/5.0 (Linux; Android 13; SM-X700) Chrome/126.0.0.0 Safari/537.36".into(),
                "Android",
                "tablet",
                "Chrome",
            ),
            (
                "Mozilla/5.0 (Linux; Android 14; SM-S918B) SamsungBrowser/25.0 Chrome/121.0.0.0 Mobile Safari".into(),
                "Android",
                "mobile",
                "Samsung Internet",
            ),
            (CHROME.into(), "Windows", "desktop", "Chrome"),
            (format!("{CHROME} Edg/126.0.2592.56"), "Windows", "desktop", "Edge"),
            (format!("{CHROME} OPR/112.0.0.0"), "Windows", "desktop", "Opera"),
            (
                "Mozilla/5.0 (X11; CrOS x86_64 14541.0.0) Chrome/126.0.0.0 Safari/537.36".into(),
                "ChromeOS",
                "desktop",
                "Chrome",
            ),
            (MAC.into(), "macOS", "desktop", "Safari"),
            (format!("{MAC} Microsoft Teams/24.1"), "macOS", "desktop", "Safari"),
            (
                "Mozilla/5.0 (X11; Linux x86_64; rv:127.0) Gecko/20100101 Firefox/127.0".into(),
                "Linux",
                "desktop",
                "Firefox",
            ),
            (String::new(), "Other", "desktop", "Other"),
        ] {
            assert_eq!(parse(&agent.to_lowercase()), Agent { browser, os, device }, "{agent}");
        }
    }

    #[test]
    fn programs_that_say_who_they_are() {
        for agent in [
            "Mozilla/5.0 (compatible; Googlebot/2.1)".to_string(),
            format!("{CHROME} Chrome-Lighthouse"),
            format!("{PHONE} (compatible; GoogleOther)"),
            format!("{PHONE} (compatible; Google-InspectionTool/1.0)"),
            "Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; GoogleOther) Chrome/126.0.0.0".into(),
            "Mozilla/5.0 (Linux; Android 11; Pixel 2; DuplexWeb-Google/1.0) Chrome/86.0 Mobile Safari/537.36".into(),
            format!("{CHROME} Google Favicon"),
            format!("{CHROME} (compatible; meta-webindexer/1.1)"),
            format!("{PHONE} GoogleOther"),
            "GoogleOther-Image/1.0".into(),
            "meta-externalagent/1.1".into(),
            "ChatGPT-User/1.0".into(),
            format!("{CHROME} ExampleScan/1.0 (+https://example.com/scan)"),
            "ExampleBot/1.0".into(),
            "SecuBot/1.0".into(),
            "Mozilla/5.0 (compatible; Cubot/1.0)".into(),
        ] {
            assert!(is_bot(&agent.to_lowercase()), "{agent}");
        }
    }

    #[test]
    fn browsers_and_apps_with_similar_names() {
        for agent in [
            CHROME.to_string(),
            PHONE.into(),
            format!("{IPHONE} GSA/320.0.0 Mobile/15E148 Safari/604.1"),
            "Mozilla/5.0 (Linux; Android 14; Google Pixel 8) Chrome/126.0.0.0 Mobile Safari/537.36".into(),
            "Mozilla/5.0 (Linux; Android 15; Pixel 9; wv) Version/4.0 Chrome/146.0 Mobile MetaIAB Facebook".into(),
            "Mozilla/5.0 (Linux; Android 13; CUBOT P80) Chrome/126.0.0.0 Mobile Safari/537.36".into(),
            "Mozilla/5.0 (compatible; MSIE 10.0; Windows NT 6.2; Trident/6.0)".into(),
            format!("{CHROME} news-user/2.1"),
            format!("{CHROME} news-googleplay/1.0"),
            format!("{CHROME} google-reader-app/3.0"),
        ] {
            assert!(!is_bot(&agent.to_lowercase()), "{agent}");
        }
    }
}
