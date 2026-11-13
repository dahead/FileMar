//! How a text file is stored – byte order mark, UTF-8 or Latin-1, Windows or Unix line breaks – and turning its bytes
//! into the text filemar edits (always `\n` line breaks) and back, so saving keeps the file's format.

/// The storage format of a text file; saving writes the text in the format it was read in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Format {
    /// Starts with the UTF-8 byte order mark.
    pub bom: bool,
    /// Not valid UTF-8: read as Latin-1 (every byte one character), written the same way.
    pub latin1: bool,
    /// Windows line breaks (`\r\n`).
    pub crlf: bool,
}

const BOM: &[u8] = b"\xEF\xBB\xBF";

/// The text of `bytes` and its format. `cut`: the bytes are only the beginning of the file, so a UTF-8 character
/// cut at their end does not make it Latin-1.
pub fn decode(bytes: &[u8], cut: bool) -> (String, Format) {
    let bom = bytes.starts_with(BOM);
    let body = if bom { &bytes[BOM.len()..] } else { bytes };
    let (text, latin1) = match std::str::from_utf8(body) {
        Ok(text) => (text.to_owned(), false),
        // A multi-byte character cut at the end of what was read is fine.
        Err(e) if cut && e.error_len().is_none() => (String::from_utf8_lossy(&body[..e.valid_up_to()]).into(), false),
        Err(_) => (body.iter().map(|&b| char::from(b)).collect(), true),
    };
    let crlf = text.contains("\r\n");
    let text = if crlf { text.replace("\r\n", "\n") } else { text };
    (text, Format { bom, latin1, crlf })
}

/// `text` (with `\n` line breaks) as the bytes of a file in `format`; the first character Latin-1 cannot hold is the
/// error.
pub fn encode(text: &str, format: Format) -> Result<Vec<u8>, char> {
    let text = text.replace("\r\n", "\n");
    let text = if format.crlf { text.replace('\n', "\r\n") } else { text };
    if format.latin1 {
        return text.chars().map(|c| u8::try_from(u32::from(c)).map_err(|_| c)).collect();
    }
    let mut bytes = Vec::with_capacity(text.len() + BOM.len());
    if format.bom {
        bytes.extend_from_slice(BOM);
    }
    bytes.extend_from_slice(text.as_bytes());
    Ok(bytes)
}

/// The format as the tab's bar shows it, in English (the caller translates the parts).
pub fn describe(format: Format) -> [&'static str; 2] {
    let encoding = match (format.latin1, format.bom) {
        (true, _) => "Western (Latin-1)",
        (false, true) => "UTF-8 with BOM",
        (false, false) => "UTF-8",
    };
    [encoding, if format.crlf { "Windows (CRLF)" } else { "Unix (LF)" }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_with_bom_and_crlf_round_trips() {
        let bytes = b"\xEF\xBB\xBFone\r\ntwo \xC3\xA4\r\n";
        let (text, format) = decode(bytes, false);
        assert_eq!(text, "one\ntwo ä\n");
        assert_eq!(format, Format { bom: true, latin1: false, crlf: true });
        assert_eq!(encode(&text, format).unwrap(), bytes);
    }

    #[test]
    fn latin1_round_trips_and_refuses_what_it_cannot_hold() {
        let (text, format) = decode(b"caf\xE9\n", false);
        assert_eq!((text.as_str(), format.latin1, format.crlf), ("café\n", true, false));
        assert_eq!(encode("café\n", format).unwrap(), b"caf\xE9\n");
        assert_eq!(encode("€", format), Err('€'));
    }

    #[test]
    fn a_character_cut_at_the_end_is_still_utf8() {
        let (text, format) = decode("aä".as_bytes().split_last().unwrap().1, true);
        assert_eq!((text.as_str(), format.latin1), ("a", false));
        let (_, format) = decode("aä".as_bytes().split_last().unwrap().1, false);
        assert!(format.latin1, "a whole file that is not UTF-8 is Latin-1");
    }

    #[test]
    fn pasted_windows_line_breaks_are_written_once() {
        let unix = Format::default();
        assert_eq!(encode("a\r\nb\n", unix).unwrap(), b"a\nb\n");
        let windows = Format { crlf: true, ..unix };
        assert_eq!(encode("a\r\nb\n", windows).unwrap(), b"a\r\nb\r\n");
    }
}
