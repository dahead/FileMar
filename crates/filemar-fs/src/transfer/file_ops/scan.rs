//! Scan phase: totals of bytes and items on this computer for the progress display and the job queue. Linked
//! folders are not entered.

pub(crate) use super::totals::Totals;
use crate::control::{Completion, Control};
use crate::path::{LocalPath, PathCase};
use crate::vfs::Files;
use crate::vfs::LocalFs;
use std::fs;
use std::sync::{Arc, OnceLock};

/// Totals of one path including everything below it; once `control` is cancelled it ends early with what it
/// counted so far ([`Completion::Stopped`]).
pub(crate) fn totals(path: &LocalPath, control: &Control) -> (Totals, Completion) {
    let mut t = Totals::default();
    let completion = add_totals(path, &mut t, control, &|_| false);
    (t, completion)
}

/// Adds the totals of `path` and everything below it to `t`; ends early ([`Completion::Stopped`], `t` partial) when
/// an item is left to count once `control` is cancelled or `limit` (it sees the totals counted so far, after each
/// item) says enough.
pub(crate) fn add_totals(
    path: &LocalPath,
    t: &mut Totals,
    control: &Control,
    limit: &dyn Fn(&Totals) -> bool,
) -> Completion {
    super::totals::add_totals(local(), path, t, control, limit)
}

/// This computer's file system for counting, which needs nothing of the platform's [`Files`].
fn local() -> &'static LocalFs {
    struct Portable;
    impl Files for Portable {}
    // Made on first use; shared because it holds no state of a caller.
    static LOCAL: OnceLock<LocalFs> = OnceLock::new();
    LOCAL.get_or_init(|| LocalFs::new(Arc::new(Portable), PathCase::default()))
}

/// True for symbolic links and (on Windows) junctions, also when they point to folders.
pub(crate) fn is_link(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}
