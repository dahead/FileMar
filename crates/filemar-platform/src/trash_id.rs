//! Trash item ids as text, losslessly. A trash id is an `OsString` (Linux: the bytes of a `.trashinfo` path;
//! Windows: UTF-16 that need not be valid). Plugins get it as a UTF-8 string and hand it back to restore the item,
//! so every id needs a text form that decodes to exactly the same `OsString`: valid UTF-8 stays as it is,
//! anything else (and text that starts with [`ESCAPE`] itself) becomes [`ESCAPE`] followed by its code units in hex.
//! The platforms supply the code units (`width` hex digits each: 2 for bytes, 4 for UTF-16 units).

/// Starts the escaped form. Real ids are absolute paths (`/…`, `C:\…`, `\\…`), so they never start with it; one
/// that does is escaped too, which keeps the encoding unambiguous.
pub const ESCAPE: &str = "hex:";

/// The text form of an id whose code units are `units`; `utf8` is the id as UTF-8 when it is valid.
pub(crate) fn encode(utf8: Option<&str>, units: impl Iterator<Item = u16>, width: usize) -> String {
    if let Some(text) = utf8.filter(|t| !t.starts_with(ESCAPE)) {
        return text.to_owned();
    }
    let mut out = String::from(ESCAPE);
    for unit in units {
        out.push_str(&format!("{unit:0width$x}"));
    }
    out
}

/// What a text form stands for: the id as UTF-8, or its code units.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Decoded<'a> {
    Text(&'a str),
    Units(Vec<u16>),
}

/// Reads a text form made by [`encode`] with the same `width`; `None` when the escaped form is malformed.
pub(crate) fn decode(text: &str, width: usize) -> Option<Decoded<'_>> {
    let Some(hex) = text.strip_prefix(ESCAPE) else { return Some(Decoded::Text(text)) };
    if !hex.len().is_multiple_of(width) || !hex.is_ascii() {
        return None;
    }
    let units = (0..hex.len()).step_by(width).map(|i| u16::from_str_radix(&hex[i..i + width], 16).ok());
    units.collect::<Option<Vec<u16>>>().map(Decoded::Units)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_stays_text_and_the_rest_round_trips() {
        assert_eq!(encode(Some("/a/b.trashinfo"), std::iter::empty(), 2), "/a/b.trashinfo");
        assert_eq!(decode("/a/b.trashinfo", 2), Some(Decoded::Text("/a/b.trashinfo")));
        let raw = [b'/', 0xff, b'x'];
        let text = encode(None, raw.iter().map(|&b| u16::from(b)), 2);
        assert_eq!(text, "hex:2fff78");
        assert_eq!(decode(&text, 2), Some(Decoded::Units(vec![0x2f, 0xff, 0x78])));
        let wide = [0x43, 0xd800, 0x5c];
        let text = encode(None, wide.into_iter(), 4);
        assert_eq!(decode(&text, 4), Some(Decoded::Units(wide.to_vec())));
    }

    #[test]
    fn text_that_looks_escaped_is_escaped() {
        let text = encode(Some("hex:41"), "hex:41".bytes().map(u16::from), 2);
        assert_ne!(text, "hex:41");
        assert_eq!(decode(&text, 2), Some(Decoded::Units("hex:41".bytes().map(u16::from).collect())));
    }

    #[test]
    fn malformed_escapes_are_rejected() {
        assert_eq!(decode("hex:abc", 2), None);
        assert_eq!(decode("hex:zz", 2), None);
        assert_eq!(decode("hex:ä1", 2), None);
        assert_eq!(decode("hex:", 2), Some(Decoded::Units(Vec::new())));
    }
}
