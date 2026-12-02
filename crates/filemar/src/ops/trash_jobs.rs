//! Jobs on the trash that need the platform: restoring items by their ids (undoable: undo moves them to the trash
//! again) and deleting items or all of it for good (not undoable; the caller asked the user).

use filemar_core::job::JobResult;
use filemar_fs::control::Control;
use filemar_fs::transfer::{OpError, OpOutcome, Phase, Progress};
use filemar_i18n::t;
use filemar_platform::{TrashPurged, TrashRestored};
use std::ffi::OsString;
use std::path::PathBuf;

fn error(outcome: &mut OpOutcome, path: PathBuf, message: impl Into<String>) {
    outcome.errors.push(OpError { path, message: message.into() });
}

/// Restores the trash items whose ids are in `ids`, one by one, so each failure is reported for its item, with one
/// listing of the trash for all of them. An item whose original place is taken stays in the trash.
pub(super) fn restore(ids: &[OsString], control: &Control, progress: &Progress) -> JobResult {
    let platform = filemar_platform::current();
    let mut outcome = OpOutcome::default();
    progress.set_totals(0, ids.len() as u64);
    progress.set_phase(Phase::Running);
    if control.checkpoint().is_err() {
        return JobResult::created(outcome);
    }
    platform.trash_bin().trash_restore_each(ids, &mut |i, what| {
        match what {
            TrashRestored::Done(path) => {
                progress.set_current(&path);
                outcome.created.push(path);
            }
            TrashRestored::Failed(e) => {
                progress.set_current(&e.path);
                outcome.errors.push(e);
            }
            TrashRestored::NotFound => error(&mut outcome, PathBuf::from(&ids[i]), t("ops.not_trash")),
        }
        progress.add_items(1);
        control.checkpoint().is_ok()
    });
    JobResult::created(outcome)
}

/// Deletes the trash items `ids` for good (`None`: everything, empties the trash), one by one, so the card shows
/// how far it is and Cancel stops between items.
pub(super) fn purge(ids: Option<&[OsString]>, control: &Control, progress: &Progress) -> JobResult {
    let platform = filemar_platform::current();
    let mut outcome = OpOutcome::default();
    // Until the trash is listed the card shows it is still looking (scanning).
    let listed = platform.trash_bin().trash_purge_each(ids, &mut |what| {
        match what {
            TrashPurged::Count(n) => {
                progress.set_totals(0, n as u64);
                progress.set_phase(Phase::Running);
            }
            TrashPurged::Started(path) => progress.set_current(&path),
            TrashPurged::Done(_) => progress.add_items(1),
            TrashPurged::Failed(e) => {
                outcome.errors.push(e);
                progress.add_items(1);
            }
        }
        control.checkpoint().is_ok()
    });
    if let Err(e) = listed {
        error(&mut outcome, PathBuf::new(), e.to_string());
    }
    JobResult { outcome, undo: None }
}
