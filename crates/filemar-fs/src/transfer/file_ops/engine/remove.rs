//! After a move by copying: the source's removal. Only what was copied goes (never what appeared in the source
//! meanwhile; a folder that is not empty then stays), and the move is recorded once the source is gone.

use crate::transfer::file_ops::op::{OpError, OpOutcome};
use crate::vfs::{Entry, EntryKind, Vfs};
use std::path::{Path, PathBuf};

/// Removes `copied` (files before their folders; `kinds`: what each is, for a source on a server) from `fs` and
/// records the move of `src` to `dest` when `src` is gone.
pub(super) fn remove_copied(
    fs: &dyn Vfs,
    copied: Vec<PathBuf>,
    kinds: Vec<EntryKind>,
    src: &Path,
    dest: &Path,
    outcome: &mut OpOutcome,
) {
    let mut first_error = None;
    let mut kinds = kinds.into_iter();
    for path in copied {
        let removed = match fs.local() {
            Some(local) => {
                let Ok(meta) = path.symlink_metadata() else { continue };
                local.files().unlock(&path, &meta);
                fs.remove(&path, Entry::local(meta).kind())
            }
            None => {
                let Some(kind) = kinds.next() else { break };
                fs.remove(&path, kind)
            }
        };
        if let Err(e) = removed {
            first_error.get_or_insert(e.to_string());
        }
    }
    if let Some(detail) = first_error {
        outcome.errors.push(OpError::at(src, filemar_i18n::tf!("ops.copied_but_source_not", detail)));
    }
    if !matches!(fs.stat(src), Ok(Some(_))) {
        outcome.moved.push((src.to_path_buf(), dest.to_path_buf()));
    }
}
