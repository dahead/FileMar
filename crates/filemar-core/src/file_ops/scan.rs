//! Scan phase: totals of bytes and items on this computer for the progress display and the job queue. Linked
//! folders are not entered.

use crate::control::{Completion, Control};
use crate::paths::PathCase;
use crate::vfs::Files;
use crate::vfs::LocalFs;
use std::fs;
use std::path::Path;
use std::sync::{Arc, OnceLock};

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

/// Adds the totals of `path` and everything below it to `t`; ends early ([`Completion::Stopped`], `t` partial) when
/// an item is left to count once `control` is cancelled or `limit` (it sees the totals counted so far, after each
/// item) says enough.
pub(crate) fn add_totals(
    path: &Path,
    t: &mut Totals,
    control: &Control,
    limit: &dyn Fn(&Totals) -> bool,
) -> Completion {
    super::engine::add_totals(local(), path, t, control, limit)
}

/// This computer's file system for counting, which needs nothing of the platform's [`Files`].
fn local() -> &'static LocalFs {
    struct Portable;
    impl Files for Portable {}
    static LOCAL: OnceLock<LocalFs> = OnceLock::new();
    LOCAL.get_or_init(|| LocalFs::new(Arc::new(Portable), PathCase::default()))
}

/// True for symbolic links and (on Windows) junctions, also when they point to folders.
pub fn is_link(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}
