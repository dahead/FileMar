//! Renames across folders in one step: each pair stays in its folder (a rename never moves), the pairs are grouped by
//! folder and each group goes through [`execute`] (which handles swaps and cycles). One folder gives one
//! `UndoEntry::Rename`, several give an `UndoEntry::Batch` of them.

use super::execute;
use crate::file_ops::{JobResult, OpOutcome, Phase, Progress};
use crate::paths::PathCase;
use crate::undo::UndoEntry;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Renames every `(source, target)` pair. A target is a new name or a full path in the source's own folder.
/// Returns the undo step (if anything was renamed) and (path, message) per failed pair.
pub fn execute_many(pairs: &[(PathBuf, PathBuf)], case: PathCase) -> (Option<UndoEntry>, Vec<(PathBuf, String)>) {
    let same = |a: &Path, b: &Path| case.path_key(a) == case.path_key(b);
    let mut errors = Vec::new();
    // (folder, its pairs), in the order the folders first appear.
    let mut groups: Vec<(PathBuf, Vec<(OsString, OsString)>)> = Vec::new();
    for (source, target) in pairs {
        let (Some(folder), Some(old)) = (source.parent(), source.file_name()) else {
            errors.push((source.clone(), crate::i18n::t("common.not_found").into()));
            continue;
        };
        let same_folder = target.parent().is_none_or(|p| p.as_os_str().is_empty() || same(p, folder));
        let Some(new) = target.file_name().filter(|_| same_folder) else {
            errors.push((source.clone(), crate::i18n::t("rename.rename_must_stay_items").into()));
            continue;
        };
        let pair = (old.to_owned(), new.to_owned());
        match groups.iter_mut().find(|(f, _)| same(f, folder)) {
            Some((_, group)) => group.push(pair),
            None => groups.push((folder.to_path_buf(), vec![pair])),
        }
    }
    let mut done = Vec::new();
    for (folder, group) in groups {
        let result = execute(&folder, &group, case);
        errors.extend(result.errors.into_iter().map(|(name, e)| (folder.join(name), e)));
        if !result.done.is_empty() {
            done.push(UndoEntry::Rename { folder, pairs: result.done });
        }
    }
    let undo = if done.len() > 1 { Some(UndoEntry::Batch(done)) } else { done.pop() };
    (undo, errors)
}

/// [`execute_many`] as the work of a job.
pub fn rename_many_job(pairs: &[(PathBuf, PathBuf)], case: PathCase, progress: &Progress) -> JobResult {
    progress.set_totals(0, pairs.len() as u64);
    progress.set_phase(Phase::Running);
    if let Some((first, _)) = pairs.first() {
        progress.set_current(first);
    }
    let (undo, errors) = execute_many(pairs, case);
    progress.add_items(pairs.len() as u64);
    let mut outcome = OpOutcome::default();
    for (path, message) in errors {
        outcome.error(Path::new(&path), message);
    }
    JobResult { outcome, undo }
}
