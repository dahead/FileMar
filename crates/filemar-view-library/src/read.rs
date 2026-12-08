//! The library's side of reading the subfolders' shelves: which shelves the boards in view show, handed to
//! [`Shelves`](super::shelves::Shelves), and the readings' messages.

use super::Library;
use super::layout::Board;
use super::shelves::LibraryMsg;
use filemar_view::view_cx::ViewMut;
use std::ffi::OsString;

impl Library {
    /// Starts reading the shelves of the boards in view that are not read (or stale), and cancels the readings of
    /// shelves out of view.
    pub(crate) fn read_in_view(&mut self, vcx: &mut ViewMut<'_>) {
        let in_view: Vec<OsString> = self
            .boards
            .iter()
            .filter_map(|in_view| match self.board(in_view.board) {
                Board::Own { .. } => None,
                Board::Sub(s) => self.shelved(&vcx.read())?.dir(s),
            })
            .map(|i| vcx.core.listing().os_name(i).to_owned())
            .collect();
        self.shelves.read_in_view(vcx, in_view);
    }

    /// A message of reading `id` arrived; one of an older reading is dropped.
    pub(crate) fn take_msg(&mut self, vcx: &mut ViewMut<'_>, id: u64, msg: LibraryMsg) {
        self.shelves.receive(vcx, id, msg);
    }
}
