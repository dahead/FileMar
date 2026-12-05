//! Permanent delete on any file system. Links are removed as links; their targets are never touched. On this
//! computer a read-only flag in the way is taken off ([`Vfs::unlock`]), which opens nothing to other users. Servers
//! have no trash: their items always go for good.

use super::paths::{error_at, shown};
use super::start::{resolve, sides};
use crate::control::{Cancelled, Control};
use crate::path::ItemPath;
use crate::transfer::file_ops::op::{OpContext, OpOutcome};
use crate::transfer::file_ops::progress::{Phase, Progress};
use crate::transfer::file_ops::sides::Side;
use crate::vfs::{EntryKind, FolderReads, Vfs};
use filemar_i18n::t;

/// An item of a walk that removes a tree, and what it is where the listing said so.
struct Pending<P> {
    path: P,
    kind: Option<EntryKind>,
}

/// Deletes `sources` with everything below them, counted first (items).
pub(crate) fn delete(
    sources: &[ItemPath],
    ctx: &OpContext,
    control: &Control,
    progress: &Progress,
    outcome: &mut OpOutcome,
) {
    // Counted first: a server folder is read twice.
    let mut sides = sides(ctx, FolderReads::Twice);
    let resolved: Vec<Side> = sources.iter().filter_map(|s| resolve(&mut sides, s, outcome)).collect();
    // Cancelled while counting: the partial count only feeds the progress of an operation that stops.
    let total: u64 = resolved.iter().map(|side| sides.totals(side, control).items).sum();
    progress.set_totals(0, total);
    progress.set_phase(Phase::Running);
    for side in &resolved {
        if control.checkpoint().is_err() {
            break;
        }
        match side {
            Side::Local(path) => delete_one(sides.local(), path, control, progress, outcome),
            Side::Server(fs, path) => delete_one(&**fs, path, control, progress, outcome),
        }
    }
}

/// Deletes the top-level source `src` of `fs` with everything below it.
fn delete_one<F: Vfs>(fs: &F, src: &F::Path, control: &Control, progress: &Progress, outcome: &mut OpOutcome) {
    let entry = match fs.stat(src) {
        Ok(Some(entry)) => entry,
        Ok(None) => return outcome.errors.push(error_at(fs, src, t("common.not_found"))),
        Err(e) => return outcome.errors.push(error_at(fs, src, e.to_string())),
    };
    fs.unlock(src, &entry);
    if remove_tree(fs, src, entry.kind(), control, progress, outcome) {
        outcome.deleted.push(shown(fs, src));
    }
}

/// Deletes `path` (`kind`) with everything below it: files first, then folders deepest first. Links are removed
/// without entering them. Continues after errors; returns true if everything was removed.
fn remove_tree<F: Vfs>(
    fs: &F,
    path: &F::Path,
    kind: EntryKind,
    control: &Control,
    progress: &Progress,
    outcome: &mut OpOutcome,
) -> bool {
    let mut ok = true;
    let mut folders: Vec<F::Path> = Vec::new();
    let mut stack = vec![Pending { path: path.clone(), kind: Some(kind) }];
    while let Some(Pending { path: p, kind }) = stack.pop() {
        if control.checkpoint().is_err() {
            return false;
        }
        // An item the listing did not describe is looked at in its turn (and unlocked: its removal needs that).
        let kind = match kind {
            Some(kind) => kind,
            None => {
                let Ok(Some(entry)) = fs.stat(&p) else { continue };
                fs.unlock(&p, &entry);
                entry.kind()
            }
        };
        if kind == EntryKind::Dir {
            let listed = fs.list_paths(&p, &mut |path, kind| stack.push(Pending { path, kind }), control);
            match listed {
                Err(e) if Cancelled::is(&e) => return false,
                Err(e) => {
                    outcome.errors.push(error_at(fs, &p, e.to_string()));
                    ok = false;
                }
                Ok(()) => {}
            }
            folders.push(p);
            continue;
        }
        progress.set_current(&shown(fs, &p));
        if let Err(e) = fs.remove(&p, kind) {
            outcome.errors.push(error_at(fs, &p, e.to_string()));
            ok = false;
        }
        progress.add_items(1);
    }
    // Parents were pushed before their children: remove in reverse order.
    for dir in folders.iter().rev() {
        if let Err(e) = fs.remove(dir, EntryKind::Dir) {
            // A folder that still has failed children: its error was reported already.
            if ok {
                outcome.errors.push(error_at(fs, dir, e.to_string()));
            }
            ok = false;
        }
        progress.add_items(1);
    }
    ok
}
