//! Reads source maps. The encoded mappings are walked from start to end and never turned into a table: that would take
//! many times the size of the map.

use std::borrow::Cow;
use std::collections::BTreeMap;

use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

const MAX_SEGMENTS: usize = 500_000;
const MAX_ASSET: usize = 1024;
/// For all places of one map together. A small map can hold one very long name that every frame shows.
const MAX_PLACES_BYTES: usize = 256 * 1024;

#[derive(Debug)]
pub struct Invalid;

/// A string that points into the text of the map when it can.
#[derive(Deserialize, Serialize)]
#[serde(transparent)]
struct Text<'a>(#[serde(borrow)] Cow<'a, str>);

/// Only what a lookup needs, in the order that is stored. Everything else in a map is dropped, above all the source
/// code in `sourcesContent`.
#[derive(Deserialize, Serialize)]
pub struct SourceMap<'a> {
    version: u32,
    #[serde(borrow)]
    sources: Vec<Text<'a>>,
    names: Vec<Text<'a>>,
    mappings: Cow<'a, str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<Cow<'a, str>>,
    #[serde(rename = "sourceRoot", skip_serializing_if = "Option::is_none")]
    source_root: Option<Cow<'a, str>>,
    /// A map of maps, which is not supported.
    #[serde(skip_serializing)]
    sections: Option<IgnoredAny>,
}

/// One entry of the mappings: a generated column, and maybe where it comes from.
#[derive(Clone, Copy)]
struct Segment {
    line: i64,
    column: i64,
    source: Option<Source>,
}

#[derive(Clone, Copy)]
struct Source {
    index: usize,
    line: i64,
    column: i64,
    name: Option<usize>,
}

/// Where a place in the generated code comes from.
#[derive(Debug, PartialEq)]
pub struct Original {
    /// `src/cart.ts:12:5`
    pub location: String,
    pub name: Option<String>,
}

/// Generated line and column, both from 1, as a stack has them.
pub type Place = (i64, i64);

/// Whether maps can be stored for this path: absolute on its site, with its query.
pub fn is_asset(asset: &str) -> bool {
    asset.len() > 1
        && asset.len() <= MAX_ASSET
        && asset.starts_with('/')
        && !asset.starts_with("//")
        && !asset.contains(|c: char| c == '#' || c.is_whitespace())
}

