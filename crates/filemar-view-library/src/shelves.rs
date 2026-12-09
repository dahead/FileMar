//! Reading the subfolders' shelves: only shelves in view are read, at most [`ts::READERS`] at once, each on a
//! worker of its own with the tab's sort order; a shelf that leaves the view while it is read is cancelled (a slow
//! or network folder is not read to its end) and read again when it comes back. A read shelf stays until the
//! folder changes; a refresh, a change or a new sort order marks it stale (also one that arrives read in an older
//! order), and it is read again once in view while still shown. Past
//! [`ts::KEPT`] read shelves, the ones seen longest ago are dropped. Books selected on a shelf that are gone when it
//! is read again leave the selection.

use crate::model::{ShelfListing, read_shelf};
use crate::theme as ts;
use filemar_core::folder_colors::{FolderColors, Rgb};
use filemar_core::settings::SortOrder;
use filemar_fs::control::Control;
use filemar_fs::listing::ItemIx;
use filemar_view::view_cx::ViewMut;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a reading sends back: the shelf of subfolder `name` and the sort order it was read with, or why it could
/// not be read; `generation` is the shelves' generation it was started in.
pub(crate) enum LibraryMsg {
    Shelf { generation: u64, name: OsString, sort: SortOrder, result: Result<Arc<ShelfListing>, ShelfError> },
}

/// Why a shelf stays empty; worded where the view names the shelf.
#[derive(Debug)]
pub(crate) enum ShelfError {
    /// Its reading could not start.
    NotStarted,
    /// Its folder could not be read: the system's reason.
    Unreadable(std::io::Error),
}

impl std::fmt::Display for ShelfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShelfError::NotStarted => f.write_str(filemar_i18n::t("library.cannot_start_reading")),
            ShelfError::Unreadable(e) => e.fmt(f),
        }
    }
}

/// A subfolder's shelf.
pub(crate) enum ShelfState {
    Reading { control: Control, seen: u64 },
    Read(ReadShelf),
    Failed { error: ShelfError, seen: u64 },
}

/// A shelf that was read: its items, the shown ones in shelf order (hidden ones left out unless shown), the
/// folder colors of its boxes, and whether it is to be read again once in view.
pub(crate) struct ReadShelf {
    shelf: Arc<ShelfListing>,
    shown: Vec<ItemIx>,
    hidden: bool,
    colors: Vec<Option<Rgb>>,
    /// The folder colors' version `colors` were worked out for; `None`: not yet, or to be worked out again.
    colors_version: Option<u64>,
    stale: bool,
    seen: u64,
    /// The reading of it again while it stays shown (counted in `running` like [`ShelfState::Reading`]).
    again: Option<Control>,
}

impl ReadShelf {
    pub(crate) fn shelf(&self) -> &Arc<ShelfListing> {
        &self.shelf
    }

    /// The shown items in shelf order.
    pub(crate) fn shown(&self) -> &[ItemIx] {
        &self.shown
    }

    /// The folder colors of the shown items (boxes).
    pub(crate) fn colors(&self) -> &[Option<Rgb>] {
        &self.colors
    }
}

impl ShelfState {
    fn seen(&self) -> u64 {
        match self {
            ShelfState::Reading { seen, .. } | ShelfState::Failed { seen, .. } => *seen,
            ShelfState::Read(r) => r.seen,
        }
    }

    pub(crate) fn read(&self) -> Option<&ReadShelf> {
        match self {
            ShelfState::Read(r) => Some(r),
            _ => None,
        }
    }

    /// Whether a worker reads it (counted in `running`).
    fn reading(&self) -> bool {
        match self {
            ShelfState::Reading { .. } => true,
            ShelfState::Read(r) => r.again.is_some(),
            ShelfState::Failed { .. } => false,
        }
    }
}

/// The subfolders' shelves of the shown folder and their reading.
#[derive(Default)]
pub(crate) struct Shelves {
    /// The shown folder, and the reading of its shelves (results of an older one are dropped).
    root: Option<PathBuf>,
    generation: u64,
    /// The shelves by folder name, the readings running and a count of the frames (a shelf's `seen`).
    states: HashMap<OsString, ShelfState>,
    running: usize,
    frame: u64,
    /// The list's refresh generation the shelves were read for.
    seen_refreshes: u64,
    /// The sort order the shelves were read with (another one reads them again once in view).
    sorted: Option<SortOrder>,
}

