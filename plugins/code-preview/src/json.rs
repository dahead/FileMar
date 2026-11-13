//! JSON: pretty-printed when the whole file was read and parses, then colored – keys, strings, numbers, `true` /
//! `false` / `null`, the punctuation dimmer.

use crate::doc::Builder;
use filemar_plugin_api::{DocLine, SpanStyle};

/// `text` indented by serde_json, or `None` when it is no valid JSON (JSON with comments, a cut file).
pub fn pretty(text: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    serde_json::to_string_pretty(&value).ok()
}

pub fn colored(text: &str) -> Vec<DocLine> {
    let mut b = Builder::new();
    let bytes = text.as_bytes();
    let (mut i, mut start) = (0, 0);
    let flush = |b: &mut Builder, from: usize, to: usize, style: SpanStyle| {
        if to > from {
            b.push(&text[from..to], style);
        }
    };
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                flush(&mut b, start, i, SpanStyle::Secondary);
                let mut j = i + 1;
                while j < bytes.len() && bytes[j] != b'"' {
                    j += if bytes[j] == b'\\' { 2 } else { 1 };
                }
                let end = (j + 1).min(bytes.len());
                let key = text[end..].trim_start().starts_with(':');
                flush(&mut b, i, end, if key { SpanStyle::Keyword } else { SpanStyle::String });
                i = end;
                start = i;
            }
            b'-' | b'0'..=b'9' => {
                flush(&mut b, start, i, SpanStyle::Secondary);
                let mut j = i + 1;
                while j < bytes.len() && matches!(bytes[j], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-') {
                    j += 1;
                }
                flush(&mut b, i, j, SpanStyle::Number);
                i = j;
                start = i;
            }
            b't' | b'f' | b'n'
                if text[i..].starts_with("true") || text[i..].starts_with("false") || text[i..].starts_with("null") =>
            {
                flush(&mut b, start, i, SpanStyle::Secondary);
                let len = if text[i..].starts_with("false") { 5 } else { 4 };
                flush(&mut b, i, i + len, SpanStyle::Accent);
                i += len;
                start = i;
            }
            _ => i += 1,
        }
    }
    flush(&mut b, start, bytes.len(), SpanStyle::Secondary);
    b.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_values_and_punctuation() {
        let text = pretty(r#"{"a":[1,true,"x"]}"#).unwrap();
        let lines = colored(&text);
        assert_eq!(lines[1].spans[1], ("\"a\"".to_owned(), SpanStyle::Keyword));
        assert_eq!(lines[2].spans[1], ("1".to_owned(), SpanStyle::Number));
        assert_eq!(lines[3].spans[1], ("true".to_owned(), SpanStyle::Accent));
        assert_eq!(lines[4].spans[1], ("\"x\"".to_owned(), SpanStyle::String));
        assert!(pretty("{ // comment\n}").is_none());
    }
}
