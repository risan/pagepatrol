//! Shows the stack of a sample with the places of the original source, from the stored source maps.

use std::collections::BTreeMap;
use std::ops::Range;

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};
use url::Url;

use super::source_map::{Original, Place, SourceMap, is_asset};
use crate::app::App;

const MAX_MAPS: usize = 6;
/// Far more than the stacks of an app name. Each one is compared with every entry of the map.
const MAX_PLACES: usize = 200;
const MAX_TRACE: usize = 65_536;
const MAX_PLACE: i64 = 9_007_199_254_740_991;

struct Frame<'a> {
    text: &'a str,
    /// Where the location is in the text, and what it names.
    place: Option<(Range<usize>, String, Place)>,
}

/// One script of one release, and the places in it that the stacks name.
struct Wanted {
    release: String,
    asset: String,
    places: Vec<Place>,
}

/// None when the map could not be read. A script without a map has no places.
type Found = Option<BTreeMap<Place, Original>>;

/// Path and query of a location in a stack.
fn asset_path(location: &str) -> Option<String> {
    let url = Url::parse("https://local.invalid").ok()?.join(location).ok()?;

    if !matches!(url.scheme(), "https" | "http") {
        return None;
    }

    Some(match url.query() {
        Some(query) => format!("{}?{query}", url.path()),
        None => url.path().to_string(),
    })
}

/// `12` off the end of `…:12`, with its colon.
fn number_at_end(text: &str) -> Option<(&str, i64)> {
    let (rest, digits) = text.rsplit_once(':')?;
    let number = digits.parse().ok().filter(|_| digits.bytes().all(|byte| byte.is_ascii_digit()))?;

    (1..=MAX_PLACE).contains(&number).then_some((rest, number))
}

/// The location at the end of a line, as V8 (`at name (location:1:2)`), Firefox and WebKit (`name@location:1:2`) write
/// it. Only a whole http(s) address or an absolute path counts. Gives it without its numbers, its range in the line with
/// them, and the numbers.
fn location_in(line: &str) -> Option<(&str, Range<usize>, Place)> {
    let is_space = |c: char| c.is_whitespace() || c == '\u{feff}';
    let text = line.trim_end_matches(is_space);
    let text = text.strip_suffix(')').unwrap_or(text);
    let end = text.len();
    let (text, column) = number_at_end(text)?;
    let (text, line_number) = number_at_end(text)?;
    let is_location = |location: &str| {
        let path = match location.strip_prefix("https://").or_else(|| location.strip_prefix("http://")) {
            Some(rest) => return rest.find('/').is_some_and(|index| index > 0),
            None => location,
        };

        path.starts_with('/') && !path.starts_with("//")
    };
    // The last word starts after a space or a bracket.
    let start = text
        .rfind(|c| is_space(c) || c == '(' || c == ')')
        .map_or(0, |index| index + text[index..].chars().next().map_or(0, char::len_utf8));
    let (before, word) = text.split_at(start);
    let first = before.trim_start_matches(is_space);
    let at = first.strip_prefix("at").filter(|rest| rest.starts_with(is_space));

    if let Some(name) = at {
        let is_name = matches!(name.trim_matches(is_space), "" | "async")
            || name.strip_suffix('(').is_some_and(|name| !name.contains(['(', ')']));

        return (is_name && is_location(word)).then_some((word, start..end, (line_number, column)));
    }

    if first.is_empty() && is_location(word) {
        return Some((word, start..end, (line_number, column)));
    }

    // A label, which can have spaces, up to the first @.
    let (label, location) = text.split_once('@')?;
    let is_label = !label.contains(':') && !label.trim_start_matches(is_space).starts_with('/');
    let is_whole = !location.contains(|c| is_space(c) || c == '(' || c == ')');

    (is_label && is_whole && is_location(location)).then_some((location, label.len() + 1..end, (line_number, column)))
}

fn frames(stack: &str) -> Vec<Frame<'_>> {
    stack
        .split('\n')
        .map(|text| {
            let place = location_in(text)
                .and_then(|(location, range, place)| Some((range, asset_path(location)?, place)))
                .filter(|(_, asset, _)| is_asset(asset));

            Frame { text, place }
        })
        .collect()
}

fn read_map(connection: &Connection, project: i64, wanted: Wanted) -> rusqlite::Result<Found> {
    // Borrows the text from SQLite, so a map of a megabyte is in memory once.
    connection
        .prepare(
            "SELECT payload FROM source_maps JOIN projects ON projects.id = project_id
             WHERE project_id = ? AND release = ? AND asset = ?",
        )?
        .query_row((project, &wanted.release, &wanted.asset), |row| {
            let payload = row.get_ref(0)?.as_str().unwrap_or_default();

            Ok(SourceMap::parse(payload, &wanted.asset).and_then(|map| map.find(wanted.places.into_iter())).ok())
        })
        .optional()
        .map(|found| found.unwrap_or_else(|| Some(BTreeMap::new())))
}

/// The stack with every place that a map knows, or None when it gets too long.
fn render(frames: &[Frame], release: &str, maps: &BTreeMap<(String, String), Found>) -> Option<String> {
    let mut text = String::new();

    for (index, frame) in frames.iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }

        let original = frame.place.as_ref().and_then(|(range, asset, place)| {
            let found = maps.get(&(release.to_string(), asset.clone()))?.as_ref()?.get(place)?;

            Some((range, found))
        });

        match original {
            Some((range, original)) => {
                text.push_str(&frame.text[..range.start]);
                text.push_str(&original.location);
                text.push_str(&frame.text[range.end..]);

                if let Some(name) = &original.name {
                    text.push_str(&format!(" [{name}]"));
                }
            }
            None => text.push_str(frame.text),
        }

        if text.len() > MAX_TRACE {
            return None;
        }
    }

    Some(text)
}