impl Shelves {
    pub(crate) fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub(crate) fn get(&self, name: &std::ffi::OsStr) -> Option<&ShelfState> {
        self.states.get(name)
    }

    /// Keeps the shelves fitting the tab's folder and sort order (each paint): another folder starts over, a
    /// refresh or another sort order reads every shelf again once in view. Returns whether the folder changed.
    pub(crate) fn follow(&mut self, folder: &Path, sort: SortOrder, refreshes: u64) -> bool {
        let new = self.root.as_deref() != Some(folder);
        if new {
            self.cancel_all();
            self.root = Some(folder.to_path_buf());
            self.states.clear();
            self.seen_refreshes = refreshes;
        } else if self.seen_refreshes != refreshes {
            self.seen_refreshes = refreshes;
            self.cancel_all();
            for state in self.states.values_mut() {
                if let ShelfState::Read(r) = state {
                    r.stale = true;
                }
            }
            self.states.retain(|_, s| matches!(s, ShelfState::Read(_)));
        }
        if self.sorted != Some(sort) {
            self.sorted = Some(sort);
            for state in self.states.values_mut() {
                if let ShelfState::Read(r) = state {
                    r.stale = true;
                }
            }
        }
        new
    }

    /// The shelf of subfolder `name` is read again once in view (it stays shown until then); returns whether it
    /// was known.
    pub(crate) fn mark_stale(&mut self, name: &OsString) -> bool {
        let lib = self;
        match lib.states.get_mut(name) {
            Some(ShelfState::Read(r)) => {
                // A reading on its way may have missed the change: read once more.
                if let Some(again) = r.again.take() {
                    again.cancel();
                    lib.running = lib.running.saturating_sub(1);
                }
                r.stale = true;
                true
            }
            Some(ShelfState::Reading { control, .. }) => {
                control.cancel();
                lib.states.remove(name);
                lib.running = lib.running.saturating_sub(1);
                true
            }
            Some(ShelfState::Failed { .. }) => {
                lib.states.remove(name);
                true
            }
            None => false,
        }
    }

    /// Cancels every running reading; their results are dropped.
    fn cancel_all(&mut self) {
        self.generation += 1;
        self.running = 0;
        for state in self.states.values_mut() {
            match state {
                ShelfState::Reading { control, .. } => control.cancel(),
                ShelfState::Read(r) => r.again.take().iter().for_each(Control::cancel),
                ShelfState::Failed { .. } => {}
            }
        }
        self.states.retain(|_, s| !matches!(s, ShelfState::Reading { .. }));
    }

    /// Follows the hidden items setting and the folder colors on the read shelves.
    pub(crate) fn follow_settings(&mut self, hidden: bool, root: &Path, colors: &FolderColors) {
        for (name, state) in &mut self.states {
            let ShelfState::Read(r) = state else { continue };
            if r.hidden != hidden {
                r.hidden = hidden;
                let listing = &r.shelf.listing;
                r.shown.clear();
                r.shown.extend(r.shelf.order.iter().copied().filter(|&i| hidden || !listing.item(i).is_hidden()));
                r.colors_version = None;
            }
            if r.colors_version != Some(colors.version()) {
                r.colors_version = Some(colors.version());
                let folder = root.join(name);
                let listing = &r.shelf.listing;
                r.colors.clear();
                r.colors.extend(r.shown.iter().map(|&i| {
                    listing.item(i).is_dir().then(|| colors.inherited(&folder.join(listing.os_name(i)))).flatten()
                }));
            }
        }
    }

