//! The line arithmetic of a multi-line field (byte offsets into its text).

use std::ops::Range;

/// Byte range of the line around `offset`, without its line break.
pub(super) fn line_at(text: &str, offset: usize) -> Range<usize> {
    let start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    let end = text[offset..].find('\n').map_or(text.len(), |i| offset + i);
    start..end
}

/// Number of the line that holds `offset`.
pub(super) fn row_of(text: &str, offset: usize) -> usize {
    text.as_bytes()[..offset]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
}

/// Byte range of line `row`; past the end the last line.
pub(super) fn line_range(text: &str, row: usize) -> Range<usize> {
    let mut start = 0;
    for _ in 0..row {
        match text[start..].find('\n') {
            Some(i) => start += i + 1,
            None => break,
        }
    }
    line_at(text, start)
}
