//! `ProjectFile`: a file or folder that belongs to a project, wherever it lies; `ProjectFiles`: all of a project's.

use super::join::{self, Record};
use filemar_fs::listing::ItemKind;
use filemar_fs::path::{ItemKey, ItemPath, LocalPath, PathCase};
use filemar_fs::transfer::Move;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Whether a file was there when it was last looked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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

impl Record for ProjectFile {
    type Key = ItemKey;

    fn key(&self, case: PathCase) -> ItemKey {
        self.path.key(case)
    }

    fn joined(base: &Self, mine: &Self, theirs: &Self, _: PathCase) -> Self {
        ProjectFile {
            path: join::value(&base.path, &mine.path, &theirs.path),
            kind: join::value(&base.kind, &mine.kind, &theirs.kind),
            presence: join::value(&base.presence, &mine.presence, &theirs.presence),
        }
    }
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

    /// Whether it is at one of `paths` or in a folder there.
    fn is_at(&self, paths: &[ItemPath], case: PathCase) -> bool {
        paths.iter().any(|path| self.path.same(path, case) || self.path.is_under(path, case))
    }
}

/// A project's files in the order they were added, each path once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectFiles(Vec<ProjectFile>);

impl ProjectFiles {
    pub fn iter(&self) -> std::slice::Iter<'_, ProjectFile> {
        self.0.iter()
    }

    /// The three versions of a project's files joined, file by file.
    pub(super) fn joined(
        base: &ProjectFiles,
        mine: &ProjectFiles,
        theirs: &ProjectFiles,
        case: PathCase,
    ) -> ProjectFiles {
        ProjectFiles(join::records(&base.0, &mine.0, &theirs.0, case))
    }

    /// Whether `moves` moved one of the files or a folder it lies in.
    pub(super) fn moved_by(&self, moves: &[Move<ItemPath>], case: PathCase) -> bool {
        self.0.iter().any(|f| Move::follow(moves, &f.path, case).is_some())
    }

    /// Points the files `moves` moved, themselves or with a folder they lie in, to where they are now. One moved onto
    /// another of the project's files replaced it, so the path stays once.
    pub(super) fn follow(&mut self, moves: &[Move<ItemPath>], case: PathCase) {
        for file in &mut self.0 {
            if let Some(now) = Move::follow(moves, &file.path, case) {
                file.path = now;
            }
        }
        let mut seen = HashSet::new();
        self.0.retain(|f| seen.insert(f.path.key(case)));
    }

    /// Whether one of the files is at one of `paths` or in a folder there.
    pub(super) fn has_any(&self, paths: &[ItemPath], case: PathCase) -> bool {
        self.0.iter().any(|file| file.is_at(paths, case))
    }

    /// Lets go of the files at `paths` and in folders there.
    pub(super) fn forget(&mut self, paths: &[ItemPath], case: PathCase) {
        self.0.retain(|file| !file.is_at(paths, case));
    }

    fn position(&self, path: &ItemPath, case: PathCase) -> Option<usize> {
        self.0.iter().position(|f| f.path.same(path, case))
    }

    /// Whether the item at `path` was added itself (not only a folder it lies in).
    pub fn contains(&self, path: &ItemPath, case: PathCase) -> bool {
        self.position(path, case).is_some()
    }

    /// The folder on this computer a new file of the project belongs into: the first folder among its files, else the
    /// one the file added last lies in. Those that are missing do not count.
    pub fn home(&self) -> Option<LocalPath> {
        let present = || {
            let there = self.0.iter().filter(|file| file.presence == Presence::Present);
            there.filter_map(|file| Some((file.path.local()?, file.kind)))
        };
        let folder = present().find(|(_, kind)| kind.is_folder()).map(|(path, _)| path.clone());
        folder.or_else(|| present().next_back()?.0.folder())
    }

    /// Adds the item at `path`, which is there; returns whether it is new to the project.
    pub fn add(&mut self, path: ItemPath, kind: ItemKind, case: PathCase) -> bool {
        let new = !self.contains(&path, case);
        if new {
            self.0.push(ProjectFile { path, kind, presence: Presence::Present });
        }
        new
    }

    /// Adds the files of `others`, those the project has already left out.
    pub(super) fn append(&mut self, others: ProjectFiles, case: PathCase) {
        for file in others.0 {
            if !self.contains(&file.path, case) {
                self.0.push(file);
            }
        }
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
