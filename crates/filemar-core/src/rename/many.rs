//! Renames across folders in one step: each pair stays in its folder (a rename never moves), the pairs are grouped by
//! folder and each group goes through [`execute`] (which handles swaps and cycles). One folder gives one
//! `UndoEntry::Rename`, several give an `UndoEntry::Batch` of them.

use super::execute;
use crate::file_ops::{JobResult, OpOutcome, Phase, Progress};
use crate::paths::PathCase;
use crate::undo::UndoEntry;
use std::path::{Path, PathBuf};

/// Renames every `(source, target)` pair. A target is a new name or a full path in the source's own folder.
/// Returns the undo step (if anything was renamed) and (path, message) per failed pair.
pub fn execute_many(pairs: &[(PathBuf, PathBuf)], case: PathCase) -> (Option<UndoEntry>, Vec<(PathBuf, String)>) {
    let same = |a: &Path, b: &Path| case.path_key(a) == case.path_key(b);
    let mut errors = Vec::new();
    // (folder, its pairs), in the order the folders first appear.
    let mut groups: Vec<(PathBuf, Vec<(String, String)>)> = Vec::new();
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
        let pair = (old.to_string_lossy().into_owned(), new.to_string_lossy().into_owned());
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn renames_in_several_folders_with_a_cycle() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::create_dir_all(d.join("one")).unwrap();
        fs::create_dir_all(d.join("two")).unwrap();
        fs::write(d.join("one/a"), "A").unwrap();
        fs::write(d.join("one/b"), "B").unwrap();
        fs::write(d.join("two/c"), "C").unwrap();
        let pairs = vec![
            (d.join("one/a"), PathBuf::from("b")),
            (d.join("one/b"), d.join("one/a")),
            (d.join("two/c"), PathBuf::from("e")),
            (d.join("two/e"), d.join("one/x")),
        ];
        let (undo, errors) = execute_many(&pairs, PathCase::Sensitive);
        assert_eq!(errors.len(), 1, "a rename may not move: {errors:?}");
        assert_eq!(fs::read_to_string(d.join("one/b")).unwrap(), "A");
        assert_eq!(fs::read_to_string(d.join("one/a")).unwrap(), "B");
        assert_eq!(fs::read_to_string(d.join("two/e")).unwrap(), "C");
        let Some(UndoEntry::Batch(entries)) = &undo else { panic!("{undo:?}") };
        assert_eq!(entries.len(), 2);
        let trash: std::sync::Arc<dyn crate::file_ops::Trash> = std::sync::Arc::new(crate::file_ops::NoTrash);
        let attrs = crate::file_ops::attrs::NoAttributes;
        let files: std::sync::Arc<dyn crate::file_ops::Files> = std::sync::Arc::new(crate::file_ops::PortableFiles);
        let undone = crate::undo::undo(
            undo.as_ref().unwrap(),
            PathCase::Sensitive,
            &trash,
            &files,
            crate::undo::Stores { attrs: &attrs, tags: &crate::tags::NoTags },
            None,
        );
        assert!(undone.errors.is_empty(), "{:?}", undone.errors);
        assert_eq!(fs::read_to_string(d.join("one/a")).unwrap(), "A");
        assert_eq!(fs::read_to_string(d.join("two/c")).unwrap(), "C");
    }

    #[test]
    fn one_folder_gives_a_plain_rename() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a"), "").unwrap();
        let result = rename_many_job(&[(dir.path().join("a"), "b".into())], PathCase::Sensitive, &Progress::default());
        let pairs = vec![("a".to_owned(), "b".to_owned())];
        assert_eq!(result.undo, Some(UndoEntry::Rename { folder: dir.path().to_path_buf(), pairs }));
    }
}
