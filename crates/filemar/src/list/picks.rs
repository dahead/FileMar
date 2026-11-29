//! What is picked apart from the list's own selection, in the views that pick (the landscape's scanned items, the
//! metro map's stations, the space views' deeper items, the calendar's files in subfolders): one answer for the
//! commands, whichever view is shown.

use super::{FileList, ListEvent};
use filemar_core::settings::ViewMode;
use gpui::Context;
use std::path::PathBuf;

impl FileList {
    /// Whether scanned items (in the landscape) or stations (on the metro map) are picked, and nothing of the list's
    /// own items is selected.
    pub(crate) fn has_picked(&self) -> bool {
        let picked = if self.is_metro() {
            self.read_views(|v, _| v.metro.has_picks())
        } else if self.in_space_view() {
            self.read_views(|v, _| v.space.has_picks())
        } else if self.core.mode() == ViewMode::Calendar {
            self.read_views(|v, _| v.calendar.has_picks())
        } else {
            self.is_landscape() && self.scape_has_picks()
        };
        picked && !self.has_selection()
    }

    /// The picked scanned items: path and whether it is a folder.
    pub(crate) fn picked_items(&self) -> Vec<(PathBuf, bool)> {
        if self.is_metro() {
            return if self.has_picked() { self.read_views(|v, _| v.metro.picked_paths()) } else { Vec::new() };
        }
        if self.in_space_view() {
            return if self.has_picked() { self.read_views(|v, vcx| v.space.picked_paths(vcx)) } else { Vec::new() };
        }
        if self.core.mode() == ViewMode::Calendar {
            return if self.has_picked() { self.read_views(|v, _| v.calendar.picked_paths()) } else { Vec::new() };
        }
        if !self.has_picked() {
            return Vec::new();
        }
        self.scape_picked_paths()
    }

    /// Number of picked scanned folders.
    pub(crate) fn picked_folders(&self) -> usize {
        if self.in_space_view() || self.core.mode() == ViewMode::Calendar {
            return self.picked_items().iter().filter(|(_, folder)| *folder).count();
        }
        if self.is_metro() {
            return self.picked_items().len();
        }
        if !self.has_picked() {
            return 0;
        }
        self.scape_picked_folders()
    }

    /// One of the space views (icicle, treemap, sunburst) is shown.
    fn in_space_view(&self) -> bool {
        matches!(self.core.mode(), ViewMode::Icicle | ViewMode::Treemap | ViewMode::Sunburst)
    }

    /// Opens the picked items: one folder in the list, files with their default applications (many only after
    /// [`ListEvent::ConfirmOpen`]).
    pub(in crate::list) fn open_picked(&mut self, confirmed: bool, cx: &mut Context<Self>) {
        let items = self.picked_items();
        if let [(path, true)] = &items[..] {
            return self.navigate(path.clone(), cx);
        }
        let files: Vec<PathBuf> = items.into_iter().filter(|(_, folder)| !folder).map(|(path, _)| path).collect();
        if files.is_empty() {
            return;
        }
        if files.len() > super::actions::MAX_OPEN_AT_ONCE && !confirmed {
            return cx.emit(ListEvent::ConfirmOpen(files.len()));
        }
        cx.emit(ListEvent::Opened(files.clone()));
        self.open_files(files);
    }

    /// Open file location of one picked item: its folder is shown with it selected.
    pub(in crate::list) fn open_picked_location(&mut self, cx: &mut Context<Self>) {
        let [(path, _)] = &self.picked_items()[..] else { return };
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else { return };
        let name = name.to_string_lossy().into_owned();
        self.navigate(folder.to_path_buf(), cx);
        self.browsing.reselect(vec![name]);
    }
}