impl<'a> SourceMap<'a> {
    /// The map in `text`, checked, for the script at `asset`.
    pub fn parse(text: &'a str, asset: &str) -> Result<SourceMap<'a>, Invalid> {
        let map: SourceMap = serde_json::from_str(text).map_err(|_| Invalid)?;

        if map.version != 3 || map.sections.is_some() {
            return Err(Invalid);
        }

        if let Some(file) = &map.file {
            let path = asset.split('?').next().unwrap_or_default();
            let name = decode(path.rsplit('/').next().unwrap_or_default());

            if name.as_deref() != Some(file.rsplit('/').next().unwrap_or_default()) {
                return Err(Invalid);
            }
        }

        Ok(map)
    }

    /// Checks every entry of the mappings.
    pub fn check(&self) -> Result<(), Invalid> {
        self.walk(|_| {})
    }

    /// Where the wanted places come from. One without an answer is left out.
    pub fn find(&self, places: impl Iterator<Item = Place>) -> Result<BTreeMap<Place, Original>, Invalid> {
        let mut wanted: BTreeMap<Place, Option<Segment>> = places.map(|place| (place, None)).collect();

        self.walk(|segment| {
            let column = segment.column + 1;

            for ((_, wanted), best) in wanted.range_mut((segment.line + 1, column)..=(segment.line + 1, i64::MAX)) {
                // The nearest entry at or before the wanted column. Of two at one column, the first one when it is
                // the wanted column itself, else the last one.
                let is_better = best.is_none_or(|best| {
                    segment.column > best.column || (segment.column == best.column && column < *wanted)
                });

                if is_better {
                    *best = Some(segment);
                }
            }
        })?;

        let mut size = 0;
        let mut found = BTreeMap::new();

        for (place, segment) in wanted {
            let Some(source) = segment.and_then(|segment| segment.source) else {
                continue;
            };
            let path = self.path(source.index);
            let name = source.name.map(|index| self.names[index].0.to_string());

            size += path.len() + name.as_ref().map_or(0, String::len);

            if size > MAX_PLACES_BYTES {
                return Err(Invalid);
            }

            let location = format!("{path}:{}:{}", source.line + 1, source.column + 1);

            found.insert(place, Original { location, name });
        }

        Ok(found)
    }

    /// The path of a source below the source root.
    fn path(&self, index: usize) -> String {
        let source = &*self.sources[index].0;
        let root = self.source_root.as_deref().unwrap_or_default();

        if root.is_empty() || source.contains("://") || source.starts_with("//") {
            return source.to_string();
        }

        let after_scheme = root.find("://").map_or(0, |index| index + 3);
        let origin = match after_scheme {
            0 => "",
            start => &root[..root[start..].find('/').map_or(root.len(), |index| start + index)],
        };

        if source.starts_with('/') {
            return format!("{origin}{source}");
        }

        let folder = root[origin.len()..].trim_end_matches('/');
        let is_absolute = !origin.is_empty() || root.starts_with('/');
        let mut parts: Vec<&str> = Vec::new();

        for part in folder.split('/').chain(source.split('/')) {
            match part {
                "" | "." => {}
                ".." if parts.last().is_some_and(|last| *last != "..") => {
                    parts.pop();
                }
                ".." if is_absolute => {}
                part => parts.push(part),
            }
        }

        format!("{origin}{}{}", if is_absolute { "/" } else { "" }, parts.join("/"))
    }

    /// Calls `visit` with each entry, in the order of the mappings. An entry that no reader could use is an error.
    fn walk(&self, mut visit: impl FnMut(Segment)) -> Result<(), Invalid> {
        let bytes = self.mappings.as_bytes();
        // Generated column, source, original line, original column, name. Each is written as the change since the
        // last one. Only the generated column starts again on a new line.
        let mut at = [0i64; 5];
        let mut line = 0;
        let mut field = 0;
        let mut shift = 0;
        let mut value = 0u32;
        let mut segments = 0;
        // Empty lines count too, or a map of only separators would have no limit.
        let mut separators = 0;

        for index in 0..=bytes.len() {
            let byte = bytes.get(index).copied();

            if matches!(byte, None | Some(b',' | b';')) {
                let after_comma = index > 0 && bytes[index - 1] == b',';
                let is_empty = field == 0 && byte != Some(b',') && !after_comma;

                segments += usize::from(!is_empty);
                separators += usize::from(byte.is_some());

                if shift != 0
                    || (!is_empty && !matches!(field, 1 | 4 | 5))
                    || segments > MAX_SEGMENTS
                    || separators > MAX_SEGMENTS
                {
                    return Err(Invalid);
                }

                if !is_empty {
                    let source = (field > 1).then(|| Source {
                        index: at[1] as usize,
                        line: at[2],
                        column: at[3],
                        name: (field == 5).then_some(at[4] as usize),
                    });

                    visit(Segment { line, column: at[0], source });
                }

                if byte == Some(b';') {
                    at[0] = 0;
                    line += 1;
                }

                field = 0;
                continue;
            }

            let digit = byte.and_then(digit).ok_or(Invalid)?;

            if field >= 5 || shift > 30 || (shift == 30 && digit > 3) {
                return Err(Invalid);
            }

            value |= (digit & 31) << shift;

            if digit & 32 != 0 {
                shift += 5;
                continue;
            }

            let change = i64::from(value >> 1) * if value & 1 == 1 { -1 } else { 1 };
            let next = at[field] + change;
            let limit = match field {
                1 => self.sources.len() as i64 - 1,
                4 => self.names.len() as i64 - 1,
                _ => i64::from(i32::MAX),
            };

            // 1 is a negative zero.
            if value == 1 || !(0..=limit).contains(&next) {
                return Err(Invalid);
            }

            at[field] = next;
            field += 1;
            shift = 0;
            value = 0;
        }

        Ok(())
    }
}

fn digit(byte: u8) -> Option<u32> {
    Some(
        match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        }
        .into(),
    )
}

