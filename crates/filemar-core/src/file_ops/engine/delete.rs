//! Permanent delete on any file system. Links are removed as links; their targets are never touched. On this
//! computer a read-only flag in the way is taken off through [`Files::unlock`](crate::file_ops::Files), which
//! opens nothing to other users. Servers have no trash: their items always go for good.

use super::totals::totals;
use super::{resolve, sides};
use crate::control::{Cancelled, Control};
use crate::file_ops::{OpContext, OpOutcome, Phase, Progress};
use crate::i18n::t;
use crate::remote::is_remote;
use crate::vfs::{Entry, EntryKind, Vfs};
use std::path::{Path, PathBuf};

/// Deletes `sources` with everything below them, counted first (items).
pub fn delete(sources: &[PathBuf], ctx: &OpContext, control: &Control, progress: &Progress, outcome: &mut OpOutcome) {
    let mut sides = sides(ctx, sources.iter().any(|s| is_remote(s)));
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
                outcome.error(src, e.to_string());
                continue;
            }
            _ => {
                outcome.error(src, t("common.not_found"));
                continue;
            }
        };
        if remove_tree(&**fs, src, entry, control, progress, outcome) {
            outcome.deleted.push(src.clone());
        }
    }
}

/// Deletes `path` (`entry`) with everything below it: files first, then folders deepest first. Links are removed
/// without entering them. Continues after errors; returns true if everything was removed.
fn remove_tree(
    fs: &dyn Vfs,
    path: &Path,
    entry: Entry,
    control: &Control,
    progress: &Progress,
    outcome: &mut OpOutcome,
) -> bool {
    let mut ok = true;
    let mut folders: Vec<PathBuf> = Vec::new();
    let mut stack: Vec<(PathBuf, Entry)> = vec![(path.to_path_buf(), entry)];
    while let Some((p, meta)) = stack.pop() {
        if control.checkpoint().is_err() {
            return false;
        }
        if let (Some(local), Some(std)) = (fs.local(), meta.std()) {
            local.files().unlock(&p, std);
        }
        if meta.is_dir() {
            let listed = fs.list(
                &p,
                &mut |child, entry| {
                    if let Ok(entry) = entry {
                        stack.push((child.to_path_buf(), entry));
                    }
                },
                control,
            );
            match listed {
                Err(e) if Cancelled::is(&e) => return false,
                Err(e) => {
                    outcome.error(&p, e.to_string());
                    ok = false;
                }
                Ok(()) => {}
            }
            folders.push(p);
            continue;
        }
        progress.set_current(&p);
        if let Err(e) = fs.remove(&p, meta.kind()) {
            outcome.error(&p, e.to_string());
            ok = false;
        }
        progress.add_items(1);
    }
    // Parents were pushed before their children: remove in reverse order.
    for dir in folders.iter().rev() {
        if let Err(e) = fs.remove(dir, EntryKind::Dir) {
            // A folder that still has failed children: its error was reported already.
            if ok {
                outcome.error(dir, e.to_string());
            }
            ok = false;
        }
        progress.add_items(1);
    }
    ok
}
