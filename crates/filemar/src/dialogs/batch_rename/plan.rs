//! What a batch rename will do: the items, the options and the preview computed from them on the UI thread (names
//! in memory, no I/O).

use filemar_fs::path::PathKey;
use filemar_fs::rename::{self, FolderContext, Rename, RenameOptions, RenamePreview, RenameSource};
use filemar_fs::time::Timestamp;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub(super) struct RenamePlan {
    folder: PathBuf,
    sources: Vec<RenameSource>,
    /// Name keys (case rules of the platform) of everything in the folder.
    existing: HashSet<PathKey>,
    options: RenameOptions,
    /// The options the previews were computed for.
    computed: Option<RenameOptions>,
    previews: Vec<RenamePreview>,
}

/// `{date}` / `{today}`: the date part of the date format chosen in the settings.
fn date(time: Timestamp) -> String {
    let mut out = String::new();
    filemar_ui_base::format::date_format().write_date(Some(time), &mut out);
    out
}

impl RenamePlan {
    /// Renames `sources` in `folder`; `existing` holds the name keys of everything in the folder (conflicts).
    pub(super) fn new(
        folder: PathBuf,
        sources: Vec<RenameSource>,
        existing: HashSet<PathKey>,
        options: RenameOptions,
    ) -> Self {
        let mut plan = RenamePlan { folder, sources, existing, options, computed: None, previews: Vec::new() };
        plan.recompute();
        plan
    }

    /// Changes the options and updates the preview when they differ from the ones it was computed for.
    pub(super) fn change(&mut self, f: impl FnOnce(&mut RenameOptions)) {
        f(&mut self.options);
        self.recompute();
    }

    fn recompute(&mut self) {
        if self.computed.as_ref() == Some(&self.options) {
            return;
        }
        let case = filemar_platform::current().path_case();
        let exists = |name: &str| self.existing.contains(&case.path_key(Path::new(name)));
        let ctx = FolderContext {
            rules: filemar_platform::current().name_rules(),
            case,
            exists: &exists,
            date: &date,
            today: date(Timestamp::now()),
        };
        self.previews = rename::preview(&self.sources, &self.options, &ctx);
        self.computed = Some(self.options.clone());
    }

    pub(super) fn folder(&self) -> &Path {
        &self.folder
    }

    pub(super) fn options(&self) -> &RenameOptions {
        &self.options
    }

    /// How many items were chosen.
    pub(super) fn count(&self) -> usize {
        self.sources.len()
    }

    pub(super) fn previews(&self) -> &[RenamePreview] {
        &self.previews
    }

    /// How many names change.
    pub(super) fn changes(&self) -> usize {
        self.previews.iter().filter(|r| r.is_change()).count()
    }

    /// How many names cannot be taken (they are skipped).
    pub(super) fn problems(&self) -> usize {
        self.previews.iter().filter(|r| r.problem.is_some()).count()
    }

    /// Every change, for the worker.
    pub(super) fn renames(&self) -> Vec<Rename> {
        let rename = |r: &RenamePreview| Rename { old: r.old.as_str().into(), new: r.new.clone().into() };
        self.previews.iter().filter(|r| r.is_change()).map(rename).collect()
    }
}
