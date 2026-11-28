//! Totals of bytes and items for the progress display, on any file system. Linked folders are not entered.

use crate::control::{Cancelled, Completion, Control};
use crate::vfs::{EntryKind, Vfs};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Totals {
    pub bytes: u64,
    pub items: u64,
}

/// Totals of `path` including everything below it; partial once `control` is cancelled.
pub(super) fn totals(fs: &dyn Vfs, path: &Path, control: &Control) -> Totals {
    let mut t = Totals::default();
    let _ = add_totals(fs, path, &mut t, control, &|_| false);
    t
}

/// Adds the totals of `path` and everything below it to `t`; ends early ([`Completion::Stopped`], `t` partial) when
/// an item is left to count once `control` is cancelled or `limit` (it sees the totals counted so far) says enough.
/// A link counts no bytes on this computer (it is copied as a link); on a server its target's (it is copied as its
/// target).
pub(crate) fn add_totals(
    fs: &dyn Vfs,
    path: &Path,
    t: &mut Totals,
    control: &Control,
    limit: &dyn Fn(&Totals) -> bool,
) -> Completion {
    if control.is_cancelled() || limit(t) {
        return Completion::Stopped;
    }
    let Ok(Some(root)) = fs.stat(path) else { return Completion::Done };
    let link_bytes = fs.local().is_none();
    let add = |kind: EntryKind, size: u64, t: &mut Totals| {
        t.items += 1;
        if kind == EntryKind::File || kind == EntryKind::Special || kind == EntryKind::Link && link_bytes {
            t.bytes += size;
        }
    };
    add(root.kind(), root.size(), t);
    if !root.is_dir() {
        return Completion::Done;
    }
    // Cancelled with `control`, or once `limit` says enough: a listing then stops before its next item.
    let stop = control.child();
    if limit(t) {
        stop.cancel();
    }
    let mut folders: Vec<PathBuf> = vec![path.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let listed = fs.list(
            &folder,
            &mut |child, entry| {
                let Ok(entry) = entry else { return };
                add(entry.kind(), entry.size(), t);
                if entry.is_dir() {
                    folders.push(child.to_path_buf());
                }
                if limit(t) {
                    stop.cancel();
                }
            },
            &stop,
        );
        if listed.is_err_and(|e| Cancelled::is(&e)) {
            return Completion::Stopped;
        }
    }
    Completion::Done
}