    /// Starts reading the shelves `in_view` (subfolder names) that are not read (or stale), and cancels the readings
    /// of shelves out of view.
    pub(crate) fn read_in_view(&mut self, vcx: &mut ViewMut<'_>, in_view: Vec<OsString>) {
        self.frame += 1;
        let frame = self.frame;
        for name in &in_view {
            match self.states.get_mut(name) {
                Some(ShelfState::Reading { seen, .. } | ShelfState::Failed { seen, .. }) => *seen = frame,
                Some(ShelfState::Read(r)) => r.seen = frame,
                None => {}
            }
        }
        // Readings that left the view stop.
        let mut stopped = 0;
        self.states.retain(|_, state| match state {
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
            let state = self.states.get(&name);
            if state.is_none() || state.and_then(ShelfState::read).is_some_and(|r| r.stale) {
                self.start_reading(vcx, name);
            }
        }
        self.trim();
    }

    /// Reads the shelf of subfolder `name` on a worker (a stale shelf stays shown until it arrives).
    fn start_reading(&mut self, vcx: &mut ViewMut<'_>, name: OsString) {
        // Only a folder on this computer has shelves of its subfolders.
        let Some(path) = vcx.core.local_folder().map(|folder| folder.join(&name)) else { return };
        let control = Control::new();
        let (generation, send, sort) = (self.generation, vcx.core.view_sender(super::ID), vcx.core.shown().sort());
        let (reader, columns) = (vcx.host().dir_reader(), vcx.host().columns());
        let frame = self.frame;
        // A stale shelf keeps its books while it is read again: it is only marked as no longer stale.
        match self.states.get_mut(&name) {
            Some(ShelfState::Read(r)) => (r.stale, r.again) = (false, Some(control.clone())),
            _ => {
                self.states.insert(name.clone(), ShelfState::Reading { control: control.clone(), seen: frame });
            }
        }
        self.running += 1;
        let (failed, unread) = (send.clone(), name.clone());
        let started = filemar_ui_base::worker::spawn("library-shelf", move || {
            let result = read_shelf(&path, reader.as_ref(), &control, sort, columns);
            if control.is_cancelled() {
                return;
            }
            let result = result.map(Arc::new).map_err(ShelfError::Unreadable);
            send.send(LibraryMsg::Shelf { generation, name, sort, result });
        });
        // The shelf shows why it stays empty instead of reading for ever.
        if !started {
            let result = Err(ShelfError::NotStarted);
            failed.send(LibraryMsg::Shelf { generation, name: unread, sort, result });
        }
    }

    /// A reading's message arrived; one of an older generation of the shelves is dropped.
    pub(crate) fn receive(&mut self, vcx: &mut ViewMut<'_>, msg: LibraryMsg) {
        let LibraryMsg::Shelf { generation, name, sort, result } = msg;
        if generation != self.generation {
            return;
        }
        // A reading cancelled after it was done was already taken off the count.
        if self.states.get(&name).is_some_and(ShelfState::reading) {
            self.running = self.running.saturating_sub(1);
        }
        let seen = self.states.get(&name).map_or(self.frame, ShelfState::seen);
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
                    colors_version: None,
                    // Read with a sort order changed meanwhile: shown, and read again in the new one.
                    stale: sort != vcx.core.shown().sort(),
                    seen,
                    again: None,
                })
            }
            Err(error) => ShelfState::Failed { error, seen },
        };
        self.states.insert(name, state);
    }

    /// Books selected on the shelf of subfolder `name` that `shelf` no longer holds leave the selection.
    fn drop_gone(&mut self, vcx: &mut ViewMut<'_>, name: &OsString, shelf: &ShelfListing) {
        let folder = vcx.core.folder().join(name);
        let Some(selected) = vcx.core.deep().of(&folder) else { return };
        let listing = &shelf.listing;
        let gone: Vec<PathBuf> =
            selected.keys().filter(|n| listing.find(n).is_none()).map(|n| folder.join(n)).collect();
        vcx.core.deep_mut().remove_paths(&gone);
    }

    /// Drops the read shelves seen longest ago past [`ts::KEPT`].
    fn trim(&mut self) {
        if self.states.len() <= ts::KEPT {
            return;
        }
        let mut seen: Vec<u64> = self.states.values().map(ShelfState::seen).collect();
        seen.sort_unstable();
        let cut = seen[seen.len() - ts::KEPT];
        self.states.retain(|_, s| s.seen() >= cut || s.reading());
    }
}
