//! Offsets in UTF-16 units, as the platform's input methods count text. The field counts in bytes; the two meet
//! only in the input handler, through the conversions here.

use std::ops::Range;

/// A position in a text, counted in UTF-16 units from its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Utf16Offset(usize);

impl Utf16Offset {
    /// A count as the platform gave it.
    pub(super) fn from_platform(units: usize) -> Utf16Offset {
        Utf16Offset(units)
    }

    /// The count to hand to the platform.
    pub(super) fn to_platform(self) -> usize {
        self.0
    }

    /// Where byte offset `byte` of `text` lies (clamped to the text).
    pub(super) fn of_byte(text: &str, byte: usize) -> Utf16Offset {
        Utf16Offset(
            text[..byte.min(text.len())]
                .chars()
                .map(char::len_utf16)
                .sum(),
        )
    }

    /// The byte offset in `text` (its end when the position lies beyond it; a position inside a character is its
    /// end).
    pub(super) fn byte_in(self, text: &str) -> usize {
        let mut utf16 = 0;
        for (i, ch) in text.char_indices() {
            if utf16 >= self.0 {
                return i;
            }
            utf16 += ch.len_utf16();
        }
        text.len()
    }
}

/// A range the platform gave, in UTF-16 units.
pub(super) fn range_from_platform(range: &Range<usize>) -> Range<Utf16Offset> {
    Utf16Offset::from_platform(range.start)..Utf16Offset::from_platform(range.end)
}

/// The range to hand to the platform.
pub(super) fn range_to_platform(range: &Range<Utf16Offset>) -> Range<usize> {
    range.start.to_platform()..range.end.to_platform()
}

/// The bytes `range` of `text` in UTF-16 units.
pub(super) fn range_of_bytes(text: &str, range: &Range<usize>) -> Range<Utf16Offset> {
    Utf16Offset::of_byte(text, range.start)..Utf16Offset::of_byte(text, range.end)
}

/// `range` of `text` as byte offsets.
pub(super) fn bytes_in(text: &str, range: &Range<Utf16Offset>) -> Range<usize> {
    range.start.byte_in(text)..range.end.byte_in(text)
}
