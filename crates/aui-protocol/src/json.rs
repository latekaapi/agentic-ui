//! Pretty-print whole JSON documents embedded in transcript messages.

use serde::de::{Deserializer as _, MapAccess, Visitor};
use serde_json::ser::{Formatter, PrettyFormatter};
use serde_json::value::RawValue;

/// Formats a complete object or array, preserving member order, duplicate keys,
/// and the original spelling of numbers and strings. Scalars and incomplete
/// documents stay ordinary transcript text.
pub fn pretty_json_document(source: &str) -> Option<String> {
    let source = source.trim();
    if !source.starts_with(['{', '[']) {
        return None;
    }
    let mut output = Vec::with_capacity(source.len());
    write_value(source, 0, &mut PrettyFormatter::new(), &mut output)?;
    String::from_utf8(output).ok()
}

// A JSON object can contain repeated keys. Read each pair in source order
// and borrow both tokens so escaped member names survive display and copy.
struct Members;

impl<'de> Visitor<'de> for Members {
    type Value = Vec<(&'de RawValue, &'de RawValue)>;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a JSON object")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
        let mut members = Vec::new();
        while let Some(pair) = map.next_entry()? {
            members.push(pair);
        }
        Ok(members)
    }
}

fn write_value(source: &str, depth: usize, fmt: &mut PrettyFormatter<'_>, out: &mut Vec<u8>) -> Option<()> {
    if depth > 128 {
        return None;
    }
    match source.as_bytes().first()? {
        b'{' => {
            let mut parser = serde_json::Deserializer::from_str(source);
            let members = parser.deserialize_map(Members).ok()?;
            parser.end().ok()?;
            fmt.begin_object(out).ok()?;
            for (i, (key, value)) in members.into_iter().enumerate() {
                fmt.begin_object_key(out, i == 0).ok()?;
                fmt.write_raw_fragment(out, key.get()).ok()?;
                fmt.end_object_key(out).ok()?;
                fmt.begin_object_value(out).ok()?;
                write_value(value.get(), depth + 1, fmt, out)?;
                fmt.end_object_value(out).ok()?;
            }
            fmt.end_object(out).ok()
        }
        b'[' => {
            let entries: Vec<&RawValue> = serde_json::from_str(source).ok()?;
            fmt.begin_array(out).ok()?;
            for (i, value) in entries.into_iter().enumerate() {
                fmt.begin_array_value(out, i == 0).ok()?;
                write_value(value.get(), depth + 1, fmt, out)?;
                fmt.end_array_value(out).ok()?;
            }
            fmt.end_array(out).ok()
        }
        _ => fmt.write_raw_fragment(out, source).ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_keeps_duplicate_keys_and_scalar_spellings() {
        let document = r#"{"\u0061":-0,"a":1.00e+02,"a":[123456789012345678901234567890,"\u0062"]}"#;
        let expected = r#"{
  "\u0061": -0,
  "a": 1.00e+02,
  "a": [
    123456789012345678901234567890,
    "\u0062"
  ]
}"#;
        assert_eq!(pretty_json_document(document).as_deref(), Some(expected));
    }

    #[test]
    fn object_pretty_prints_with_two_spaces() {
        let out = pretty_json_document(r#"{"b":1,"a":[1,2]}"#).expect("an object");
        assert_eq!(out, "{\n  \"b\": 1,\n  \"a\": [\n    1,\n    2\n  ]\n}");
    }

    #[test]
    fn empty_containers_stay_compact() {
        assert_eq!(pretty_json_document("{}").as_deref(), Some("{}"));
        assert_eq!(pretty_json_document("[]").as_deref(), Some("[]"));
        assert_eq!(
            pretty_json_document("  [1, 2]\n").as_deref(),
            Some("[\n  1,\n  2\n]")
        );
    }

    #[test]
    fn rejects_non_documents_and_partial_json() {
        assert_eq!(pretty_json_document("42"), None, "bare number");
        assert_eq!(pretty_json_document("\"hi\""), None, "bare string");
        assert_eq!(pretty_json_document("null"), None, "null");
        assert_eq!(pretty_json_document("true"), None, "bool");
        assert_eq!(pretty_json_document(r#"{"a":1"#), None, "partial object");
        assert_eq!(pretty_json_document(r#"{"a":}"#), None, "missing value");
        assert_eq!(pretty_json_document(r#"{"a":1} trailing"#), None, "trailing text");
        assert_eq!(pretty_json_document(r#"{"a":01}"#), None, "bad number");
        assert_eq!(pretty_json_document("just prose"), None, "prose");
        assert_eq!(pretty_json_document("  \n "), None, "blank");
    }
}
