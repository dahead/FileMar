//! `ProjectFile`: a file or folder that belongs to a project, wherever it lies; `ProjectFiles`: all of a project's.

use filemar_fs::listing::ItemKind;
use filemar_fs::path::{ItemPath, PathCase};

/// Whether a file was there when it was last looked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presence {
    #[default]
    Present,
    /// Gone, or on a drive or server that cannot be reached: shown pale, and kept until the user removes it.
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectFile {
    path: ItemPath,
    kind: ItemKind,
    presence: Presence,
}

impl ProjectFile {
    pub fn path(&self) -> &ItemPath {
        &self.path
    }

    pub fn kind(&self) -> ItemKind {
        self.kind
    }

    pub fn presence(&self) -> Presence {
        self.presence
    }
}

/// A project's files in the order they were added, each path once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectFiles(Vec<ProjectFile>);

impl ProjectFiles {
    pub fn iter(&self) -> std::slice::Iter<'_, ProjectFile> {
        self.0.iter()
    }

    fn position(&self, path: &ItemPath, case: PathCase) -> Option<usize> {
        self.0.iter().position(|f| f.path.same(path, case))
    }

    /// Whether the item at `path` was added itself (not only a folder it lies in).
    pub fn contains(&self, path: &ItemPath, case: PathCase) -> bool {
        self.position(path, case).is_some()
    }

    /// Adds the item at `path`, which is there; returns whether it is new to the project.
    pub fn add(&mut self, path: ItemPath, kind: ItemKind, case: PathCase) -> bool {
        let new = !self.contains(&path, case);
        if new {
            self.0.push(ProjectFile { path, kind, presence: Presence::Present });
        }
        new
    }

    /// Takes the item at `path` out of the project, not off the disk; returns it if it was in it.
    pub fn remove(&mut self, path: &ItemPath, case: PathCase) -> Option<ProjectFile> {
        self.position(path, case).map(|position| self.0.remove(position))
    }

    /// Notes whether the item at `path` was there when it was looked for; returns whether that is news.
    pub fn saw(&mut self, path: &ItemPath, presence: Presence, case: PathCase) -> bool {
        let Some(position) = self.position(path, case) else { return false };
        std::mem::replace(&mut self.0[position].presence, presence) != presence
    }

    /// Points the item at `from` to where the user found it again. Where the project has the item at `to` already,
    /// the one at `from` goes. Returns whether the project has the item at `from`.
    pub fn relocate(&mut self, from: &ItemPath, to: ItemPath, case: PathCase) -> bool {
        let Some(position) = self.position(from, case) else { return false };
        match self.position(&to, case) {
            Some(other) if other != position => {
                self.0.remove(position);
            }
            _ => {
                let file = &mut self.0[position];
                file.path = to;
                file.presence = Presence::Present;
            }
        }
        true
    }
}
