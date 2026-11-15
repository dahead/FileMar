//! New folders and files with a given name (the inline "New folder" of the list picks its own free name).

use super::{ConflictPolicy, JobResult, OpOutcome, Phase, Progress, Resolution};
use crate::naming::unique_name;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Creates the folder or file `path` (a file with `content`). When the name is taken, `KeepBoth` takes a free variant
/// ("name (2)"); every other policy fails with `AlreadyExists` and leaves the existing item alone. Returns the path
/// that was created.
pub fn create_item(path: &Path, folder: bool, content: &[u8], conflict: ConflictPolicy) -> io::Result<PathBuf> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).ok_or_else(|| io::Error::other("no folder"))?;
    let name = path.file_name().ok_or_else(|| io::Error::other("no name"))?.to_string_lossy().into_owned();
    let path = match conflict {
        ConflictPolicy::Fixed(Resolution::KeepBoth) => unique_name(parent, &name, folder, ""),
        _ => path.to_path_buf(),
    };
    if folder {
        fs::create_dir(&path)?;
    } else {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&path)?;
        if let Err(e) = file.write_all(content) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(e);
        }
    }
    Ok(path)
}

/// [`create_item`] as the work of a job: one item, undone by moving it to the trash.
pub fn new_item_job(path: &Path, folder: bool, conflict: ConflictPolicy, progress: &Progress) -> JobResult {
    progress.set_totals(0, 1);
    progress.set_phase(Phase::Running);
    progress.set_current(path);
    let mut outcome = OpOutcome::default();
    match create_item(path, folder, &[], conflict) {
        Ok(created) => outcome.created.push(created),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            outcome.error(path, crate::i18n::t("common.already_exists"))
        }
        Err(e) => outcome.error(path, e.to_string()),
    }
    progress.add_items(1);
    JobResult::created(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_items_and_taken_names() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let file = create_item(&d.join("a.txt"), false, b"x", ConflictPolicy::Ask).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "x");
        let taken = create_item(&d.join("a.txt"), false, b"y", ConflictPolicy::Fixed(Resolution::Replace));
        assert_eq!(taken.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&file).unwrap(), "x", "never overwritten");
        let both = create_item(&d.join("a.txt"), false, b"", ConflictPolicy::Fixed(Resolution::KeepBoth)).unwrap();
        assert_eq!(both, d.join("a (2).txt"));
        let result = new_item_job(&d.join("sub"), true, ConflictPolicy::Ask, &Progress::default());
        assert!(d.join("sub").is_dir());
        assert_eq!(result.undo, Some(crate::undo::UndoEntry::Created { paths: vec![d.join("sub")] }));
        let again = new_item_job(&d.join("sub"), true, ConflictPolicy::Ask, &Progress::default());
        assert_eq!(again.outcome.errors[0].message, "Already exists");
        assert_eq!(again.undo, None);
    }
}
