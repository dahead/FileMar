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
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| io::Error::other(crate::i18n::t("ops.no_target_folder")))?;
    let name = path.file_name().ok_or_else(|| io::Error::other(crate::i18n::t("ops.no_name")))?;
    let path = match conflict {
        ConflictPolicy::Fixed(Resolution::KeepBoth) => unique_name(parent, name, folder, ""),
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
