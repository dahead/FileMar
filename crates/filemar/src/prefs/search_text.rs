//! What the settings window's search box asks for: the typed words, trimmed and lowercased once, which every page's
//! rows are matched against.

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
}
