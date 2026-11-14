//! A plugin's general actions in this window (API 0.5): Properties, Open with, terminals and the preview. They
//! report nothing back; a dialog that cannot open now (another one is open) says so in the status bar.

use super::Root;
use super::external::on_worker;
use super::terminal::shell_dir;
use crate::shared::Shared;
use filemar_core::i18n::t;
use filemar_plugin_api::abi::{PREVIEW_QUICK_LOOK, TERMINAL_EXTERNAL, TERMINAL_TAB};
use gpui::{Context, Window};
use std::path::PathBuf;

impl Root {
    /// Whether a plugin may open a dialog now; otherwise the status bar says why it did not open.
    fn plugin_dialog_allowed(&mut self, cx: &mut Context<Self>) -> bool {
        if self.chrome.overlay.is_none() && !self.has_dialog() {
            return true;
        }
        let text = t("A plugin's dialog was not shown because another dialog is open.").to_owned();
        self.show_message(text, true, cx);
        false
    }

    /// The Properties dialog of `paths`.
    pub fn plugin_properties(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if self.plugin_dialog_allowed(cx) {
            self.open_properties(paths, false, window, cx);
        }
    }

    /// Open with … for the file `path`, a real one or a node (the system's dialog needs no room in the window).
    pub fn plugin_open_with(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if Shared::get(cx).platform.capabilities().open_with_dialog || self.plugin_dialog_allowed(cx) {
            match filemar_core::virtual_folder::vfs_level(&path) {
                Some(_) => self.open_node_with(path, window, cx),
                None => self.open_with_path(path, window, cx),
            }
        }
    }

    /// A terminal in `folder` (empty: the focused list's folder) at `place` (`TERMINAL_*`).
    pub fn plugin_open_terminal(&mut self, folder: String, place: u32, window: &mut Window, cx: &mut Context<Self>) {
        let dir = if folder.is_empty() {
            let list = self.active_list();
            list.map_or_else(|| self.tabs.active_tab().path.clone(), |l| l.read(cx).folder().to_path_buf())
        } else {
            PathBuf::from(folder)
        };
        let dir = shell_dir(dir);
        if place == TERMINAL_EXTERNAL {
            let platform = Shared::get(cx).platform;
            on_worker("open-terminal", cx, move || {
                platform.open_terminal(&dir).err().map(|e| filemar_core::tf!("Cannot open a terminal: {}", e))
            });
        } else {
            self.open_shell_in(None, place == TERMINAL_TAB, dir, window, cx);
        }
        cx.notify();
    }

    /// Shows `path` in quick look or the preview pane (`PREVIEW_*`), once a worker found out whether it is a folder.
    pub fn plugin_show_preview(&mut self, path: PathBuf, place: u32, cx: &mut Context<Self>) {
        let (tx, rx) = futures::channel::oneshot::channel();
        crate::dialogs::spawn_worker("plugin preview", move || {
            let found = std::fs::metadata(&path).map(|m| m.is_dir()).map_err(|e| e.to_string());
            let _ = tx.send((path, found));
        });
        cx.spawn(async move |root, cx| {
            let Ok((path, found)) = rx.await else { return };
            let _ = root.update(cx, |root, cx| match found {
                Ok(dir) => root.plugin_preview((path, dir), place == PREVIEW_QUICK_LOOK, cx),
                Err(e) => root.show_message(filemar_core::tf!("Cannot open “{}”: {}", path.display(), e), true, cx),
            });
        })
        .detach();
    }
}
