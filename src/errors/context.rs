//! What a sample says about the browser, and the trail of actions before the error.

use serde_json::{Map, Value, json};

use super::json::{cut, integer_from};

const MAX_AGENT: usize = 300;
const MAX_BREADCRUMBS: usize = 15;
const MAX_TIME: i64 = 8_640_000_000_000_000 - 1;

fn agent(sample: &Value) -> &str {
    cut(sample.get("user_agent").and_then(Value::as_str).unwrap_or_default(), MAX_AGENT)
}

/// The bot that a user agent names: the whole word with "bot", "spider" or "crawler" in it, or a known tool.
pub fn bot_name(agent: &str) -> Option<&str> {
    let agent = cut(agent, MAX_AGENT);

    agent
        .split(|character: char| !(character.is_ascii_alphanumeric() || character == '_' || character == '-'))
        .find_map(|word| {
            let lower = word.to_ascii_lowercase();

            // A phone brand.
            if lower.starts_with("cubot") && agent.contains("Android") {
                return None;
            }

            if ["bot", "spider", "crawler"].iter().any(|part| lower.contains(part)) {
                return Some(word);
            }

            ["headlesschrome", "lighthouse", "facebookexternalhit"].iter().find_map(|tool| {
                let start = lower.find(tool)?;

                Some(&word[start..start + tool.len()])
            })
        })
}

/// The digits and dots, or underscores, that follow the first `name` that has any.
fn version_after<'a>(agent: &'a str, name: &str) -> Option<&'a str> {
    agent.match_indices(name).find_map(|(index, _)| {
        let rest = &agent[index + name.len()..];
        let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '_')).unwrap_or(rest.len());

        Some(&rest[..end]).filter(|version| !version.is_empty())
    })
}

fn browser(agent: &str) -> Option<String> {
    const NAMES: [(&str, &[&str]); 6] = [
        ("Edge", &["Edg/", "EdgA/", "EdgiOS/"]),
        ("Opera", &["OPR/"]),
        ("Firefox", &["Firefox/", "FxiOS/"]),
        ("Chrome", &["Chrome/", "CriOS/"]),
        ("Safari", &["Version/"]),
        ("Node.js", &["Node.js/"]),
    ];

    NAMES.iter().filter(|(name, _)| *name != "Safari" || agent.contains("Safari")).find_map(|(name, keys)| {
        let version = keys.iter().find_map(|key| version_after(agent, key))?;

        Some(format!("{name} {}", version.split('_').next()?))
    })
}

fn system(agent: &str) -> Option<String> {
    const NAMES: [(&str, &str); 5] = [
        ("Android ", "Android"),
        ("CPU iPhone OS ", "iOS"),
        ("CPU OS ", "iOS"),
        ("Mac OS X ", "macOS"),
        ("Windows NT ", "Windows NT"),
    ];
    let named = NAMES.iter().find_map(|(key, name)| {
        let version = version_after(agent, key)?;

        Some(format!("{name} {}", version.replace('_', ".")))
    });

    named.or_else(|| {
        ["Linux", "Windows", "Android", "CrOS", "macOS"]
            .iter()
            .filter_map(|name| Some((agent.find(name)?, name)))
            .min()
            .map(|(_, name)| name.to_string())
    })
}

fn device(agent: &str) -> Option<&'static str> {
    let lower = agent.to_ascii_lowercase();
    // A phone with Android says "Mobile" after it, a tablet does not.
    let android_tablet = lower.rfind("android").is_some_and(|index| !lower[index..].contains("mobile"));

    if lower.contains("ipad") || lower.contains("tablet") || android_tablet {
        Some("Tablet")
    } else if lower.contains("iphone") || lower.contains("mobile") {
        Some("Mobile")
    } else if ["Windows", "Macintosh", "X11", "CrOS"].iter().any(|name| agent.contains(name)) {
        Some("Desktop")
    } else {
        None
    }
}

