//! Completion of the typed address: the subfolders of the folder typed so far whose names start with the last
//! typed part, below the field. Up/Down choose, Tab takes the choice (and goes on with its subfolders), Enter goes
//! to the chosen folder. The folder's subfolders are read in the background once per folder.

use super::picker::Subfolder;
use filemar_core::step::Step;
use filemar_fs::path::Place;
use std::sync::Arc;

/// Suggestions shown at most.
pub(crate) const MAX_SUGGESTIONS: usize = 10;

#[derive(Default)]
pub(crate) struct Completion {
    /// The folder whose subfolders are in `subfolders`.
    dir: Option<Place>,
    subfolders: Option<Arc<Vec<Subfolder>>>,
    /// The folder being read.
    pending: Option<Place>,
    /// The matching subfolders.
    items: Vec<Subfolder>,
    selected: Option<usize>,
}

impl Completion {
    /// The matching subfolders.
    pub(crate) fn items(&self) -> &[Subfolder] {
        &self.items
    }

    /// The chosen suggestion's index.
    pub(crate) fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Recomputes the suggestions for `text` typed in `folder`, the shown place; returns the folder to read when its
    /// subfolders are not known yet.
    pub(crate) fn update(&mut self, text: &str, folder: Option<&Place>) -> Option<Place> {
        self.items.clear();
        self.selected = None;
        if text.trim().is_empty() {
            return None;
        }
        let (dir, prefix) = split(text, folder)?;
        if self.dir.as_ref() != Some(&dir) || self.subfolders.is_none() {
            if self.pending.as_ref() == Some(&dir) {
                return None;
            }
            self.pending = Some(dir.clone());
            return Some(dir);
        }
        let Some(subfolders) = &self.subfolders else { return None };
        let lower = prefix.to_lowercase();
        let matching = subfolders.iter().filter(|s| s.name.to_lowercase().starts_with(&lower) && s.name != prefix);
        self.items.extend(matching.take(MAX_SUGGESTIONS).cloned());
        None
    }

    /// The subfolders of `dir` arrived.
    pub(crate) fn arrived(&mut self, dir: Place, subfolders: Arc<Vec<Subfolder>>) {
        if self.pending.as_ref() == Some(&dir) {
            self.pending = None;
        }
        self.dir = Some(dir);
        self.subfolders = Some(subfolders);
    }

    /// Moves the choice to the next suggestion (down) or the previous one, around the ends.
    pub(crate) fn step(&mut self, step: Step) {
        let n = self.items.len();
        if n == 0 {
            return;
        }
        self.selected = Some(match (self.selected, step) {
            (None, Step::Next) => 0,
            (None, Step::Previous) => n - 1,
            (Some(i), Step::Next) => (i + 1) % n,
            (Some(i), Step::Previous) => (i + n - 1) % n,
        });
    }

    /// The chosen suggestion.
    pub(crate) fn chosen(&self) -> Option<&Subfolder> {
        self.selected.and_then(|i| self.items.get(i))
    }

    /// The place of the chosen suggestion.
    pub(crate) fn chosen_place(&self) -> Option<Place> {
        self.chosen().map(|s| s.place.clone())
    }
}

/// The folder the typed text points into and the part typed after its last separator; `None` when the text before
/// it names no place.
fn split(text: &str, folder: Option<&Place>) -> Option<(Place, String)> {
    let text = text.trim().trim_matches('"');
    match text.rfind(['/', '\\']) {
        Some(i) => {
            let dir = super::typed::place(&text[..=i], folder).ok()?;
            Some((dir, text[i + 1..].to_owned()))
        }
        None => Some((folder?.clone(), text.to_owned())),
    }
}
