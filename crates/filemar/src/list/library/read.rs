//! The library's side of reading the subfolders' shelves: which shelves the boards in view show, handed to
//! [`Shelves`](super::shelves::Shelves), and the readings' messages.

use super::Library;
use super::shelves::LibraryMsg;
use crate::list::view_cx::ViewMut;
use std::ffi::OsString;

impl Library {
    /// Starts reading the shelves of the boards in view that are not read (or stale), and cancels the readings of
    /// shelves out of view.
    pub(super) fn read_in_view(&mut self, vcx: &mut ViewMut<'_>) {
        let rows0 = self.rows.len() as u32;
        let mut wanted: Vec<u32> = Vec::new();
        for &(board, _) in &self.boards {
            if board >= rows0 {
                wanted.push(board - rows0 + 1);
            }
        }
        let in_view: Vec<OsString> = wanted
            .iter()
            .filter_map(|&s| self.shelved(&vcx.read())?.dirs.get(s as usize - 1))
            .map(|&i| vcx.core.listing().os_name(i).to_owned())
            .collect();
        self.shelves.read_in_view(vcx, in_view);
    }

    /// A message of reading `id` arrived; one of an older reading is dropped.
    pub(in crate::list) fn receive(&mut self, vcx: &mut ViewMut<'_>, id: u64, msg: LibraryMsg) {
        self.shelves.receive(vcx, id, msg);
    }
}
