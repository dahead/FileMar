//! Totals of bytes and items for the progress display, on any file system. Linked folders are not entered.

use crate::control::{Cancelled, Completion, Control};
use crate::vfs::{Entry, Vfs};

/// Bytes and items counted, a folder counting as one item besides what is in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub bytes: u64,
    pub items: u64,
}

impl Totals {
    /// The single item `entry` (a folder without what is in it).
    pub(super) fn one(entry: &Entry) -> Totals {
        Totals { bytes: entry.bytes(), items: 1 }
    }

    fn add(&mut self, entry: &Entry) {
        self.items += 1;
        self.bytes += entry.bytes();
    }
}

/// Totals of `path` including everything below it; partial once `control` is cancelled.
pub(super) fn totals<F: Vfs>(fs: &F, path: &F::Path, control: &Control) -> Totals {
    let mut t = Totals::default();
    let _ = add_totals(fs, path, &mut t, control, &|_| false);
    t
}

/// Adds the totals of `path` and everything below it to `t`; ends early ([`Completion::Stopped`], `t` partial) when
/// an item is left to count once `control` is cancelled or `limit` (it sees the totals counted so far) says enough.
/// Bytes are what a copy moves ([`Entry::bytes`]).
pub(crate) fn add_totals<F: Vfs>(
    fs: &F,
    path: &F::Path,
    t: &mut Totals,
    control: &Control,
    limit: &dyn Fn(&Totals) -> bool,
) -> Completion {
    if control.is_cancelled() || limit(t) {
        return Completion::Stopped;
    }
    let Ok(Some(root)) = fs.stat(path) else { return Completion::Done };
    t.add(&root);
    if !root.is_dir() {
        return Completion::Done;
    }
    // Cancelled with `control`, or once `limit` says enough: a listing then stops before its next item.
    let stop = control.child();
    if limit(t) {
        stop.cancel();
    }
    let mut folders: Vec<F::Path> = vec![path.clone()];
    while let Some(folder) = folders.pop() {
        let listed = fs.list(
            &folder,
            &mut |child, entry| {
                let Ok(entry) = entry else { return };
                t.add(&entry);
                if entry.is_dir() {
                    folders.push(child.clone());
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