/// Undoes the `%20` of an address. None when that is broken.
fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();

    while let Some((first, after)) = rest.split_first() {
        rest = after;

        if *first != b'%' {
            bytes.push(*first);
            continue;
        }

        let digits = std::str::from_utf8(rest.get(..2)?).ok()?;

        if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }

        bytes.push(u8::from_str_radix(digits, 16).ok()?);
        rest = &rest[2..];
    }

    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(mappings: &str) -> String {
        format!(
            r#"{{"version":3,"sources":["../src/checkout.ts"],"names":["calculateTotal"],"mappings":"{mappings}"}}"#
        )
    }

    fn find(text: &str, place: Place) -> Option<Original> {
        SourceMap::parse(text, "/app.js").unwrap().find([place].into_iter()).unwrap().remove(&place)
    }

    fn location(text: &str, place: Place) -> Option<String> {
        find(text, place).map(|original| original.location)
    }

    #[test]
    fn finds_the_nearest_entry_at_or_before_the_column() {
        assert_eq!(
            find(&map("AAAAA"), (1, 1)),
            Some(Original { location: "../src/checkout.ts:1:1".to_string(), name: Some("calculateTotal".to_string()) })
        );
        assert_eq!(location(&map("AAAAA"), (2, 1)), None);
        // One entry at column 1 (from 0), for original column 3.
        assert_eq!(location(&map("CAAG"), (1, 1)), None);
        assert_eq!(location(&map("CAAG"), (1, 2)).unwrap(), "../src/checkout.ts:1:4");
        assert_eq!(location(&map("CAAG"), (1, 900)).unwrap(), "../src/checkout.ts:1:4");
        // Lines 1 and 3; the original line moves on from entry to entry.
        assert_eq!(location(&map("AAAA;;AAEA"), (3, 5)).unwrap(), "../src/checkout.ts:3:1");
        assert_eq!(location(&map("AAAA;;AAEA"), (2, 5)), None);
        // An entry without a source ends the one before it.
        assert_eq!(location(&map("AAAA,E"), (1, 2)).unwrap(), "../src/checkout.ts:1:1");
        assert_eq!(location(&map("AAAA,E"), (1, 3)), None);
        // Columns 4 and 2, out of order.
        assert_eq!(location(&map("IAAA,FACA"), (1, 4)).unwrap(), "../src/checkout.ts:2:1");
        assert_eq!(location(&map("IAAA,FACA"), (1, 5)).unwrap(), "../src/checkout.ts:1:1");
        // Two at one column: the first for that column, the last after it.
        assert_eq!(location(&map("AAAA,AACA"), (1, 1)).unwrap(), "../src/checkout.ts:1:1");
        assert_eq!(location(&map("AAAA,AACA"), (1, 2)).unwrap(), "../src/checkout.ts:2:1");
    }

    #[test]
    fn checks_the_encoding_and_every_index() {
        let check = |mappings: &str| SourceMap::parse(&map(mappings), "/a.js").unwrap().check();

        for bad in [
            ",A",
            "A,,A",
            "A,",
            "A,;",
            "AA",
            "AAA",
            "AAAAAA",
            "B",
            "D",
            "g",
            "!",
            "ggggggE",
            "ggggggggA",
            "AAAD",
            "AACA;AAFA",
            "ACAA",
            "AAAAC",
            "C,F",
            "Ȁ",
        ] {
            assert!(check(bad).is_err(), "{bad}");
        }

        for good in ["", ";;", "C,D", "CAAA,DAAA", "A,CAAA;;AAAAA", "gBAAA,CAAC;AAAD", "AACA;AADA"] {
            assert!(check(good).is_ok(), "{good}");
        }

        assert!(check(&";".repeat(MAX_SEGMENTS + 1)).is_err());
        assert!(check(&";".repeat(MAX_SEGMENTS)).is_ok());
        assert!(check(&format!("A{}", ",A".repeat(MAX_SEGMENTS))).is_err());
        assert!(check(&format!("A{}", ",A".repeat(MAX_SEGMENTS - 1))).is_ok());
        assert!(check(&format!("{}ACAA", "AAAA,".repeat(280_000))).is_err());
        assert!(check(&format!("AAAA{}", ",CAAC".repeat(280_000))).is_ok());
    }

    #[test]
    fn a_map_belongs_to_the_script_that_it_names() {
        let named = |file: &str, asset: &str| {
            let text = format!(r#"{{"version":3,"sources":[],"names":[],"mappings":"","file":"{file}"}}"#);

            SourceMap::parse(&text, asset).is_ok()
        };

        assert!(named("Page.Cq123.js", "/_astro/Page.Cq123.js?v=2"));
        assert!(!named("Page.Cq123.js", "/_astro/Page.other.js"));
        assert!(named("cart v1.js", "/cart%20v1.js"));
        assert!(named("a+b.js", "/a+b.js"));
        assert!(named("résumé.js", "/r%C3%A9sum%C3%A9.js"));
        assert!(!named("x.js", "/bad%.js"));
    }

    #[test]
    fn refuses_what_is_not_a_plain_version_3_map() {
        for text in [
            "broken",
            "null",
            "{}",
            r#"{"version":2,"sources":[],"names":[],"mappings":""}"#,
            r#"{"version":3,"sources":[1],"names":[],"mappings":""}"#,
            r#"{"version":3,"sources":[],"names":[],"mappings":"","sections":[]}"#,
        ] {
            assert!(SourceMap::parse(text, "/a.js").is_err(), "{text}");
        }
    }

    #[test]
    fn sources_are_below_the_source_root() {
        let path = |root: &str, source: &str| {
            let text =
                format!(r#"{{"version":3,"sources":["{source}"],"names":[],"mappings":"AAAA","sourceRoot":"{root}"}}"#);

            location(&text, (1, 1)).unwrap().trim_end_matches(":1:1").to_string()
        };

        assert_eq!(path("", "../src/./a.ts"), "../src/./a.ts");
        assert_eq!(path("https://private.example/", "checkout.ts"), "https://private.example/checkout.ts");
        assert_eq!(path("https://private.example", "/a.ts"), "https://private.example/a.ts");
        assert_eq!(path("https://private.example/a/b", "../../../c.ts"), "https://private.example/c.ts");
        assert_eq!(path("src/app", "../lib/./a.ts"), "src/lib/a.ts");
        assert_eq!(path("src", "../../a.ts"), "../a.ts");
        assert_eq!(path("/src", "a.ts"), "/src/a.ts");
        assert_eq!(path("src", "webpack://shop/a.ts"), "webpack://shop/a.ts");
    }

    #[test]
    fn one_long_name_in_many_places_is_refused() {
        let text =
            format!(r#"{{"version":3,"sources":["a.ts"],"names":["{}"],"mappings":"AAAAA"}}"#, "n".repeat(60_000));
        let map = SourceMap::parse(&text, "/a.js").unwrap();

        assert!(map.find((1..=4).map(|column| (1, column))).is_ok());
        assert!(map.find((1..=5).map(|column| (1, column))).is_err());
    }
}
