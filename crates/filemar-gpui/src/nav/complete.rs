//! Completion of the typed address: the subfolders of the folder typed so far whose names start with the last
//! typed part, below the field. Up/Down choose, Tab takes the choice (and goes on with its subfolders), Enter goes
//! to the chosen folder. The folder's names are read in the background once per folder.

use super::expand;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Suggestions shown at most.
pub const MAX_SUGGESTIONS: usize = 10;

#[derive(Default)]
pub struct Completion {
    /// The folder whose subfolder names are in `names`.
    pub dir: PathBuf,
    pub names: Option<Arc<Vec<String>>>,
    /// The folder being read.
    pub pending: Option<PathBuf>,
    /// Full paths of the matching subfolders.
    pub items: Vec<PathBuf>,
    pub selected: Option<usize>,
}

impl Completion {
    /// Recomputes the suggestions for `text`; returns the folder to read when its names are not known yet.
    pub fn update(&mut self, text: &str, folder: &Path) -> Option<PathBuf> {
        self.items.clear();
        self.selected = None;
        if text.trim().is_empty() {
            return None;
        }
        let (dir, prefix) = split(text, folder);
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
    pub fn arrived(&mut self, dir: PathBuf, names: Arc<Vec<String>>) {
        if self.pending.as_ref() == Some(&dir) {
            self.pending = None;
        }
        self.dir = dir;
        self.names = Some(names);
    }

    /// Moves the choice down (`true`) or up.
    pub fn step(&mut self, down: bool) {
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

    pub fn chosen(&self) -> Option<&PathBuf> {
        self.selected.and_then(|i| self.items.get(i))
    }
}

/// The folder the typed text points into and the part typed after its last separator.
pub fn split(text: &str, folder: &Path) -> (PathBuf, String) {
    let text = text.trim().trim_matches('"');
    match text.rfind(['/', '\\']) {
        Some(i) => {
            let dir = &text[..=i];
            (expand(dir, folder), text[i + 1..].to_owned())
        }
        None => (folder.to_path_buf(), text.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::{Completion, split};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    #[test]
    fn the_last_part_is_completed_in_its_folder() {
        assert_eq!(split("/usr/lo", Path::new("/")), (PathBuf::from("/usr/"), "lo".to_owned()));
        assert_eq!(split("Doc", Path::new("/home")), (PathBuf::from("/home"), "Doc".to_owned()));
    }

    #[test]
    fn matches_are_case_insensitive_prefixes() {
        let mut c = Completion::default();
        assert_eq!(c.update("/data/d", Path::new("/")), Some(PathBuf::from("/data/")));
        let names = vec!["Documents".to_owned(), "Downloads".to_owned(), "Music".to_owned()];
        c.arrived(PathBuf::from("/data/"), Arc::new(names));
        assert_eq!(c.update("/data/d", Path::new("/")), None);
        assert_eq!(c.items.len(), 2);
        c.step(true);
        assert_eq!(c.chosen(), Some(&PathBuf::from("/data/Documents")));
    }
}
