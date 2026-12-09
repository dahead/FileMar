//! The result of "Compare files" as a folder (`::Compare:12`, opened by "Details…"): the compared files themselves
//! in the normal list, item `i` being file `i` of the result as it stands now (files deleted, moved or replaced
//! with hard links leave it when it is read again; fs's `compare::current_presence`), with their real paths (Folder
//! column), grouped by
//! duplicate group with "Group by" (the view's own grouping: each header names the group's hash, count and size,
//! the unique files form the last group) and a Hash column. The view has a fixed look of its own that is never
//! stored. Checksums for checking published values are computed on demand (the algorithm of "Copy hash") and
//! shown in a Checksum column. Nothing can be created or pasted in the view.

use super::compared::ChecksumRun;
use crate::compared::Checksum;
use crate::list::FileList;
use crate::list::receive::Async;
use filemar_core::folder_view::Look;
use filemar_core::settings::SortOrder;
use filemar_core::settings::{ClassicMode, ColumnId};
use filemar_fs::compare::CompareResult;
use filemar_fs::listing::GroupBy;
use filemar_fs::listing::SortDirection;
use filemar_fs::listing::{DuplicateGroup, ItemVec};
use filemar_fs::path::Place;
use filemar_fs::usage::HashAlgorithm;
use gpui::Context;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

/// The look of every compare view: details grouped by duplicate group, sorted by name, with the hash.
pub(in crate::list) fn preset() -> Look {
    let mut look = Look {
        view: ClassicMode::Details.id(),
        sort: SortOrder { key: ColumnId::NAME, direction: SortDirection::Ascending },
        group_by: GroupBy::Duplicates,
        ..Look::default()
    };
    filemar_core::folder_view::CLASSIC.change(&mut look.views, |c| {
        c.zoom = filemar_ui_base::theme::metrics::ICON_SMALL as u32;
        c.columns = vec![ColumnId::NAME, ColumnId::SIZE, ColumnId::MODIFIED, crate::list::app_columns::HASH.id].into();
        c.widths.clear();
    });
    look
}

/// What "Compare files" compares.
#[derive(Default)]
pub(crate) struct CompareSelection {
    pub(crate) files: Vec<PathBuf>,
    /// Folders whose files are compared too.
    pub(crate) folders: Vec<PathBuf>,
}

impl FileList {
    /// The list shows the result of a comparison.
    pub(crate) fn in_compare_view(&self) -> bool {
        matches!(self.core.place(), Some(Place::Compare(_)))
    }

    /// "Compare files" can run: the items lie on this computer (also in a tag view or a compare result, whose
    /// items have real paths) and something is selected, or nothing is and the list shows a folder of this computer.
    pub(crate) fn can_compare_files(&self) -> bool {
        let real = self.core.place().is_some_and(Place::items_have_real_paths);
        real && (self.has_selection() || self.plain_folder().is_some())
    }

    /// What "Compare files" compares: the selected files and folders, or the shown folder while nothing is selected.
    pub(crate) fn compare_selection(&self) -> CompareSelection {
        let mut chosen = CompareSelection::default();
        if !self.has_selection() {
            chosen.folders.extend(self.plain_folder().map(PathBuf::from));
            return chosen;
        }
        for i in self.core.sel().in_order(self.core.shown().view()) {
            let path = self.item_path(i);
            if self.core.listing().item(i).is_dir() { chosen.folders.push(path) } else { chosen.files.push(path) }
        }
        chosen
    }

    /// The shown comparison's result as it stands now.
    pub(crate) fn compare_result(&self) -> Option<&CompareResult> {
        self.info().compare_result(&self.core)
    }

    /// Per item: its duplicate group (`None`: a unique file) (for "Group by").
    pub(in crate::list) fn duplicate_marks(&self) -> ItemVec<Option<DuplicateGroup>> {
        self.info().duplicate_marks(&self.core)
    }

    /// Checksums were computed (or are being computed): the Checksum column is shown.
    pub(in crate::list) fn has_checksums(&self) -> bool {
        self.in_compare_view() && self.annotations.compared().algorithm().is_some()
    }

    /// While checksums are computed: how many are done of how many.
    pub(crate) fn checksum_progress(&self) -> Option<filemar_fs::compare::Progress> {
        self.annotations.compared().progress()
    }

    /// The result as plain text (Copy, "Export as .txt…"), with the computed checksums.
    pub(crate) fn compare_text(&self) -> Option<String> {
        let result = self.compare_result()?;
        let values = self.annotations.compared().checksums_by_file()?;
        let checksums = self.annotations.compared().algorithm().map(|a| (a, &values[..]));
        Some(crate::compared::export_text(result, checksums))
    }

    /// Computes the checksums of every shown file with `algorithm` on a worker; they appear as they come.
    pub(crate) fn compute_checksums(&mut self, algorithm: HashAlgorithm, cx: &mut Context<Self>) {
        let Some(ChecksumRun { run, control, done, files }) = self.annotations.compared_mut().start(algorithm) else {
            return;
        };
        let send = self.sender();
        let spawned = filemar_ui_base::worker::start("checksums", move || {
            for (i, path) in files {
                let value = filemar_fs::usage::file_hash(&path, algorithm, &control, &mut |_| {});
                if control.is_cancelled() {
                    return;
                }
                done.fetch_add(1, Ordering::Relaxed);
                let value = value.map_or_else(|e| Checksum::Failed(e.into()), Checksum::Value);
                send(Async::Annotations(super::AnnotationMsg::Checksum(run, i, value)));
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
