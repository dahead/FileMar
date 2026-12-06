//! Move to the recycle bin / trash through the platform's [`Trash`](super::op::Trash), in batches.

use super::cause::OpCause;
use super::op::{OpContext, OpError, OpOutcome};
use super::progress::{Phase, Progress};
use crate::control::Control;
use crate::path::LocalPath;
use std::path::PathBuf;

/// Items per call to the trash (keeps cancel responsive and progress moving).
const TRASH_BATCH: usize = 20;

pub(super) fn trash(
    sources: &[&LocalPath],
    ctx: &OpContext,
    control: &Control,
    progress: &Progress,
    outcome: &mut OpOutcome,
) {
    progress.set_totals(0, sources.len() as u64);
    progress.set_phase(Phase::Running);
    for batch in sources.chunks(TRASH_BATCH) {
        if control.checkpoint().is_err() {
            break;
        }
        if let Some(first) = batch.first() {
            progress.set_current(first);
        }
        let paths: Vec<PathBuf> = batch.iter().map(|p| p.to_path_buf()).collect();
        let failed = ctx.trash.trash(&paths);
        for path in paths {
            match failed.iter().find(|e| e.path.as_ref() == Some(&path)) {
                Some(e) => outcome.errors.push(OpError::at(&path, e.cause.clone())),
                None if path.symlink_metadata().is_ok() => {
                    outcome.errors.push(OpError::at(&path, OpCause::StillExists))
                }
                None => outcome.trashed.push(path),
            }
        }
        progress.add_items(batch.len() as u64);
    }
}
