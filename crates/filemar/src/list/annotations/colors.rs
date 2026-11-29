//! Takes the folder colors and place icons of the shown folder's subfolders from the settings and the shared places
//! into the part `FolderColors`.

use crate::list::FileList;
use crate::shared::Shared;
use gpui::Context;

impl FileList {
    /// Takes the folder colors and places again.
    pub(in crate::list) fn update_colors(&mut self, cx: &Context<Self>) {
        let shared = Shared::get(cx);
        let (places, version) = shared.places();
        let in_search = self.finding.in_search();
        let colors = &shared.settings().folder_colors;
        self.annotations.colors_mut().take(&self.core, in_search, colors, (&places, version));
    }

    /// Takes the folder colors and places again if a folder color or a place changed since they were taken.
    pub(in crate::list) fn sync_colors(&mut self, cx: &Context<Self>) {
        let shared = Shared::get(cx);
        if self.annotations.colors().outdated(shared.settings().folder_colors.version(), shared.places().1) {
            self.update_colors(cx);
        }
    }
}
