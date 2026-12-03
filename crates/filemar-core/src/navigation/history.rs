//! Navigation history per tab (back / forward) and recent folders.

use filemar_fs::path::PathCase;
use serde::{Deserialize, Serialize, Serializer};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

/// Which way a tab moves through its history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryDirection {
    Back,
    Forward,
}

/// Most recent entries kept per direction.
const MAX_HISTORY: usize = 100;
/// Recent places kept.
pub(crate) const MAX_RECENT: usize = 50;

/// The paths stay `PathBuf`s in memory, so Back and Forward reach a folder whose name is not valid Unicode; in
/// `session.json` they are strings (such a name is saved lossily, like the tab's own path).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    /// Most recent last.
    #[serde(serialize_with = "lossy_paths")]
    back: VecDeque<PathBuf>,
    /// Next forward step last.
    #[serde(serialize_with = "lossy_paths")]
    forward: VecDeque<PathBuf>,
}

/// Serde's own `Path` serializer fails on a name that is not valid Unicode, which would lose the whole session.
fn lossy_paths<S: Serializer>(paths: &VecDeque<PathBuf>, s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(paths.iter().map(|p| p.to_string_lossy()))
}

impl History {
    pub fn has_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn has_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// The steps `direction` would go, the nearest first.
    pub fn nearest(&self, direction: HistoryDirection) -> impl Iterator<Item = &Path> {
        let steps = match direction {
            HistoryDirection::Back => &self.back,
            HistoryDirection::Forward => &self.forward,
        };
        steps.iter().rev().map(PathBuf::as_path)
    }

    /// `from` was renamed or moved to `to`: the entries naming it or a folder below it follow.
    pub fn moved(&mut self, from: &Path, to: &Path, case: PathCase) {
        for entry in self.back.iter_mut().chain(&mut self.forward) {
            if let Some(new) = case.rebase(entry, from, to) {
                *entry = new;
            }
        }
    }

    /// Records leaving `from` for `to`. Navigating to the same folder records nothing.
    pub fn navigated(&mut self, from: &Path, to: &Path, case: PathCase) {
        if from.as_os_str().is_empty() || case.same_path(from, to) {
            return;
        }
        self.back.push_back(from.to_path_buf());
        if self.back.len() > MAX_HISTORY {
            self.back.pop_front();
        }
        self.forward.clear();
    }

    /// Target of one step in `direction` from `current`, or `None`; `current` becomes a step the other way.
    pub fn go(&mut self, direction: HistoryDirection, current: &Path) -> Option<PathBuf> {
        let (from, to) = match direction {
            HistoryDirection::Back => (&mut self.back, &mut self.forward),
            HistoryDirection::Forward => (&mut self.forward, &mut self.back),
        };
        let target = from.pop_back()?;
        to.push_back(current.to_path_buf());
        Some(target)
    }
}

/// Recently visited places (folders, or files opened from filemar), newest first, without duplicates.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RecentPlaces(Vec<String>);

impl RecentPlaces {
    /// The places, newest first.
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }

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
