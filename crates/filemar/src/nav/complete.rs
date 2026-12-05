//! Completion of the typed address: the subfolders of the folder typed so far whose names start with the last
//! typed part, below the field. Up/Down choose, Tab takes the choice (and goes on with its subfolders), Enter goes
//! to the chosen folder. The folder's names are read in the background once per folder.

use filemar_fs::path::Place;
use std::path::PathBuf;
use std::sync::Arc;

/// Suggestions shown at most.
pub(crate) const MAX_SUGGESTIONS: usize = 10;

#[derive(Default)]
pub(crate) struct Completion {
    /// The folder whose subfolder names are in `names`.
    dir: PathBuf,
    names: Option<Arc<Vec<String>>>,
    /// The folder being read.
    pending: Option<PathBuf>,
    /// Full paths of the matching subfolders.
    items: Vec<PathBuf>,
    selected: Option<usize>,
}

impl Completion {
    /// Full paths of the matching subfolders.
    pub(crate) fn items(&self) -> &[PathBuf] {
        &self.items
    }

    /// The chosen suggestion's index.
    pub(crate) fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Recomputes the suggestions for `text` typed in `folder`, the shown place; returns the folder to read when its
    /// names are not known yet.
    pub(crate) fn update(&mut self, text: &str, folder: Option<&Place>) -> Option<PathBuf> {
        self.items.clear();
        self.selected = None;
        if text.trim().is_empty() {
            return None;
        }
        let (dir, prefix) = split(text, folder)?;
        if dir != self.dir || self.names.is_none() {
            if self.pending.as_ref() == Some(&dir) {
                return None;
            }
            self.pending = Some(dir.clone());
            return Some(dir);
        }
        let Some(names) = &self.names else { return None };
        let lower = prefix.to_lowercase();
        let matching = names.iter().filter(|n| n.to_lowercase().starts_with(&lower) && n.as_str() != prefix);
        self.items.extend(matching.take(MAX_SUGGESTIONS).map(|n| dir.join(n)));
        None
    }

    /// The names of `dir` arrived.
    pub(crate) fn arrived(&mut self, dir: PathBuf, names: Arc<Vec<String>>) {
        if self.pending.as_ref() == Some(&dir) {
            self.pending = None;
        }
        self.dir = dir;
        self.names = Some(names);
    }

    /// Moves the choice down (`true`) or up.
    pub(crate) fn step(&mut self, down: bool) {
        let n = self.items.len();
        if n == 0 {
            return;
        }
        self.selected = Some(match (self.selected, down) {
            (None, true) => 0,
            (None, false) => n - 1,
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
        });
    }

    pub(crate) fn chosen(&self) -> Option<&PathBuf> {
        self.selected.and_then(|i| self.items.get(i))
    }
}

/// The folder the typed text points into and the part typed after its last separator; `None` when the text before
/// it names no place.
fn split(text: &str, folder: Option<&Place>) -> Option<(PathBuf, String)> {
    let text = text.trim().trim_matches('"');
    match text.rfind(['/', '\\']) {
        Some(i) => {
            let dir = super::typed::place(&text[..=i], folder).ok()?;
            Some((dir.to_path(), text[i + 1..].to_owned()))
        }
        None => Some((folder?.to_path(), text.to_owned())),
    }
}
