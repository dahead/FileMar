//! The result of "Compare files" as a folder (`::Compare:12`, opened by "Details…"): the compared files themselves
//! in the normal list, item `i` being file `i` of the result as it stands now (files deleted, moved or replaced
//! with hard links leave it when it is read again; fs's `compare::current_presence`), with their real paths (Folder
//! column), grouped by
//! duplicate group with "Group by" (the view's own grouping: each header names the group's hash, count and size,
//! the unique files form the last group) and a Hash column. The view has a fixed look of its own that is never
//! stored. Checksums for checking published values are computed on demand (the algorithm of "Copy hash") and
//! shown in a Checksum column. Nothing can be created or pasted in the view.

use crate::list::FileList;
use crate::list::receive::Async;
use filemar_core::folder_view::Look;
use filemar_core::settings::{Column, ViewMode};
use filemar_fs::compare::CompareResult;
use filemar_fs::listing::GroupBy;
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_fs::listing::{SortKey, SortOrder};
use filemar_fs::usage::HashAlgorithm;
use gpui::Context;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

/// The look of every compare view: details grouped by duplicate group, sorted by name, with the hash.
pub(in crate::list) fn preset() -> Look {
    Look {
        view: ViewMode::Details,
        zoom: crate::theme::metrics::ICON_SMALL as u32,
        sort: SortOrder { key: SortKey::Name, descending: false },
        group_by: GroupBy::Duplicates,
        columns: vec![Column::Name, Column::Size, Column::Modified, Column::Hash],
        widths: Default::default(),
        timeline_unit: None,
    }
}

impl FileList {
    /// The list shows the result of a comparison.
    pub(crate) fn in_compare_view(&self) -> bool {
        self.core.place().kind().compare_job().is_some()
    }

    /// "Compare files" can run: the items lie on this computer (also in a tag view or a compare result, whose
    /// items have real paths) and something is selected, or nothing is and the list shows a folder of this computer.
    pub(crate) fn can_compare_files(&self) -> bool {
        let real = self.has_local_items() || self.in_tag_view() || self.in_compare_view() || self.in_saved_search();
        real && (self.has_selection() || self.plain_folder().is_some())
    }

    /// What "Compare files" compares: the selected files and folders, or the shown folder while nothing is selected.
    pub(crate) fn compare_selection(&self) -> (Vec<PathBuf>, Vec<PathBuf>) {
        if !self.has_selection() {
            return (Vec::new(), self.plain_folder().map(PathBuf::from).into_iter().collect());
        }
        let (mut files, mut folders) = (Vec::new(), Vec::new());
        for i in self.core.sel().in_order(self.core.shown().view()) {
            let path = self.item_path(i);
            if self.core.listing().item(i).is_dir() { folders.push(path) } else { files.push(path) }
        }
        (files, folders)
    }

    /// The shown comparison's result as it stands now.
    pub(crate) fn compare_result(&self) -> Option<&CompareResult> {
        self.info().compare_result(&self.core)
    }

    /// Per item: its duplicate group's index + 1, 0 for unique files (for "Group by").
    pub(in crate::list) fn duplicate_marks(&self) -> ItemVec<u64> {
        self.info().duplicate_marks(&self.core)
    }

    /// The header of duplicate group `g`.
    pub(in crate::list) fn duplicate_group_title(&self, g: u32, out: &mut String) {
        if let Some(group) = self.compare_result().and_then(|r| r.groups.get(g as usize)) {
            out.push_str(&crate::compared::group_title(&group.hash, group.files.len(), group.size));
        }
    }

    /// The Hash column of item `i`: the start of its BLAKE3 hash (the group header names it whole).
    pub(in crate::list) fn compared_hash(&self, i: ItemIx, out: &mut String) {
        out.clear();
        if let Some(hash) = self.compare_result().and_then(|r| r.files.get(i.as_usize())).and_then(|f| f.hash) {
            out.push_str(&filemar_fs::usage::to_hex(&hash[..8]));
            out.push('…');
        }
    }

    /// The Checksum column of item `i`.
    pub(in crate::list) fn compared_checksum(&self, i: ItemIx, out: &mut String) {
        out.clear();
        if let Some(value) = self.annotations.compared().checksum_of(i) {
            out.push_str(value);
        }
    }

    /// Checksums were computed (or are being computed): the Checksum column is shown.
    pub(in crate::list) fn has_checksums(&self) -> bool {
        self.in_compare_view() && self.annotations.compared().algorithm().is_some()
    }

    /// While checksums are computed: how many are done of how many.
    pub(crate) fn checksum_progress(&self) -> Option<(usize, usize)> {
        self.annotations.compared().progress()
    }

    /// The result as plain text (Copy, "Export as .txt…"), with the computed checksums.
    pub(crate) fn compare_text(&self) -> Option<String> {
        let result = self.compare_result()?;
        let values = self.annotations.compared().checksums_by_file()?;
        let checksums = self.annotations.compared().algorithm().map(|a| (a.name(), &values[..]));
        Some(crate::compared::export_text(result, checksums))
    }

    /// Computes the checksums of every shown file with `algorithm` on a worker; they appear as they come.
    pub(crate) fn compute_checksums(&mut self, algorithm: HashAlgorithm, cx: &mut Context<Self>) {
        let Some((run, control, done, paths)) = self.annotations.compared_mut().start(algorithm) else { return };
        let send = self.sender();
        let spawned = crate::worker::start("checksums", move || {
            for (i, path) in paths {
                let value = filemar_fs::usage::file_hash(&path, algorithm, &control, &mut |_| {});
                if control.is_cancelled() {
                    return;
                }
                done.fetch_add(1, Ordering::Relaxed);
                let value = value.unwrap_or_else(|e| filemar_i18n::tf!("compare.checksum_failed", e));
                send(Async::Checksum(run, i, value));
            }
        });
        if spawned.is_err() {
            // No values will come: no progress that never ends.
            self.annotations.compared_mut().stop();
        }
        cx.notify();
    }

    /// A job, undo or redo changed `changed`: a compare view is read again (its files are checked on the loader's
    /// thread, no path is compared here), so what is gone leaves it and what came back (undo) returns. Every file of
    /// the job's result counts, also those the view no longer shows.
    pub(crate) fn recheck_compared(&mut self, changed: &[PathBuf], cx: &mut Context<Self>) {
        if !changed.is_empty() && self.in_compare_view() && self.annotations.compared().has_files() {
            self.refresh(cx);
        }
    }
}
