//! Which client an app sends with.

use serde_json::{Map, Value};

/// The version of the client in this repository. Raise it with each new one, or apps with the new one show as old.
pub const LATEST: &str = "0.7.1";

/// 1.2.3 is 1002003, so that SQL can compare versions.
fn number_of(text: &str) -> Option<i64> {
    let mut parts = text.split('.');
    let mut number = 0;

    for _ in 0..3 {
        let part = parts.next().filter(|part| (1..=3).contains(&part.len()))?;

        if !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }

        number = number * 1000 + part.parse::<i64>().ok()?;
    }

    parts.next().is_none().then_some(number)
}

fn latest() -> i64 {
    number_of(LATEST).expect("a version")
}

/// From the `sdk` of a batch. Anyone can send one, so a version that does not exist yet does not count: it would hide
/// that the app has an old client.
pub fn client_number(sdk: &str) -> Option<i64> {
    number_of(sdk.strip_prefix("ooops-js/")?).filter(|number| *number <= latest())
}

pub fn add_client(project: &mut Map<String, Value>) {
    let number = project.get("client").and_then(Value::as_i64);
    let text = number.map(|n| format!("{}.{}.{}", n / 1_000_000, n / 1000 % 1000, n % 1000));

    project.insert("client".to_string(), text.into());
    project.insert("client_outdated".to_string(), number.is_some_and(|number| number < latest()).into());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_client_is_the_one_in_this_repository() {
        let package: Value = serde_json::from_str(include_str!("../../client/package.json")).unwrap();

        assert_eq!(package["version"], LATEST);
    }
}
