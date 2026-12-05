//! Pretty-print whole JSON documents embedded in transcript messages.

/// Formats a complete object or array with two-space indentation in input key order.
/// Scalars and incomplete documents stay ordinary transcript text.
pub fn pretty_json_document(source: &str) -> Option<String> {
    let source = source.trim();
    if !source.starts_with(['{', '[']) {
        return None;
    }
    let document: serde_json::Value = serde_json::from_str(source).ok()?;
    serde_json::to_string_pretty(&document).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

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
