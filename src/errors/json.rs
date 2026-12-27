//! Reads JSON the way the old JavaScript did, and turns rows into JSON.

use std::collections::HashMap;

use axum::body::Bytes;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, Params, Row};
use serde::de::IgnoredAny;
use serde_json::value::RawValue;
use serde_json::{Map, Value};

/// The text of a body. JavaScript cuts an emoji in half without a word, and serde_json refuses the half that is left,
/// so it becomes the replacement character.
pub fn text_of(body: Bytes) -> String {
    // A byte order mark says nothing, and serde_json refuses it.
    let mut bytes =
        String::from_utf8_lossy(body.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&body)).into_owned().into_bytes();

    drop(body);

    let mut at = 0;

    while let Some(offset) = bytes[at..].iter().position(|byte| *byte == b'\\') {
        at += offset;

        match unit_at(&bytes, at) {
            None => at += 2,
            Some(0xd800..=0xdbff) if matches!(unit_at(&bytes, at + 6), Some(0xdc00..=0xdfff)) => at += 12,
            Some(0xd800..=0xdfff) => {
                bytes[at + 2..at + 6].copy_from_slice(b"fffd");
                at += 6;
            }
            Some(_) => at += 6,
        }

        at = at.min(bytes.len());
    }

    String::from_utf8(bytes).expect("only ASCII was changed")
}

/// The number of a `\u1234` that starts at `at`.
fn unit_at(bytes: &[u8], at: usize) -> Option<u32> {
    let digits = bytes.get(at..at + 6)?.strip_prefix(b"\\u")?;

    digits.iter().try_fold(0, |unit, digit| Some(unit * 16 + (*digit as char).to_digit(16)?))
}

pub enum NotFields {
    BadJson,
    NotAnObject,
}

/// The fields of a JSON object, still as text. A field is only decoded when it is asked for.
#[derive(Default)]
pub struct Fields<'a>(HashMap<String, &'a RawValue>);

impl<'a> Fields<'a> {
    pub fn of(text: &'a str) -> Result<Fields<'a>, NotFields> {
        serde_json::from_str(text).map(Fields).map_err(|_| match serde_json::from_str::<IgnoredAny>(text) {
            Ok(_) => NotFields::NotAnObject,
            Err(_) => NotFields::BadJson,
        })
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub fn raw(&self, name: &str) -> Option<&'a str> {
        self.0.get(name).map(|raw| raw.get())
    }

    /// Null when it is missing.
    pub fn value(&self, name: &str) -> Value {
        self.raw(name).and_then(|raw| serde_json::from_str(raw).ok()).unwrap_or(Value::Null)
    }

    pub fn text(&self, name: &str) -> Option<String> {
        match self.value(name) {
            Value::String(text) => Some(text),
            _ => None,
        }
    }
}

/// JavaScript has one kind of number, so 3.0 is a whole number too.
pub fn integer_from(value: &Value, min: i64, max: i64) -> Option<i64> {
    value
        .as_f64()
        .filter(|number| number.fract() == 0.0 && (min as f64..=max as f64).contains(number))
        .map(|number| number as i64)
}

/// The length as the client counts it.
pub fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// At most `max` units, without half an emoji at the end.
pub fn cut(text: &str, max: usize) -> &str {
    let mut length = 0;

    for (index, character) in text.char_indices() {
        length += character.len_utf16();

        if length > max {
            return &text[..index];
        }
    }

    text
}

/// A row as an object with the names of its columns.
pub fn object(row: &Row) -> rusqlite::Result<Map<String, Value>> {
    let mut object = Map::new();

    for (index, name) in row.as_ref().column_names().enumerate() {
        let value = match row.get_ref(index)? {
            ValueRef::Integer(number) => number.into(),
            ValueRef::Real(number) => number.into(),
            ValueRef::Text(text) => String::from_utf8_lossy(text).into(),
            ValueRef::Null | ValueRef::Blob(_) => Value::Null,
        };

        object.insert(name.to_string(), value);
    }

    Ok(object)
}

pub fn objects(connection: &Connection, sql: &str, params: impl Params) -> rusqlite::Result<Vec<Map<String, Value>>> {
    connection.prepare(sql)?.query_map(params, object)?.collect()
}

/// SQLite has no booleans.
pub fn make_flag(object: &mut Map<String, Value>, name: &str) {
    if let Some(value) = object.get_mut(name) {
        *value = Value::Bool(*value == 1);
    }
}

/// Turns a column that holds JSON into that JSON.
pub fn make_json(object: &mut Map<String, Value>, name: &str) {
    if let Some(value) = object.get_mut(name) {
        *value = value.as_str().and_then(|text| serde_json::from_str(text).ok()).unwrap_or(Value::Null);
    }
}

pub fn names(json: &str) -> Vec<String> {
    serde_json::from_str(json).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_an_emoji_becomes_the_replacement_character() {
        for (body, text) in [
            (r#""a\ud83d""#, "a\u{fffd}"),
            (r#""\ude00b""#, "\u{fffd}b"),
            (r#""\ud83d\ud83d\ude00""#, "\u{fffd}😀"),
            (r#""\\ud83d""#, r"\ud83d"),
            (r#""\n\u00e9""#, "\né"),
        ] {
            let read = text_of(Bytes::from(body));

            assert_eq!(serde_json::from_str::<String>(&read).unwrap(), text, "{body}");
        }

        assert_eq!(text_of(Bytes::from_static(b"\xef\xbb\xbf{}")), "{}");
        assert_eq!(text_of(Bytes::from_static(b"\\")), "\\");
        assert_eq!(text_of(Bytes::from_static(b"\\u12")), "\\u12");
        assert_eq!(text_of(Bytes::from_static(b"a\xffb")), "a\u{fffd}b");
    }

    #[test]
    fn broken_json_is_told_from_another_shape() {
        for text in ["[1]", "3", "null"] {
            assert!(matches!(Fields::of(text), Err(NotFields::NotAnObject)), "{text}");
        }

        for text in ["", "[1", "{", "3 4"] {
            assert!(matches!(Fields::of(text), Err(NotFields::BadJson)), "{text}");
        }
    }

    #[test]
    fn lengths_are_those_of_javascript() {
        assert_eq!(units("a😀"), 3);
        assert_eq!(cut("a😀b", 2), "a");
        assert_eq!(cut("a😀b", 3), "a😀");
    }
}
