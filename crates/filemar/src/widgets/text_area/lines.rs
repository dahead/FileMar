//! The line index of a [`super::TextArea`]: the byte offset where each line starts, kept up to date by every change
//! without scanning the whole text again.

use std::ops::Range;

pub struct Lines {
    /// Byte offset of each line's first character; the first is 0, so there is always one line.
    starts: Vec<usize>,
    /// Bytes of the longest line seen since the text was set (for the width to scroll sideways); it only grows.
    pub widest: usize,
}

impl Default for Lines {
    fn default() -> Self {
        Lines { starts: vec![0], widest: 0 }
    }
}

impl Lines {
    pub fn new(text: &str) -> Lines {
        let mut starts = Vec::with_capacity(text.len() / 32 + 1);
        starts.push(0);
        starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        let mut lines = Lines { starts, widest: 0 };
        lines.widest = (0..lines.len()).map(|i| lines.range(i, text.len()).len()).max().unwrap_or(0);
        lines
    }

    pub fn len(&self) -> usize {
        self.starts.len()
    }

    /// The line holding byte `offset`.
    pub fn line_of(&self, offset: usize) -> usize {
        self.starts.partition_point(|&s| s <= offset).saturating_sub(1)
    }

    /// Bytes of line `line` without its line break; `total` is the text's length.
    pub fn range(&self, line: usize, total: usize) -> Range<usize> {
        let start = self.starts[line.min(self.starts.len() - 1)];
        let end = self.starts.get(line + 1).map_or(total, |next| next - 1);
        start..end
    }

    /// `range` of the old text was replaced by `inserted` (the new text is `total` bytes long).
    pub fn replaced(&mut self, range: Range<usize>, inserted: &str, total: usize) {
        let first = self.line_of(range.start);
        let last = self.line_of(range.end);
        let added = inserted.match_indices('\n').map(|(i, _)| range.start + i + 1);
        self.starts.splice(first + 1..last + 1, added);
        let shift = inserted.len() as isize - range.len() as isize;
        let moved = first + 1 + inserted.matches('\n').count();
        for start in &mut self.starts[moved..] {
            *start = start.saturating_add_signed(shift);
        }
        // The lines the change touched may be wider now.
        let last = moved.min(self.starts.len()) - 1;
        for line in first..=last {
            self.widest = self.widest.max(self.range(line, total).len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Lines;

    /// Applies a replacement to `text` and `lines` and checks the index against one built from scratch.
    fn replace(text: &mut String, lines: &mut Lines, range: std::ops::Range<usize>, with: &str) {
        text.replace_range(range.clone(), with);
        lines.replaced(range, with, text.len());
        assert_eq!(lines.starts, Lines::new(text).starts, "{text:?}");
    }

    #[test]
    fn the_index_follows_every_change() {
        let mut text = String::from("one\ntwo\nthree");
        let mut lines = Lines::new(&text);
        assert_eq!((lines.len(), lines.line_of(5), lines.range(1, text.len())), (3, 1, 4..7));
        assert_eq!(lines.range(2, text.len()), 8..13);
        replace(&mut text, &mut lines, 3..3, "\nnew");
        replace(&mut text, &mut lines, 2..9, "");
        replace(&mut text, &mut lines, 0..0, "a\nb\n");
        let all = 0..text.len();
        replace(&mut text, &mut lines, all, "");
        assert_eq!(lines.len(), 1);
        replace(&mut text, &mut lines, 0..0, "\n\n");
        assert_eq!(lines.range(2, text.len()), 2..2);
        assert!(lines.widest >= 5, "the widest line only grows");
    }
}
