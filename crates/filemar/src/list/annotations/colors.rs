//! Takes the folder colors and place icons of the shown folder's subfolders from the settings and the shared places
//! into the part `FolderColors`.

use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use crate::list::FileList;
use crate::network::NetworkMonitor;
use gpui::Context;

impl FileList {
    /// Takes the folder colors and places again.
    pub(in crate::list) fn update_colors(&mut self, cx: &Context<Self>) {
        let settings = SettingsStore::read(cx);
        let (places, version) = Discovery::get(cx).places_for(&NetworkMonitor::get(cx).snapshot());
        let in_search = self.finding.in_search();
        let colors = &settings.list.folder_colors;
        self.annotations.colors_mut().take(&self.core, in_search, colors, (&places, version));
    }
}
