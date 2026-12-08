//! The day list's picked files that are not the list's own items (files of the day list's table), the row a
//! Shift click extends from, and the paths of the picked files while a new table's files are found (they are picked
//! again there).

use crate::model::{FileId, Table};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct PickedFiles {
    picked: Vec<FileId>,
    row_anchor: Option<usize>,
    repick: Vec<PathBuf>,
}

impl PickedFiles {
    pub(super) fn files(&self) -> &[FileId] {
        &self.picked
    }

    pub(super) fn contains(&self, file: FileId) -> bool {
        self.picked.contains(&file)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.picked.is_empty()
    }

    /// The picks go.
    pub(super) fn clear(&mut self) {
        self.picked.clear();
    }

    /// The picks and the paths to pick again go.
    pub(super) fn forget(&mut self) {
        self.picked.clear();
        self.repick.clear();
    }

    /// The picks, the paths to pick again and the row Shift extends from go.
    pub(super) fn reset(&mut self) {
        self.forget();
        self.row_anchor = None;
    }

    /// Other days: nothing is picked again.
    pub(super) fn forget_repick(&mut self) {
        self.repick.clear();
    }

    /// New files: the picks and the row Shift extends from go (the paths stay to pick again).
    pub(super) fn start_over(&mut self) {
        self.row_anchor = None;
        self.picked.clear();
    }

    /// The row a click on row `k` selects from: the last clicked one with Shift (`range`), else `k`, which becomes
    /// the last clicked one.
    pub(super) fn anchor_for(&mut self, k: usize, range: bool) -> usize {
        let anchor = self.row_anchor.filter(|_| range).unwrap_or(k);
        if !range {
            self.row_anchor = Some(k);
        }
        anchor
    }

    /// Picks `file` or lets it go.
    pub(super) fn set(&mut self, file: FileId, on: bool) {
        self.picked.retain(|&f| f != file);
        if on {
            self.picked.push(file);
        }
    }

    /// A new table comes: the picks of `old` are kept as paths to pick again.
    pub(super) fn keep_paths(&mut self, old: &Table) {
        let picked = std::mem::take(&mut self.picked);
        self.repick.extend(picked.iter().map(|&f| old.path(f)));
    }

    /// Picks the files of `files` whose paths were kept (which go): only files with one of their names get a path.
    pub(super) fn repick(&mut self, table: &Table, files: &[FileId]) {
        if self.repick.is_empty() {
            return;
        }
        let wanted: HashSet<PathBuf> = self.repick.drain(..).collect();
        let names: HashSet<&OsStr> = wanted.iter().filter_map(|p| p.file_name()).collect();
        for &f in files {
            if names.contains(table.os_name(f)) && wanted.contains(&table.path(f)) {
                self.picked.push(f);
            }
        }
    }
}
