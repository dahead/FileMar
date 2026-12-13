//! What the settings window's search box asks for: the typed words, trimmed and lowercased once, which every page's
//! rows are matched against, and where it occurs in a shown text (marked there).

use std::ops::Range;

/// A search over the settings (no search: no value of this type).
pub(crate) struct SearchText {
    /// As typed, trimmed (for "No settings match …").
    typed: String,
    lowercase: String,
}

impl SearchText {
    /// The search typed into the box; `None` while it is empty.
    pub(crate) fn new(typed: &str) -> Option<SearchText> {
        let typed = typed.trim();
        (!typed.is_empty()).then(|| SearchText { typed: typed.to_owned(), lowercase: typed.to_lowercase() })
    }

    /// The search as typed.
    pub(crate) fn typed(&self) -> &str {
        &self.typed
    }

    /// Whether `text` contains the search, case ignored.
    pub(crate) fn matches(&self, text: &str) -> bool {
        text.to_lowercase().contains(&self.lowercase)
    }

    /// Where the search occurs in `text`, case ignored: byte ranges of `text`, left to right, not overlapping.
    pub(crate) fn ranges(&self, text: &str) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut from = 0;
        while let Some(rest) = text.get(from..).filter(|rest| !rest.is_empty()) {
            match self.covered_at(rest) {
                Some(len) => {
                    out.push(from..from + len);
                    from += len;
                }
                None => from += rest.chars().next().map_or(1, char::len_utf8),
            }
        }
        out
    }

    /// The bytes at the start of `text` the search covers, case ignored; `None` when it does not start there.
    fn covered_at(&self, text: &str) -> Option<usize> {
        let mut wanted = self.lowercase.chars().peekable();
        let mut covered = 0;
        for c in text.chars() {
            if wanted.peek().is_none() {
                break;
            }
            for lower in c.to_lowercase() {
                if wanted.next() != Some(lower) {
                    return None;
                }
            }
            covered += c.len_utf8();
        }
        wanted.peek().is_none().then_some(covered)
    }
}
