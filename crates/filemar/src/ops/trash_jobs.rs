//! Jobs on the trash that need the platform: restoring items by their ids (undoable: undo moves them to the trash
//! again) and emptying it (not undoable; the caller asked the user).

use filemar_core::control::Control;
use filemar_core::file_ops::{JobResult, OpError, OpOutcome, Phase, Progress};
use filemar_core::i18n::t;
use filemar_platform::{Platform, TrashRestored};
use std::ffi::OsString;
use std::path::PathBuf;

fn error(outcome: &mut OpOutcome, path: PathBuf, message: impl Into<String>) {
    outcome.errors.push(OpError { path, message: message.into() });
}

/// Restores the trash items whose ids are in `ids`, one by one, so each failure is reported for its item, with one
/// listing of the trash for all of them. An item whose original place is taken stays in the trash.
pub fn restore(ids: &[OsString], platform: &dyn Platform, control: &Control, progress: &Progress) -> JobResult {
    let mut outcome = OpOutcome::default();
    progress.set_totals(0, ids.len() as u64);
    progress.set_phase(Phase::Running);
    if control.checkpoint().is_err() {
        return JobResult::created(outcome);
    }
    platform.trash_restore_each(ids, &mut |i, what| {
        match what {
            TrashRestored::Done(path) => {
                progress.set_current(&path);
                outcome.created.push(path);
            }
            TrashRestored::Failed(path, message) => {
                progress.set_current(&path);
                error(&mut outcome, path, message);
            }
            TrashRestored::NotFound => error(&mut outcome, PathBuf::from(&ids[i]), t("Not in the trash")),
        }
        progress.add_items(1);
        control.checkpoint().is_ok()
    });
    JobResult::created(outcome)
}

/// Deletes everything in the trash for good.
pub fn empty(platform: &dyn Platform, progress: &Progress) -> JobResult {
    progress.set_totals(0, 1);
    progress.set_phase(Phase::Running);
    let mut outcome = OpOutcome::default();
    if let Err(e) = platform.trash_purge(None) {
        error(&mut outcome, PathBuf::new(), e);
    }
    progress.add_items(1);
    JobResult { outcome, undo: None }
}
