//! Jobs on the trash that need the platform: restoring items by their ids (undoable: undo moves them to the trash
//! again) and emptying it (not undoable; the caller asked the user).

use filemar_core::control::Control;
use filemar_core::file_ops::{JobResult, OpError, OpOutcome, Phase, Progress};
use filemar_core::i18n::t;
use filemar_platform::Platform;
use std::path::PathBuf;

fn error(outcome: &mut OpOutcome, path: PathBuf, message: impl Into<String>) {
    outcome.errors.push(OpError { path, message: message.into() });
}

/// Restores the trash items whose ids (as [`Platform::trash_id_text`] wrote them) are in `ids`, one by one, so
/// each failure is reported for its item. An item whose original place is taken stays in the trash.
pub fn restore(ids: &[String], platform: &dyn Platform, control: &Control, progress: &Progress) -> JobResult {
    let mut outcome = OpOutcome::default();
    let items = match platform.trash_items() {
        Ok(items) => items,
        Err(e) => {
            error(&mut outcome, PathBuf::new(), e.to_string());
            return JobResult { outcome, undo: None };
        }
    };
    progress.set_totals(0, ids.len() as u64);
    progress.set_phase(Phase::Running);
    for text in ids {
        if control.checkpoint().is_err() {
            break;
        }
        let item = platform.trash_id_from_text(text).and_then(|id| items.iter().find(|i| i.id == id));
        match item {
            None => error(&mut outcome, PathBuf::from(text), t("Not in the trash")),
            Some(item) => {
                progress.set_current(&item.original);
                if item.original.symlink_metadata().is_ok() {
                    error(&mut outcome, item.original.clone(), t("Already exists"));
                } else {
                    match platform.trash_restore(std::slice::from_ref(&item.id)) {
                        Ok(()) => outcome.created.push(item.original.clone()),
                        Err(e) => error(&mut outcome, item.original.clone(), e),
                    }
                }
            }
        }
        progress.add_items(1);
    }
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
