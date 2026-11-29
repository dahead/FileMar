//! Reading the subfolders' shelves: only shelves in view are read, at most [`ts::READERS`] at once, each on a
//! worker of its own with the tab's sort order; a shelf that leaves the view while it is read is cancelled (a slow
//! or network folder is not read to its end) and read again when it comes back. A read shelf stays until the
//! folder changes; a refresh, a change or a new sort order marks it stale (also one that arrives read in an older
//! order), and it is read again once in view while still shown. Past
//! [`ts::KEPT`] read shelves, the ones seen longest ago are dropped. Books selected on a shelf that are gone when it
//! is read again leave the selection.

use super::super::receive::Async;
use super::Library;
use super::{ReadShelf, ShelfState};
use crate::list::view_cx::ViewMut;
use crate::theme::library as ts;
use filemar_fs::control::Control;
use filemar_fs::listing::SortOrder;
use filemar_scenes::library::{Shelf, read_shelf};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

/// What a reading sends back: the shelf of subfolder `name` and the sort order it was read with, or why it could
/// not be read.
pub(in crate::list) enum LibraryMsg {
    Shelf(OsString, SortOrder, Result<Arc<Shelf>, String>),
}

impl Library {
    /// Starts reading the shelves of the boards in view that are not read (or stale), and cancels the readings of
    /// shelves out of view.
    pub(super) fn read_in_view(&mut self, vcx: &mut ViewMut<'_>) {
        self.frame += 1;
        let rows0 = self.rows.len() as u32;
        let mut wanted: Vec<u32> = Vec::new();
        for &(board, _) in &self.boards {
            if board >= rows0 {
                wanted.push(board - rows0 + 1);
            }
        }
        let frame = self.frame;
        let in_view: Vec<OsString> = wanted
            .iter()
            .filter_map(|&s| self.shelved(&vcx.read())?.dirs.get(s as usize - 1))
            .map(|&i| vcx.core.listing().os_name(i).to_owned())
            .collect();
        for name in &in_view {
            match self.shelves.get_mut(name) {
                Some(ShelfState::Reading { seen, .. } | ShelfState::Failed { seen, .. }) => *seen = frame,
                Some(ShelfState::Read(r)) => r.seen = frame,
                None => {}
            }
        }
        // Readings that left the view stop.
        let mut stopped = 0;
        self.shelves.retain(|_, state| match state {
            ShelfState::Reading { control, seen } if *seen != frame => {
                control.cancel();
                stopped += 1;
                false
            }
            ShelfState::Read(r) if r.seen != frame && r.again.is_some() => {
                r.again.take().iter().for_each(Control::cancel);
                r.stale = true;
                stopped += 1;
                true
            }
            _ => true,
        });
        self.running -= stopped;
        for name in in_view {
            if self.running >= ts::READERS {
                break;
            }
            let state = self.shelves.get(&name);
            if state.is_none() || state.and_then(ShelfState::read).is_some_and(|r| r.stale) {
                self.start_reading(vcx, name);
            }
        }
        self.trim();
    }

    /// Reads the shelf of subfolder `name` on a worker (a stale shelf stays shown until it arrives).
    fn start_reading(&mut self, vcx: &mut ViewMut<'_>, name: OsString) {
        let control = Control::new();
        let path: PathBuf = vcx.core.folder().join(&name);
        let (id, send, reader, sort) = (
            self.generation,
            vcx.core.link().sender(),
            filemar_platform::current().dir_reader(),
            vcx.core.shown().sort(),
        );
        let frame = self.frame;
        // A stale shelf keeps its books while it is read again: it is only marked as no longer stale.
        match self.shelves.get_mut(&name) {
            Some(ShelfState::Read(r)) => (r.stale, r.again) = (false, Some(control.clone())),
            _ => {
                self.shelves.insert(name.clone(), ShelfState::Reading { control: control.clone(), seen: frame });
            }
        }
        self.running += 1;
        let _ = crate::worker::start("library-shelf", move || {
            let result = read_shelf(&path, reader.as_ref(), &control, sort);
            if control.is_cancelled() {
                return;
            }
            let result = result.map(Arc::new).map_err(|e| e.to_string());
            send(Async::Library(id, LibraryMsg::Shelf(name, sort, result)));
        });
    }

    /// A message of reading `id` arrived; one of an older reading is dropped.
    pub(in crate::list) fn receive(&mut self, vcx: &mut ViewMut<'_>, id: u64, msg: LibraryMsg) {
        if id != self.generation {
            return;
        }
        let LibraryMsg::Shelf(name, sort, result) = msg;
        // A reading cancelled after it was done was already taken off the count.
        if self.shelves.get(&name).is_some_and(ShelfState::reading) {
            self.running = self.running.saturating_sub(1);
        }
        let seen = self.shelves.get(&name).map_or(self.frame, ShelfState::seen);
        let state = match result {
            Ok(shelf) => {
                self.drop_gone(vcx, &name, &shelf);
                let hidden = vcx.core.shown().show_hidden();
                let listing = &shelf.listing;
                let shown = shelf.order.iter().copied().filter(|&i| hidden || !listing.item(i).is_hidden()).collect();
                let colors = Vec::new();
                ShelfState::Read(ReadShelf {
                    shelf,
                    shown,
                    hidden,
                    colors,
                    colors_version: u64::MAX,
                    // Read with a sort order changed meanwhile: shown, and read again in the new one.
                    stale: sort != vcx.core.shown().sort(),
                    seen,
                    again: None,
                })
            }
            Err(error) => ShelfState::Failed { error, seen },
        };
        self.shelves.insert(name, state);
    }

    /// Books selected on the shelf of subfolder `name` that `shelf` no longer holds leave the selection.
    fn drop_gone(&mut self, vcx: &mut ViewMut<'_>, name: &OsString, shelf: &Shelf) {
        let folder = vcx.core.folder().join(name);
        let Some(selected) = vcx.core.deep().of(&folder) else { return };
        let listing = &shelf.listing;
        let gone: Vec<PathBuf> =
            selected.keys().filter(|n| listing.find(n).is_none()).map(|n| folder.join(n)).collect();
        vcx.core.deep_mut().remove_paths(&gone);
    }

    /// Drops the read shelves seen longest ago past [`ts::KEPT`].
    fn trim(&mut self) {
        if self.shelves.len() <= ts::KEPT {
            return;
        }
        let mut seen: Vec<u64> = self.shelves.values().map(ShelfState::seen).collect();
        seen.sort_unstable();
        let cut = seen[seen.len() - ts::KEPT];
        self.shelves.retain(|_, s| s.seen() >= cut || s.reading());
    }
}