/// The address without its query, which can hold secrets.
fn safe_url(url: &str) -> Option<String> {
    let url = Url::parse(url).ok().filter(|url| matches!(url.scheme(), "https" | "http"))?;

    Some(format!("{}{}", url.origin().ascii_serialization(), url.path()))
}

/// The samples of [`super::issues::get`] with only what an assistant needs: `ts`, `release`, `environment`, `stack`,
/// `context`, `breadcrumbs` and `url`. With a release also `mapped_stack`, null when nothing could be mapped, and
/// `map_lookup_failed`.
pub async fn sample_details(app: &App, project: i64, samples: &[Value]) -> rusqlite::Result<Vec<Value>> {
    let mut wanted: Vec<Wanted> = Vec::new();
    let mut cut = vec![false; samples.len()];

    for (sample, cut) in samples.iter().zip(&mut cut) {
        let (Some(stack), Some(release)) = (sample["data"]["stack"].as_str(), sample["release"].as_str()) else {
            continue;
        };

        for (_, asset, place) in frames(stack).into_iter().filter_map(|frame| frame.place) {
            match wanted.iter().position(|known| known.release == release && known.asset == asset) {
                Some(index) => {
                    let places = &mut wanted[index].places;

                    if places.contains(&place) {
                        continue;
                    }

                    if places.len() < MAX_PLACES {
                        places.push(place);
                    } else {
                        *cut = true;
                    }
                }
                None if wanted.len() < MAX_MAPS => {
                    wanted.push(Wanted { release: release.to_string(), asset, places: vec![place] });
                }
                None => {}
            }
        }
    }

    let maps = if wanted.is_empty() {
        BTreeMap::new()
    } else {
        // One map after the other, so only one is in memory.
        app.db
            .report(move |connection| {
                wanted
                    .into_iter()
                    .map(|wanted| {
                        let key = (wanted.release.clone(), wanted.asset.clone());

                        Ok((key, read_map(connection, project, wanted)?))
                    })
                    .collect()
            })
            .await?
    };

    Ok(samples.iter().zip(cut).map(|(sample, cut)| details(sample, &maps, cut)).collect())
}

/// `cut` is for a sample with more places than were looked up.
fn details(sample: &Value, maps: &BTreeMap<(String, String), Found>, cut: bool) -> Value {
    let mut details = Map::new();
    let stack = sample["data"]["stack"].as_str();

    for name in ["ts", "release", "environment"] {
        details.insert(name.to_string(), sample[name].clone());
    }

    details.insert("stack".to_string(), stack.into());

    for name in ["context", "breadcrumbs"] {
        if let Some(value) = sample.get(name) {
            details.insert(name.to_string(), value.clone());
        }
    }

    if let Some(url) = sample["data"]["url"].as_str().and_then(safe_url) {
        details.insert("url".to_string(), url.into());
    }

    if let (Some(stack), Some(release)) = (stack, sample["release"].as_str()) {
        let frames = frames(stack);
        let mapped = render(&frames, release, maps);
        let is_missing = frames
            .iter()
            .filter_map(|frame| frame.place.as_ref())
            .any(|(_, asset, _)| maps.get(&(release.to_string(), asset.clone())).is_none_or(Option::is_none));

        details.insert("map_lookup_failed".to_string(), (cut || is_missing || mapped.is_none()).into());
        details.insert("mapped_stack".to_string(), mapped.filter(|mapped| mapped != stack).into());
    }

    details.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(line: &str) -> Option<(String, Place)> {
        frames(line).remove(0).place.map(|(_, asset, place)| (asset, place))
    }

    #[test]
    fn reads_the_location_of_each_kind_of_stack() {
        for line in [
            "    at minified (https://example.test/app.js?v=2:3:14)",
            "    at https://example.test/app.js?v=2:3:14",
            "at async load (/app.js?v=2:3:14)",
            "at async /app.js?v=2:3:14",
            "at new Cart (/app.js?v=2:3:14)  ",
            "minified@https://example.test/app.js?v=2:3:14",
            "render/onClick@/app.js?v=2:3:14",
            "module code@/app.js?v=2:3:14",
            "setup/<@/app.js?v=2:3:14",
            "/app.js?v=2:3:14",
        ] {
            assert_eq!(asset(line), Some(("/app.js?v=2".to_string(), (3, 14))), "{line}");
        }

        assert_eq!(asset("/assets/@/app.js:1:1").unwrap().0, "/assets/@/app.js");
    }

    #[test]
    fn leaves_other_lines_alone() {
        for location in [
            "file:///tmp/app.js",
            "chrome-extension://extension-id/app.js",
            "bundle/app.js",
            "https://shop.test/a(dir)/app.js",
            "//remote.test/app.js",
        ] {
            for line in [format!("at {location}:1:1"), format!("at fn ({location}:1:1)"), format!("fn@{location}:1:1")]
            {
                assert_eq!(asset(&line), None, "{line}");
            }
        }

        for line in
            ["", "Error: x", "at native", "at Array.map (<anonymous>)", "at /app.js:0:1", "at /app.js:1", "é:1:1"]
        {
            assert_eq!(asset(line), None, "{line}");
        }

        assert_eq!(asset(&format!("at {}broken", " ".repeat(6000))), None);
        assert_eq!(asset("/app.js:1:99999999999999999999"), None);
    }
}