fn dimensions(sample: &Value, name: &str) -> Option<String> {
    let [width, height] = sample.get("display")?.get(name)?.as_array()?.as_slice() else {
        return None;
    };

    Some(format!("{} × {}", integer_from(width, 1, 100_000)?, integer_from(height, 1, 100_000)?))
}

fn breadcrumb(value: &Value) -> Option<Value> {
    let ts = integer_from(value.get("ts")?, 0, MAX_TIME)?;
    let category = value.get("category")?.as_str()?;
    let message = value.get("message")?.as_str()?;

    Some(json!({ "ts": ts, "category": cut(category, 24), "message": cut(message, 160) }))
}

/// `context` and `breadcrumbs`, each only when there is something to say.
pub fn diagnostics(sample: &Value) -> Map<String, Value> {
    let agent = agent(sample);
    let bot = bot_name(agent);
    let facts = [
        ("bot", bot.map(String::from)),
        ("browser", browser(agent)),
        ("os", system(agent)),
        ("device", device(agent).filter(|_| bot.is_none()).map(String::from)),
        ("viewport", dimensions(sample, "viewport")),
        ("screen", dimensions(sample, "screen")),
    ];
    let context: Map<String, Value> =
        facts.into_iter().filter_map(|(name, value)| Some((name.to_string(), value?.into()))).collect();
    let trail = sample.get("breadcrumbs").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let breadcrumbs: Vec<Value> =
        trail[trail.len().saturating_sub(MAX_BREADCRUMBS)..].iter().filter_map(breadcrumb).collect();
    let mut found = Map::new();

    if !context.is_empty() {
        found.insert("context".to_string(), context.into());
    }

    if !breadcrumbs.is_empty() {
        found.insert("breadcrumbs".to_string(), breadcrumbs.into());
    }

    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_user_agent_names_its_browser_system_and_device() {
        let cases = [
            (
                "Mozilla/5.0 (compatible; bingbot/2.0; +http://www.bing.com/bingbot.htm) Chrome/136.0.0.0",
                json!({ "bot": "bingbot", "browser": "Chrome 136.0.0.0" }),
            ),
            (
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 HeadlessChrome/120.0 Safari/537.36",
                json!({ "bot": "HeadlessChrome", "browser": "Chrome 120.0", "os": "Linux" }),
            ),
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 18_3 like Mac OS X) Version/18.3 Mobile/15E148 Safari/604.1",
                json!({ "browser": "Safari 18.3", "os": "iOS 18.3", "device": "Mobile" }),
            ),
            (
                "Mozilla/5.0 (Linux; Android 14; SM-X200) AppleWebKit/537.36 Chrome/120.0.0.0 Safari/537.36",
                json!({ "browser": "Chrome 120.0.0.0", "os": "Android 14", "device": "Tablet" }),
            ),
            (
                "Mozilla/5.0 (Linux; Android 14; Pixel 8) Chrome/120.0.0.0 Mobile Safari/537.36",
                json!({ "browser": "Chrome 120.0.0.0", "os": "Android 14", "device": "Mobile" }),
            ),
            (
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Chrome/120.0.0.0 Safari/537.36 Edg/120.0.1",
                json!({ "browser": "Edge 120.0.1", "os": "macOS 10.15.7", "device": "Desktop" }),
            ),
            (
                "Mozilla/5.0 (Linux; Android 13; CUBOT P80) Chrome/120.0.0.0 Mobile Safari/537.36",
                json!({ "browser": "Chrome 120.0.0.0", "os": "Android 13", "device": "Mobile" }),
            ),
            ("Node.js/24.1.0", json!({ "browser": "Node.js 24.1.0" })),
        ];

        for (agent, context) in cases {
            assert_eq!(diagnostics(&json!({ "user_agent": agent }))["context"], context, "{agent}");
        }

        assert!(diagnostics(&json!({ "user_agent": ["bingbot"] })).is_empty());
        assert!(diagnostics(&json!(["bingbot"])).is_empty());
        assert_eq!(bot_name(&format!("{}bot", "x ".repeat(200))), None);
    }
}
