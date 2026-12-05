//! Starting a copy or move: the file systems of the target and of each source, the count of the sources (on a
//! thread of its own on this computer, first where a server is involved), then the [`Engine`] source by source on
//! the [`Route`] from the source's file system to the target's.

use super::route::{Across, DstPath, Local, OneServer, Route, SrcPath};
use super::transfer::Engine;
use crate::control::Control;
use crate::path::{ItemPath, LocalPath};
use crate::transfer::file_ops::count::{Counting, counted};
use crate::transfer::file_ops::op::{OpContext, OpError, OpOutcome, OpRequest, TransferMode};
use crate::transfer::file_ops::progress::{Phase, Progress};
use crate::transfer::file_ops::sides::{Side, Sides};
use crate::transfer::file_ops::totals::{Totals, totals};
use crate::vfs::{FolderReads, LocalFs};
use std::sync::Arc;

/// The file systems of an operation that reads each server folder as often as `reads` says.
pub(super) fn sides(ctx: &OpContext, reads: FolderReads) -> Sides {
    Sides::new(LocalFs::new(ctx.files.clone(), ctx.case), ctx.hub, reads)
}

/// `path` on its file system; `None` (reported) when that cannot be reached.
pub(super) fn resolve(sides: &mut Sides, path: &ItemPath, outcome: &mut OpOutcome) -> Option<Side> {
    match sides.resolve(path) {
        Ok(side) => Some(side),
        Err(e) => {
            outcome.errors.push(OpError::new(path.to_path_buf(), e.to_string()));
            None
        }
    }
}

/// Work on the route of one source, whichever route it is.
trait OnRoute {
    type Out;
    fn on<R: Route>(self, route: R, src: &SrcPath<R>, target: &DstPath<R>) -> Self::Out;
}

/// Runs `work` on the route from `src` to `target`.
fn on_route<W: OnRoute>(local: &LocalFs, src: &Side, target: &Side, work: W) -> W::Out {
    match (src, target) {
        (Side::Local(src), Side::Local(target)) => work.on(Local(local), src, target),
        (Side::Local(src), Side::Server(dst, target)) => work.on(Across { src: local, dst: &**dst }, src, target),
        (Side::Server(fs, src), Side::Local(target)) => work.on(Across { src: &**fs, dst: local }, src, target),
        (Side::Server(fs, src), Side::Server(dst, target)) if Arc::ptr_eq(fs, dst) => {
            work.on(OneServer(fs), src, target)
        }
        (Side::Server(fs, src), Side::Server(dst, target)) => work.on(Across { src: &**fs, dst: &**dst }, src, target),
    }
}

/// Whether a move of the source into the target will be a rename ([`Route::will_rename`]).
struct WillRename;

impl OnRoute for WillRename {
    type Out = bool;

    fn on<R: Route>(self, route: R, src: &SrcPath<R>, target: &DstPath<R>) -> bool {
        route.will_rename(src, target)
    }
}

/// The top-level source `index` into the target.
struct TopLevel<'e, 'a> {
    engine: &'e mut Engine<'a>,
    index: usize,
}

impl OnRoute for TopLevel<'_, '_> {
    type Out = ();

    fn on<R: Route>(self, route: R, src: &SrcPath<R>, target: &DstPath<R>) {
        self.engine.top_level(route, src, target, self.index);
    }
}

/// Copies or moves (`mode`) the sources of `request` into `target`. Every path on this computer: counted on a
/// thread of its own while the copy runs; otherwise counted first.
pub(crate) fn run(
    request: &OpRequest,
    mode: TransferMode,
    target: &ItemPath,
    ctx: &OpContext,
    control: &Control,
    progress: &Progress,
    outcome: &mut OpOutcome,
) {
    let counting = if request.involves_server() { Counting::First } else { Counting::Alongside };
    let mut sides = sides(ctx, counting.folder_reads());
    let Some(dst) = resolve(&mut sides, target, outcome) else { return };
    let sources: Vec<Option<Side>> = request.sources.iter().map(|s| resolve(&mut sides, s, outcome)).collect();
    let (sides, local) = (&sides, sides.local());
    progress.set_totals(0, 0);
    progress.set_phase(Phase::Running);
    // Counted first, a move that will be a rename is not counted: it copies nothing.
    let needs_count = |src: &Side| match (counting, mode) {
        (Counting::Alongside, _) | (Counting::First, TransferMode::Copy) => true,
        (Counting::First, TransferMode::Move) => !on_route(local, src, &dst, WillRename),
    };
    let count = |i: usize, stop: &Control| match &sources[i] {
        Some(src) if needs_count(src) => sides.totals(src, stop),
        _ => Totals::default(),
    };
    counted(sources.len(), &count, counting, control, progress, |counts| {
        let mut engine = Engine::new(mode, ctx, control, progress, outcome, counts);
        for (index, source) in sources.iter().enumerate() {
            if control.checkpoint().is_err() {
                break;
            }
            let Some(src) = source else { continue };
            on_route(local, src, &dst, TopLevel { engine: &mut engine, index });
        }
    });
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
    counted(pairs.len(), &count, Counting::Alongside, control, progress, |counts| {
        let mut engine = Engine::new(TransferMode::Move, ctx, control, progress, &mut outcome, counts);
        for (i, (src, dest)) in pairs.iter().enumerate() {
            if control.checkpoint().is_err() {
                break;
            }
            engine.top_level_as(Local(&fs), src, dest, i);
        }
    });
    outcome
}
