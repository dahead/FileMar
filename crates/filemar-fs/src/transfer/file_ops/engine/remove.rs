//! After a move by copying: the source's removal. Only what was copied goes (never what appeared in the source
//! meanwhile; a folder that is not empty then stays), and the move is recorded once the source is gone.

use super::copier::Copied;
use super::paths::{error_at, exists, shown};
use crate::transfer::file_ops::cause::OpCause;
use crate::transfer::file_ops::op::{Move, OpOutcome};
use crate::vfs::{EntryKind, Vfs};
use std::path::PathBuf;

/// Removes `copied` (files before their folders) from `fs` and records the move of `src` to `dest` (as the outcome
/// names it) when `src` is gone.
pub(super) fn remove_copied<F: Vfs>(
    fs: &F,
    copied: Vec<Copied<F::Path>>,
    src: &F::Path,
    dest: PathBuf,
    outcome: &mut OpOutcome,
) {
    // Every folder first: its files are removed before it, and they need a folder that lets them go.
    for item in copied.iter().filter(|item| item.kind == EntryKind::Dir) {
        fs.unlock_copied_folder(&item.path);
    }
    let mut first_error = None;
    for item in &copied {
        if let Err(e) = fs.remove_copied(&item.path, item.kind) {
            first_error.get_or_insert(e);
        }
    }
    if let Some(e) = first_error {
        outcome.errors.push(error_at(fs, src, OpCause::SourceKept(e.into())));
    }
    if !exists(fs, src) {
        outcome.moved.push(Move { from: shown(fs, src), to: dest });
    }
}
