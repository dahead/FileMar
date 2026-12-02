use crate::common::trash_folder;
use crate::types::{TrashEntry, TrashPurged, TrashRestored};
use filemar_fs::path::LocalPath;
use filemar_fs::transfer::Trash;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

/// The system trash ([`crate::Platform::trash_bin`]).
pub trait TrashBin: Send + Sync {
    fn trash(&self) -> Arc<dyn Trash>;
    /// How much the system trash takes from the volume of the local path `path`: `None` where nothing goes to the
    /// trash there (a network or removable drive, a volume without a trash, or one set to delete at once), else the
    /// most bytes it holds (`u64::MAX`: no limit known). Blocking: call it from a worker.
    fn trash_room(&self, path: &LocalPath) -> Option<u64>;
    /// Where the content of the trash item `id` lies (Windows: the id is that path; Linux: `files/` next to the
    /// `info/*.trashinfo` the id names).
    fn trash_content(&self, id: &std::ffi::OsStr) -> PathBuf;
    /// The items of the trash, newest first. Blocking: call it from a worker.
    fn trash_items(&self) -> io::Result<Vec<TrashEntry>> {
        trash_folder::list(&|id| self.trash_content(id))
    }
    /// Restores the trash items `ids` one by one with one listing of the trash: `each(i, what)` hears what became
    /// of `ids[i]` and returns false to stop there. An item whose original place is taken stays in the trash.
    /// Blocking.
    fn trash_restore_each(&self, ids: &[std::ffi::OsString], each: &mut dyn FnMut(usize, TrashRestored) -> bool) {
        trash_folder::restore_each(ids, each);
    }
    /// Deletes the trash items `ids` for good one by one (`None`: every item, empties the trash) with one listing of
    /// the trash: `each` hears how many there are, then of each item as it starts and ends, and returns false to
    /// stop. Ids no longer in the trash are skipped. Fails only when the trash cannot be listed. Blocking.
    fn trash_purge_each(
        &self,
        ids: Option<&[std::ffi::OsString]>,
        each: &mut dyn FnMut(TrashPurged) -> bool,
    ) -> io::Result<()> {
        trash_folder::purge_each(ids, each)
    }
}
