//! Items found by the subfolder scan in the landscape: a click picks one (Ctrl or Shift adds or removes), apart
//! from the list's own selection, which a pick replaces. Open, Open in new tab, Open file location, Copy path and
//! Copy name work on the picked items from their context menu, the menu bar, the palette and the shortcuts. A drag
//! of files onto any platform, a scanned subfolder's too, drops them into its folder (onto a file: into the folder
//! it stands in), and that platform rises while the drag hovers over it. The hinterland's platforms take drops too.
//! The metro map's picked stations work the same way through the functions here.

use super::super::geom::V2;
use super::super::{FileList, ListEvent};
use filemar_core::scape::scene::Owner;
use gpui::Context;
use std::path::PathBuf;

impl FileList {
    /// Whether scanned items (in the landscape) or stations (on the metro map) are picked, and nothing of the list's
    /// own items is selected.
    pub fn has_picked(&self) -> bool {
        let picked = if self.is_metro() {
            self.metro_has_picks()
        } else if self.is_space() {
            self.space_has_picks()
        } else if self.is_calendar() {
            self.calendar_has_picks()
        } else {
            self.is_landscape() && !self.views.scape.picked.is_empty()
        };
        picked && !self.has_selection()
    }

    /// The picked scanned items: path and whether it is a folder.
    pub fn picked_items(&self) -> Vec<(PathBuf, bool)> {
        if self.is_metro() {
            return if self.has_picked() { self.metro_picked_paths() } else { Vec::new() };
        }
        if self.is_space() {
            return if self.has_picked() { self.space_picked_paths() } else { Vec::new() };
        }
        if self.is_calendar() {
            return if self.has_picked() { self.calendar_picked_paths() } else { Vec::new() };
        }
        let Some(tree) = self.views.scape.tree.as_deref().filter(|_| self.has_picked()) else { return Vec::new() };
        self.views
            .scape
            .picked
            .iter()
            .map(|&n| (tree.path(&self.core.folder, n), tree.nodes[n as usize].is_folder()))
            .collect()
    }

    /// Number of picked scanned folders.
    pub fn picked_folders(&self) -> usize {
        if self.is_space() || self.is_calendar() {
            return self.picked_items().iter().filter(|(_, folder)| *folder).count();
        }
        if self.is_metro() {
            return self.picked_items().len();
        }
        let Some(tree) = self.views.scape.tree.as_deref().filter(|_| self.has_picked()) else { return 0 };
        self.views.scape.picked.iter().filter(|&&n| tree.nodes[n as usize].is_folder()).count()
    }

    /// Picks the scanned item `node` alone, or (`toggle`) adds or removes it; the list's selection goes.
    pub(super) fn scape_pick_node(&mut self, node: u32, toggle: bool) {
        self.core.sel.clear();
        let picked = &mut self.views.scape.picked;
        match (toggle, picked.iter().position(|&n| n == node)) {
            (true, Some(pos)) => {
                picked.remove(pos);
            }
            (true, None) => picked.push(node),
            (false, _) => {
                picked.clear();
                picked.push(node);
            }
        }
    }

    /// Opens the picked items: one folder in the list, files with their default applications (many only after
    /// [`ListEvent::ConfirmOpen`]).
    pub(in crate::list) fn scape_open_picked(&mut self, confirmed: bool, cx: &mut Context<Self>) {
        let items = self.picked_items();
        if let [(path, true)] = &items[..] {
            return self.navigate(path.clone(), cx);
        }
        let files: Vec<PathBuf> = items.into_iter().filter(|(_, folder)| !folder).map(|(path, _)| path).collect();
        if files.is_empty() {
            return;
        }
        if files.len() > super::super::actions::MAX_OPEN_AT_ONCE && !confirmed {
            return cx.emit(ListEvent::ConfirmOpen(files.len()));
        }
        cx.emit(ListEvent::Opened(files.clone()));
        self.open_files(files);
    }

    /// Open file location of one picked item: its folder is shown with it selected.
    pub(in crate::list) fn scape_open_picked_location(&mut self, cx: &mut Context<Self>) {
        let [(path, _)] = &self.picked_items()[..] else { return };
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else { return };
        let name = name.to_string_lossy().into_owned();
        self.navigate(folder.to_path_buf(), cx);
        self.reselect = Some(vec![name]);
    }

    /// The platform a drag hovers over.
    pub(in crate::list) fn scape_drop_block(&self) -> Option<u32> {
        self.views.scape.drop_block
    }

    /// The drag left: no platform rises; returns whether one did.
    pub(in crate::list) fn scape_forget_drop(&mut self) -> bool {
        self.views.scape.drop_block.take().is_some()
    }

    /// The folder a drop at the window point `p` goes to in the landscape: the platform under the pointer, or the
    /// one the file under it stands on, else the shown folder; `None` refuses a folder dropped onto itself or into
    /// a folder below it.
    pub(in crate::list) fn scape_drop_target(&mut self, p: V2, dragged: &[PathBuf]) -> Option<PathBuf> {
        self.views.scape.drop_block = None;
        // A scene older than the view would name another item.
        let current = self.views.scape.area.contains(p) && self.views.scape.built == Some(self.scape_key());
        let Some(b) = self.scape_pick(p).filter(|_| current) else { return Some(self.core.folder.clone()) };
        let scene = &self.views.scape.scene;
        let platform =
            if scene.blocks[b as usize].is_platform() { b } else { scene.group_of(b).map_or(0, |g| g.first) };
        let path = match scene.blocks[platform as usize].owner {
            Owner::Root => return Some(self.core.folder.clone()),
            Owner::Row(row) => {
                let item = *self.core.view.get(row as usize)?;
                self.core.drop_row = Some(row as usize);
                self.item_path(item as usize)
            }
            Owner::Node(n) => self.views.scape.tree.as_deref()?.path(&self.core.folder, n),
            Owner::Behind(i) => self.scape_behind_drop(i)?,
        };
        if dragged.iter().any(|d| path.starts_with(d)) {
            self.core.drop_row = None;
            return None;
        }
        self.views.scape.drop_block = Some(platform);
        self.scape_note_drop(Some(platform));
        Some(path)
    }
}
