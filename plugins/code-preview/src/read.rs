//! Reading the beginning of a text file: UTF-8, else Latin-1, without a byte order mark; NUL bytes mean binary.

use std::io::{self, Read};
use std::path::Path;

/// The first `max` bytes of `path` as text and whether the file is longer; `None` for binary content.
pub fn text(path: &Path, max: usize) -> io::Result<Option<(String, bool)>> {
    let file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let mut bytes = Vec::with_capacity((len as usize).min(max));
    file.take(max as u64).read_to_end(&mut bytes)?;
    let truncated = len > bytes.len() as u64;
    if bytes.iter().take(8192).any(|&b| b == 0) {
        return Ok(None);
    }
    Ok(Some((decode(bytes, truncated), truncated)))
}

fn decode(bytes: Vec<u8>, truncated: bool) -> String {
    let text = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) => {
            let bytes = e.into_bytes();
            match std::str::from_utf8(&bytes) {
                // A multi-byte character cut at the end of what was read is fine.
                Err(err) if truncated && err.valid_up_to() + 4 >= bytes.len() => {
                    String::from_utf8_lossy(&bytes[..err.valid_up_to()]).into_owned()
                }
                _ => bytes.iter().map(|&b| b as char).collect(),
            }
        }
    };
    match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn utf8_latin1_and_bom() {
        assert_eq!(decode("\u{feff}# Ä".as_bytes().to_vec(), false), "# Ä");
        assert_eq!(decode(vec![b'a', 0xE4], false), "aä");
        let mut cut = "aä".as_bytes().to_vec();
        cut.pop();
        assert_eq!(decode(cut, true), "a");
    }
}
