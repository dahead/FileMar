//! What the file operations need from the list (clipboard, delete, archives, drag & drop, context menu): the
//! selection as paths and counts, whether the folder can be changed, and a reload that selects an item.

use super::FileList;
use std::ffi::OsString;
use std::path::PathBuf;

impl FileList {
    pub fn has_selection(&self) -> bool {
        self.sel.count() > 0
    }

    /// Full paths of the selected items, in view order.
    pub fn selected_paths(&self) -> Vec<PathBuf> {
        self.sel.in_order(&self.view).map(|i| self.listing.path(&self.folder, i as usize)).collect()
    }

    /// The selected items with their folder flag, in view order.
    pub fn selected_items(&self) -> Vec<(PathBuf, bool)> {
        self.sel
            .in_order(&self.view)
            .map(|i| (self.listing.path(&self.folder, i as usize), self.listing.item(i as usize).is_dir()))
            .collect()
    }

    /// Number of selected folders.
    pub fn selected_folders(&self) -> usize {
        self.sel.in_order(&self.view).filter(|&i| self.listing.item(i as usize).is_dir()).count()
    }

    /// Number of selected files (not folders).
    pub fn selected_files(&self) -> usize {
        self.sel.in_order(&self.view).filter(|&i| !self.listing.item(i as usize).is_dir()).count()
    }

    /// Number of selected ZIP files (Extract).
    pub fn selected_zips(&self) -> usize {
        self.sel
            .in_order(&self.view)
            .filter(|&i| {
                !self.listing.item(i as usize).is_dir() && crate::archive::is_zip_name(self.listing.name(i as usize))
            })
            .count()
    }

    /// Items inside a ZIP file or a virtual folder cannot be changed.
    pub fn is_read_only(&self) -> bool {
        crate::archive::in_zip(&self.folder) || filemar_core::virtual_folder::is_virtual(&self.folder)
    }

    /// Reads the folder again and puts the cursor on `select` once it is read (pasted, extracted items).
    pub fn refresh_selecting(&mut self, select: Option<OsString>, cx: &mut gpui::Context<Self>) {
        self.refresh(cx);
        if select.is_some() {
            self.reselect = select;
        }
    }
}

impl crate::drop::DragSource for FileList {
    fn drag_items(&self, _: &gpui::App) -> (Vec<(PathBuf, bool)>, bool) {
        (self.selected_items(), self.is_read_only())
    }
}

impl FileList {
    /// The cut items of the shown folder (`ops::clip::CutMark`), looked up once per frame.
    pub(super) fn cut_names<'a>(&self, cx: &'a gpui::App) -> Option<&'a std::collections::HashSet<String>> {
        let cut = crate::ops::clip::CutMark::get(cx)?;
        let case = self.platform.path_case();
        (!cut.names.is_empty() && case.path_key(&cut.folder) == case.path_key(&self.folder)).then_some(&cut.names)
    }

    /// Row `item` as a drag source (the selection) and, for folders, a drop target.
    pub(super) fn ops_row(
        &self,
        el: gpui::Stateful<gpui::Div>,
        item: u32,
        highlight: gpui::Rgba,
        cx: &mut gpui::Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        use gpui::StatefulInteractiveElement as _;
        let el = el
            .on_drag(self.file_drag.clone(), crate::drop::start_drag(cx.entity()))
            .external_drag_payload::<crate::drop::FileDrag>(crate::app::external_payload);
        if self.listing.item(item as usize).is_dir() && !self.is_read_only() {
            crate::drop::target(el, Some(self.listing.path(&self.folder, item as usize)), highlight)
        } else {
            el
        }
    }

    /// The list background as a drop target for the shown folder (refusing inside ZIP files).
    pub(super) fn ops_background(&self, el: gpui::Div, highlight: gpui::Rgba) -> gpui::Div {
        let folder = (!self.is_read_only()).then(|| self.folder.clone());
        crate::drop::target(el, folder, highlight)
    }
}
