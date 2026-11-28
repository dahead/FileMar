//! Scan phase: totals of bytes and items for the progress display. Linked folders are not entered.

use crate::control::{Completion, Control};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Totals {
    pub bytes: u64,
    pub items: u64,
}

/// Totals of one path including everything below it; once `control` is cancelled it ends early with what it
/// counted so far ([`Completion::Stopped`]).
pub fn totals(path: &Path, control: &Control) -> (Totals, Completion) {
    let mut t = Totals::default();
    let completion = add_totals(path, &mut t, control, &|_| false);
    (t, completion)
}

/// Adds the totals of `path` and everything below it to `t`; ends early ([`Completion::Stopped`], `t` partial) once
/// `control` is cancelled or `limit` (it sees the totals counted so far) says enough.
pub(crate) fn add_totals(
    path: &Path,
    t: &mut Totals,
    control: &Control,
    limit: &dyn Fn(&Totals) -> bool,
) -> Completion {
    let mut stack: Vec<PathBuf> = vec![path.to_path_buf()];
    while let Some(p) = stack.pop() {
        if control.is_cancelled() || limit(t) {
            return Completion::Stopped;
        }
        let Ok(meta) = p.symlink_metadata() else { continue };
        t.items += 1;
        if meta.is_dir() {
            if let Ok(entries) = fs::read_dir(&p) {
                stack.extend(entries.filter_map(Result::ok).map(|e| e.path()));
            }
        } else if !meta.file_type().is_symlink() {
            t.bytes += meta.len();
        }
    }
    Completion::Done
}

/// True for symbolic links and (on Windows) junctions, also when they point to folders.
pub fn is_link(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}
