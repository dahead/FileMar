//! A plugin's nodes that are files to filemar (`ROLE_FILE`) in other programs: opened with the program the system
//! opens their kind of file with, or with one the user chooses (Open with). They are fetched on a worker first
//! (`crate::plugins::vfs::opened`); errors show in the status bar.

use super::Root;
use super::external::on_worker;
use crate::plugins::vfs::opened::{self, Program};
use crate::shared::Shared;
use gpui::{Context, Window};
use std::path::PathBuf;

impl Root {
    /// Opens the node `node` with the program the system opens its kind of file with.
    pub(super) fn open_node_in_program(&mut self, node: PathBuf, cx: &mut Context<Self>) {
        let platform = Shared::get(cx).platform;
        on_worker("open node", cx, move || {
            opened::open(&node, Program::Default, platform).err().filter(|e| !e.is_empty())
        });
    }

    /// Open with … for the node `node`: the system's dialog where there is one, else filemar's, once the node is
    /// fetched.
    pub(super) fn open_node_with(&mut self, node: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let platform = Shared::get(cx).platform;
        if platform.capabilities().open_with_dialog {
            on_worker("open node with", cx, move || {
                opened::open(&node, Program::Choose, platform).err().filter(|e| !e.is_empty())
            });
            return;
        }
        let (tx, rx) = futures::channel::oneshot::channel();
        crate::dialogs::spawn_worker("open node with", move || {
            let _ = tx.send(opened::local_copy(&node, &|| false));
        });
        cx.spawn_in(window, async move |root, cx| {
            let Ok(local) = rx.await else { return };
            let _ = root.update_in(cx, |root, window, cx| match local {
                Ok(local) => root.open_open_with(local, window, cx),
                Err(e) if e.is_empty() => {}
                Err(e) => root.show_message(e, true, cx),
            });
        })
        .detach();
    }
}
