//! The list showing the recycle bin / trash (`::Trash`): which items are selected there, and restoring or
//! deleting them for good on a worker; the list reads the trash again afterwards. Also the real paths of the items
//! of a plugin's virtual folder.

use super::FileList;
use super::receive::Async;
use filemar_platform::TrashEntry;
use gpui::Context;
use std::ffi::OsString;
use std::path::PathBuf;

impl FileList {
    /// The list shows the trash.
    pub fn in_trash(&self) -> bool {
        filemar_core::virtual_folder::is_trash(&self.folder)
    }

    /// The list shows a plugin's virtual folder.
    pub fn in_plugin_folder(&self) -> bool {
        filemar_core::virtual_folder::plugin_folder(&self.folder).is_some()
    }

    /// The real path of item `i` (only while a plugin's virtual folder is shown).
    pub(super) fn real_path(&self, i: usize) -> Option<&std::path::Path> {
        if self.real.is_empty() || !self.in_plugin_folder() { None } else { self.real.get(i).map(PathBuf::as_path) }
    }

    /// The trash entry of item `i` (only while the trash is shown).
    pub(super) fn trash_entry(&self, i: usize) -> Option<&TrashEntry> {
        if self.trash.is_empty() || !self.in_trash() { None } else { self.trash.get(i) }
    }

    fn selected_trash_ids(&self) -> Vec<OsString> {
        self.sel.in_order(&self.view).filter_map(|i| self.trash_entry(i as usize)).map(|e| e.id.clone()).collect()
    }

    /// Puts the selected trash items back where they were.
    pub fn restore_selected(&mut self, cx: &mut Context<Self>) {
        let ids = self.selected_trash_ids();
        self.trash_job(cx, move |platform| platform.trash_restore(&ids));
    }

    /// Deletes the selected trash items for good (asked first by the window).
    pub fn purge_selected(&mut self, cx: &mut Context<Self>) {
        let ids = self.selected_trash_ids();
        self.trash_job(cx, move |platform| platform.trash_purge(Some(&ids)));
    }

    /// Empties the trash (asked first by the window).
    pub fn empty_trash(&mut self, cx: &mut Context<Self>) {
        self.trash_job(cx, |platform| platform.trash_purge(None));
    }

    fn trash_job(
        &mut self,
        cx: &mut Context<Self>,
        job: impl FnOnce(&'static dyn filemar_platform::Platform) -> Result<(), String> + Send + 'static,
    ) {
        let (platform, send) = (self.platform, self.sender());
        let _ = std::thread::Builder::new().name("trash".into()).spawn(move || {
            if let Err(e) = job(platform) {
                send(Async::Error(e));
            }
            send(Async::Reload);
        });
        cx.notify();
    }
}
