//! Permanent delete and move to trash. Links are removed as links; their targets are never touched. A read-only
//! flag in the way is taken off through [`Files::unlock`], which opens nothing to other users.

use super::copy::remove_entry;
use super::scan::is_link;
use super::{Files, OpContext, OpOutcome, Phase, Progress};
use crate::control::Control;
use std::fs;
use std::path::{Path, PathBuf};

/// Items per call to the trash (keeps cancel responsive and progress moving).
const TRASH_BATCH: usize = 20;

pub fn delete(sources: &[PathBuf], files: &dyn Files, control: &Control, progress: &Progress, outcome: &mut OpOutcome) {
    // Cancelled while counting: the partial count only feeds the progress of an operation that stops.
    let total: u64 = sources.iter().map(|s| super::scan::totals(s, control).0.items).sum();
    progress.set_totals(0, total);
    progress.set_phase(Phase::Running);
    for src in sources {
        if control.checkpoint().is_err() {
            break;
        }
        if src.symlink_metadata().is_err() {
            outcome.error(src, crate::i18n::t("common.not_found"));
            continue;
        }
        if remove_tree(src, files, control, Some(progress), outcome) {
            outcome.deleted.push(src.clone());
        }
    }
}

pub fn trash(sources: &[PathBuf], ctx: &OpContext, control: &Control, progress: &Progress, outcome: &mut OpOutcome) {
    progress.set_totals(0, sources.len() as u64);
    progress.set_phase(Phase::Running);
    for batch in sources.chunks(TRASH_BATCH) {
        if control.checkpoint().is_err() {
            break;
        }
        if let Some(first) = batch.first() {
            progress.set_current(first);
        }
        let failed = ctx.trash.trash(batch);
        for path in batch {
            match failed.iter().find(|(p, _)| p == path) {
                Some((_, message)) => outcome.error(path, message.clone()),
                None if path.symlink_metadata().is_ok() => {
                    outcome.error(path, crate::i18n::t("ops.still_exists_after_moving"))
                }
                None => outcome.trashed.push(path.clone()),
            }
        }
        progress.add_items(batch.len() as u64);
    }
}

/// Deletes `path` with everything below it: files first, then folders deepest first. Links are removed
/// without entering them. Continues after errors; returns true if everything was removed.
pub fn remove_tree(
    path: &Path,
    files: &dyn Files,
    control: &Control,
    progress: Option<&Progress>,
    outcome: &mut OpOutcome,
) -> bool {
    let mut ok = true;
    let mut folders: Vec<PathBuf> = Vec::new();
    let mut stack: Vec<PathBuf> = vec![path.to_path_buf()];
    while let Some(p) = stack.pop() {
        if control.checkpoint().is_err() {
            return false;
        }
        let Ok(meta) = p.symlink_metadata() else { continue };
        files.unlock(&p, &meta);
        if meta.is_dir() && !is_link(&meta) {
            match fs::read_dir(&p) {
                Ok(entries) => stack.extend(entries.filter_map(Result::ok).map(|e| e.path())),
                Err(e) => {
                    outcome.error(&p, e.to_string());
                    ok = false;
                }
            }
            folders.push(p);
            continue;
        }
        if let Some(progress) = progress {
            progress.set_current(&p);
        }
        // A link to a folder is a directory entry on Windows and a file on Linux.
        let removed = if is_link(&meta) { remove_entry(&p) } else { fs::remove_file(&p) };
        if let Err(e) = removed {
            outcome.error(&p, e.to_string());
            ok = false;
        }
        if let Some(progress) = progress {
            progress.add_items(1);
        }
    }
    // Parents were pushed before their children: remove in reverse order.
    for dir in folders.iter().rev() {
        if let Err(e) = fs::remove_dir(dir) {
            // A folder that still has failed children: its error was reported already.
            if ok {
                outcome.error(dir, e.to_string());
            }
            ok = false;
        }
        if let Some(progress) = progress {
            progress.add_items(1);
        }
    }
    ok
}
