//! Scan phase: totals of bytes and items for the progress display. Linked folders are not entered.

use crate::control::Control;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub bytes: u64,
    pub items: u64,
}

/// Totals of one path including everything below it.
pub fn totals(path: &Path, control: &Control) -> Totals {
    totals_until(path, &|| control.is_cancelled())
}

/// [`totals`] that ends early (with what it counted so far) once `stop` says so.
pub fn totals_until(path: &Path, stop: &dyn Fn() -> bool) -> Totals {
    let mut t = Totals::default();
    add_totals(path, &mut t, &|_| stop());
    t
}

/// Adds the totals of `path` and everything below it to `t`; ends early once `stop` says so (it sees the totals
/// counted so far).
pub(crate) fn add_totals(path: &Path, t: &mut Totals, stop: &dyn Fn(&Totals) -> bool) {
    let mut stack: Vec<PathBuf> = vec![path.to_path_buf()];
    while let Some(p) = stack.pop() {
        if stop(t) {
            break;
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
}

/// True for symbolic links and (on Windows) junctions, also when they point to folders.
pub fn is_link(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}
