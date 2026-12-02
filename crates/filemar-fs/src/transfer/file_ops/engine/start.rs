//! Starting a copy or move: the file systems of the target and of each source, the count of the sources (on a
//! thread of its own on this computer, first where a server is involved), then the [`Engine`] source by source.

use super::pair::Pair;
use super::transfer::Engine;
use crate::control::Control;
use crate::path::{ItemPath, LocalPath};
use crate::transfer::file_ops::count::counted;
use crate::transfer::file_ops::op::{OpContext, OpError, OpKind, OpOutcome, OpRequest};
use crate::transfer::file_ops::progress::{Phase, Progress};
use crate::transfer::file_ops::sides::Sides;
use crate::transfer::file_ops::totals::{Totals, totals};
use crate::vfs::{LocalFs, Vfs, same_fs};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A path of the operation on its file system (`None`: it could not be reached; the error is reported).
pub(super) type Resolved = Option<(Arc<dyn Vfs>, PathBuf)>;

/// The file systems of an operation; `memo`: it counts before it works, so a server keeps its listings.
pub(super) fn sides(ctx: &OpContext, memo: bool) -> Sides {
    Sides::new(Arc::new(LocalFs::new(ctx.files.clone(), ctx.case)), ctx.hub, memo)
}

pub(super) fn resolve(sides: &mut Sides, path: &ItemPath, outcome: &mut OpOutcome) -> Resolved {
    match sides.resolve(path) {
        Ok(resolved) => Some(resolved),
        Err(e) => {
            outcome.errors.push(OpError::at(&path.to_path_buf(), e.to_string()));
            None
        }
    }
}

/// Copies or moves the sources of `request` into `target`. Every path on this computer: counted on a thread of
/// its own while the copy runs; otherwise counted first.
pub(crate) fn run(
    request: &OpRequest,
    target: &ItemPath,
    ctx: &OpContext,
    control: &Control,
    progress: &Progress,
    outcome: &mut OpOutcome,
) {
    let local = !request.involves_server();
    let mut sides = sides(ctx, !local);
    let Some((dst, target)) = resolve(&mut sides, target, outcome) else { return };
    let sources: Vec<Resolved> = request.sources.iter().map(|s| resolve(&mut sides, s, outcome)).collect();
    let moving = request.kind == OpKind::Move;
    progress.set_totals(0, 0);
    progress.set_phase(Phase::Running);
    let count = |i: usize, stop: &Control| match &sources[i] {
        Some((fs, src)) if local || !moving || !renames(&**fs, src, &*dst, &target) => totals(&**fs, src, stop),
        _ => Totals::default(),
    };
    counted(sources.len(), &count, local, control, progress, |counts| {
        let pair = Pair { src: &*dst, dst: &*dst };
        let mut engine = Engine::new(moving, ctx, control, progress, outcome, counts, pair);
        for (i, source) in sources.iter().enumerate() {
            if control.checkpoint().is_err() {
                break;
            }
            let Some((fs, src)) = source else { continue };
            engine.set_pair(Pair { src: &**fs, dst: &*dst });
            engine.top_level(src, &target, i);
        }
    });
}

/// A move of `src` into `target` on one file system that will be a rename: nothing in the way (or its own folder).
fn renames(fs: &dyn Vfs, src: &Path, dst: &dyn Vfs, target: &Path) -> bool {
    let (Some(parent), Some(name)) = (fs.parent(src), src.file_name()) else { return false };
    same_fs(fs, dst) && (dst.same_path(parent, target) || matches!(dst.stat(&dst.join(target, name)), Ok(None)))
}

/// Moves every `(source, destination)` pair on this computer (undo's): the destination is the new full path
/// (another name, also in the source's own folder). Conflicts, folder merging and the into-itself rule are as for a
/// move. The destination's folder must exist.
pub fn move_as(pairs: &[(LocalPath, LocalPath)], ctx: &OpContext, control: &Control, progress: &Progress) -> OpOutcome {
    let mut outcome = OpOutcome::default();
    let fs = LocalFs::new(ctx.files.clone(), ctx.case);
    progress.set_totals(0, 0);
    progress.set_phase(Phase::Running);
    let count = |i: usize, stop: &Control| totals(&fs, &pairs[i].0, stop);
    counted(pairs.len(), &count, true, control, progress, |counts| {
        let pair = Pair { src: &fs, dst: &fs };
        let mut engine = Engine::new(true, ctx, control, progress, &mut outcome, counts, pair);
        for (i, (src, dest)) in pairs.iter().enumerate() {
            if control.checkpoint().is_err() {
                break;
            }
            engine.top_level_as(src, dest, i);
        }
    });
    outcome
}
