//! What the list keeps between the user's input events beside the core's pointer state: the type-ahead text, the
//! GPUI drag of the list's selection, and the folder a drop over the list would go to.

use crate::drop::FileDrag;
use filemar_ui_base::theme::metrics as m;
use std::path::PathBuf;
use std::time::Instant;

/// The type-ahead text and when it was last typed.
#[derive(Default)]
pub(super) struct TypeAhead {
    text: String,
    last: Option<Instant>,
}

impl TypeAhead {
    pub(super) fn reset(&mut self) {
        self.text.clear();
    }

    /// The text collected so far, while it is still being typed.
    pub(super) fn active(&self) -> Option<&str> {
        let fresh = self.last.is_some_and(|last| last.elapsed().as_secs_f64() <= m::TYPE_AHEAD_RESET);
        (fresh && !self.text.is_empty()).then_some(self.text.as_str())
    }

    /// Takes typed `text` at `now` (after a pause the input starts again): the prefix to look for and whether the
    /// search starts after the focused item; `None` for Space alone at the start (quick look, not a search).
    pub(super) fn push(&mut self, text: &str, now: Instant) -> Option<(String, bool)> {
        if self.last.is_none_or(|last| now.duration_since(last).as_secs_f64() > m::TYPE_AHEAD_RESET) {
            self.text.clear();
        }
        self.last = Some(now);
        if self.text.is_empty() && text.trim().is_empty() {
            return None;
        }
        let lower = text.to_lowercase();
        // A new search starts after the focused item (like Explorer); a growing prefix may stay on it.
        let fresh = self.text.is_empty();
        // "a", "a", "a": cycles through the items starting with "a".
        let mut chars = self.text.chars();
        let repeating = lower.chars().count() == 1 && chars.clone().count() >= 1 && chars.all(|c| lower.starts_with(c));
        self.text.push_str(&lower);
        Some(if repeating { (lower, true) } else { (self.text.clone(), fresh) })
    }
}

/// The list's input state between events.
pub(super) struct Interaction {
    type_ahead: TypeAhead,
    /// The GPUI drag of this list's selection (`crate::drop`).
    file_drag: FileDrag,
    /// Folder a drop would go to (found while the drag moves over the list).
    drop_folder: Option<PathBuf>,
}

impl Interaction {
    pub(super) fn new() -> Self {
        Interaction { type_ahead: TypeAhead::default(), file_drag: FileDrag::new(), drop_folder: None }
    }

    pub(super) fn type_ahead(&self) -> &TypeAhead {
        &self.type_ahead
    }

    pub(super) fn type_ahead_mut(&mut self) -> &mut TypeAhead {
        &mut self.type_ahead
    }

    pub(super) fn file_drag(&self) -> &FileDrag {
        &self.file_drag
    }

    pub(super) fn set_drop_folder(&mut self, folder: Option<PathBuf>) {
        self.drop_folder = folder;
    }

    pub(super) fn take_drop_folder(&mut self) -> Option<PathBuf> {
        self.drop_folder.take()
    }
}
