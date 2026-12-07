//! Runs one file operation on the calling thread: copy and move through the engine, delete, trash.

use super::cause::OpCause;
use super::engine;
use super::op::{OpContext, OpError, OpOutcome, OpRequest};
use super::progress::{Phase, Progress};
use super::trash;
use crate::control::Control;
use crate::path::{ItemPath, LocalPath};

/// Runs `request` on the calling thread.
pub fn run(request: &OpRequest, ctx: &OpContext, control: &Control, progress: &Progress) -> OpOutcome {
    progress.set_phase(Phase::Scanning);
    let mut outcome = OpOutcome::default();
    match request {
        OpRequest::Transfer { mode, sources, target } => {
            engine::run(sources, *mode, target, ctx, control, progress, &mut outcome)
        }
        OpRequest::Delete { sources } => engine::delete(sources, ctx, control, progress, &mut outcome),
        // Servers have no trash.
        OpRequest::Trash { sources } if request.involves_server() => {
            for source in sources {
                outcome.errors.push(OpError::at(&source.to_path_buf(), OpCause::NoTrashOnServer));
            }
        }
        OpRequest::Trash { sources } => {
            let sources: Vec<&LocalPath> = sources.iter().filter_map(ItemPath::local).collect();
            trash::trash(&sources, ctx, control, progress, &mut outcome)
        }
    }
    outcome.cancelled = control.is_cancelled();
    progress.set_phase(if outcome.cancelled { Phase::Cancelled } else { Phase::Done });
    outcome
}
