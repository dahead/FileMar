//! Navigation history per tab (back / forward) and recent folders.

use crate::paths::PathCase;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Most recent entries kept per direction.
const MAX_HISTORY: usize = 100;
/// Recent folders kept.
pub const MAX_RECENT: usize = 50;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    /// Most recent last.
    pub back: Vec<String>,
    /// Next forward step last.
    pub forward: Vec<String>,
}

impl History {
    /// `from` was renamed or moved to `to`: the entries naming it or a folder below it follow.
    pub fn moved(&mut self, from: &Path, to: &Path, case: PathCase) {
        for entry in self.back.iter_mut().chain(&mut self.forward) {
            if let Some(new) = case.rebase(Path::new(entry.as_str()), from, to) {
                *entry = new.to_string_lossy().into_owned();
            }
        }
    }

    /// Records leaving `from` for `to`. Navigating to the same folder records nothing.
    pub fn navigated(&mut self, from: &str, to: &str, case: PathCase) {
        if from.is_empty() || case.eq(from, to) {
            return;
        }
        self.back.push(from.to_owned());
        if self.back.len() > MAX_HISTORY {
            self.back.remove(0);
        }
        self.forward.clear();
    }

    /// Target of "Back" from `current`, or `None`. If loading the target fails, call [`History::undo_back`].
    pub fn go_back(&mut self, current: &str) -> Option<String> {
        let target = self.back.pop()?;
        self.forward.push(current.to_owned());
        Some(target)
    }

    pub fn go_forward(&mut self, current: &str) -> Option<String> {
        let target = self.forward.pop()?;
        self.back.push(current.to_owned());
        Some(target)
    }

    /// Reverts a `go_back` whose target could not be opened.
    pub fn undo_back(&mut self, target: String) {
        self.forward.pop();
        self.back.push(target);
    }

    /// Reverts a `go_forward` whose target could not be opened.
    pub fn undo_forward(&mut self, target: String) {
        self.back.pop();
        self.forward.push(target);
    }
}

/// Recently visited folders, newest first, without duplicates.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RecentFolders(pub Vec<String>);

impl RecentFolders {
    pub fn visit(&mut self, path: &str, case: PathCase) {
        self.0.retain(|p| !case.eq(p, path));
        self.0.insert(0, path.to_owned());
        self.0.truncate(MAX_RECENT);
    }

    /// Up to `n` entries, without `current`.
    pub fn menu<'a>(&'a self, current: &'a str, n: usize, case: PathCase) -> impl Iterator<Item = &'a str> {
        self.0.iter().map(String::as_str).filter(move |p| !case.eq(p, current)).take(n)
    }
}
