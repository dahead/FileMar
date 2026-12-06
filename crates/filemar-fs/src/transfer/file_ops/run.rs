//! Runs one file operation on the calling thread: copy and move through the engine, delete, trash.

use super::cause::OpCause;
use super::engine;
use super::op::{OpContext, OpError, OpKind, OpOutcome, OpRequest, TransferMode};
use super::progress::{Phase, Progress};
use super::trash;
use crate::control::Control;
use crate::path::{ItemPath, LocalPath};
use std::path::Path;

/// Runs `request` on the calling thread.
pub fn run(request: &OpRequest, ctx: &OpContext, control: &Control, progress: &Progress) -> OpOutcome {
    progress.set_phase(Phase::Scanning);
    let mut outcome = OpOutcome::default();
    let server = request.involves_server();
    match request.kind {
        OpKind::Copy => transfer(request, TransferMode::Copy, ctx, control, progress, &mut outcome),
        OpKind::Move => transfer(request, TransferMode::Move, ctx, control, progress, &mut outcome),
        OpKind::Delete => engine::delete(&request.sources, ctx, control, progress, &mut outcome),
        // Servers have no trash.
        OpKind::Trash if server => {
            for source in &request.sources {
                outcome.errors.push(OpError::at(&source.to_path_buf(), OpCause::NoTrashOnServer));
            }
        }
        OpKind::Trash => {
            let sources: Vec<&LocalPath> = request.sources.iter().filter_map(ItemPath::local).collect();
            trash::trash(&sources, ctx, control, progress, &mut outcome)
        }
    }
    outcome.cancelled = control.is_cancelled();
    progress.set_phase(if outcome.cancelled { Phase::Cancelled } else { Phase::Done });
    outcome
}

/// Copies or moves the sources of `request` into its target.
fn transfer(
    request: &OpRequest,
    mode: TransferMode,
    ctx: &OpContext,
    control: &Control,
    progress: &Progress,
    outcome: &mut OpOutcome,
) {
    match &request.target {
        Some(target) => engine::run(request, mode, target, ctx, control, progress, outcome),
        None => outcome.errors.push(OpError::at(Path::new(""), OpCause::NoTargetFolder)),
    }
}
