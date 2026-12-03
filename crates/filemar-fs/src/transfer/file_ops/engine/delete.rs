//! Permanent delete on any file system. Links are removed as links; their targets are never touched. On this
//! computer a read-only flag in the way is taken off through [`Files::unlock`](crate::vfs::Files), which
//! opens nothing to other users. Servers have no trash: their items always go for good.

use super::start::{resolve, sides};
use crate::control::{Cancelled, Control};
use crate::path::ItemPath;
use crate::server::FolderReads;
use crate::transfer::file_ops::op::{OpContext, OpError, OpOutcome};
use crate::transfer::file_ops::progress::{Phase, Progress};
use crate::transfer::file_ops::totals::totals;
use crate::vfs::{EntryKind, Vfs};
use filemar_i18n::t;
use std::path::{Path, PathBuf};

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
    let resolved: Vec<_> = sources.iter().filter_map(|s| resolve(&mut sides, s, outcome)).collect();
    // Cancelled while counting: the partial count only feeds the progress of an operation that stops.
    let total: u64 = resolved.iter().map(|(fs, src)| totals(&**fs, src, control).items).sum();
    progress.set_totals(0, total);
    progress.set_phase(Phase::Running);
    for (fs, src) in &resolved {
        if control.checkpoint().is_err() {
            break;
        }
        let entry = match fs.stat(src) {
            Ok(Some(entry)) => entry,
            Err(e) if fs.local().is_none() => {
                outcome.errors.push(OpError::at(src, e.to_string()));
                continue;
            }
            _ => {
                outcome.errors.push(OpError::at(src, t("common.not_found")));
                continue;
            }
        };
        if remove_tree(&**fs, src, entry.kind(), control, progress, outcome) {
            outcome.deleted.push(src.clone());
        }
    }
}

/// Deletes `path` (`kind`) with everything below it: files first, then folders deepest first. Links are removed
/// without entering them. Continues after errors; returns true if everything was removed.
fn remove_tree(
    fs: &dyn Vfs,
    path: &Path,
    kind: EntryKind,
    control: &Control,
    progress: &Progress,
    outcome: &mut OpOutcome,
) -> bool {
    let local = fs.local();
    let mut ok = true;
    let mut folders: Vec<PathBuf> = Vec::new();
    let mut stack: Vec<PathBuf> = vec![path.to_path_buf()];
    // What each of `stack` is, on a server; this computer looks at each item at its turn (unlocking needs that).
    let mut kinds: Vec<EntryKind> = if local.is_some() { Vec::new() } else { vec![kind] };
    while let Some(p) = stack.pop() {
        if control.checkpoint().is_err() {
            return false;
        }
        let kind = match local {
            Some(local) => {
                let Ok(Some(entry)) = fs.stat(&p) else { continue };
                if let Some(meta) = entry.std() {
                    local.files().unlock(&p, meta);
                }
                entry.kind()
            }
            None => match kinds.pop() {
                Some(kind) => kind,
                None => break,
            },
        };
        if kind == EntryKind::Dir {
            let listed = fs.list_paths(
                &p,
                &mut |child, kind| {
                    stack.push(child);
                    kinds.extend(kind);
                },
                control,
            );
            match listed {
                Err(e) if Cancelled::is(&e) => return false,
                Err(e) => {
                    outcome.errors.push(OpError::at(&p, e.to_string()));
                    ok = false;
                }
                Ok(()) => {}
            }
            folders.push(p);
            continue;
        }
        progress.set_current(&p);
        if let Err(e) = fs.remove(&p, kind) {
            outcome.errors.push(OpError::at(&p, e.to_string()));
            ok = false;
        }
        progress.add_items(1);
    }
    // Parents were pushed before their children: remove in reverse order.
    for dir in folders.iter().rev() {
        if let Err(e) = fs.remove(dir, EntryKind::Dir) {
            // A folder that still has failed children: its error was reported already.
            if ok {
                outcome.errors.push(OpError::at(dir, e.to_string()));
            }
            ok = false;
        }
        progress.add_items(1);
    }
    ok
}
