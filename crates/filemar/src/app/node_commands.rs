//! filemar's commands on a plugin's nodes (API 0.9): which of them can run – by the capabilities of the selected
//! nodes' types and of the shown container's type – and what they do: Rename and Delete, Cut / Copy / Paste (a
//! clipboard of nodes of this process, [`NodeClip`]), "New" for the node types the container lists, and "Open in
//! new tab / window" for nodes their plugin activates, and Open with for nodes that are files to filemar. The plugin does the work inside its root as a job
//! (`crate::plugins::vfs::ops`); filemar asks before a delete that is final. Nodes pasted into a real folder or
//! another root's container, and files pasted into a container, are copied by filemar's file operations.

use super::Root;
use crate::commands::Cmd;
use crate::dialogs::confirm::Confirm;
use crate::list::FileList;
use crate::plugins::vfs::ops::{NodeOp, can_transfer};
use crate::plugins::vfs::transfers::{go_out_into, takes_copies};
use crate::widgets::menu::MenuEntry;
use filemar_core::file_ops::OpKind;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_plugin_api::abi::{
    ACTIVATE_DEFAULT, ACTIVATE_NEW_TAB, ACTIVATE_NEW_WINDOW, CAN_ACTIVATE, CAN_COPY, CAN_DELETE, CAN_MOVE, CAN_RENAME,
};
use gpui::{App, AppContext as _, Context, Entity, Global, Window};
use std::path::{Path, PathBuf};

/// The nodes the user cut or copied; they can be pasted into a container of their root (where their types allow
/// it), into a real folder and into another root's container.
#[derive(Default)]
pub struct NodeClip {
    pub nodes: Vec<PathBuf>,
    /// Cut: pasting moves them, once.
    pub cut: bool,
    /// Their types let their plugin copy (or move, when cut) them inside their root.
    pub inside: bool,
}

impl Global for NodeClip {}

impl NodeClip {
    /// Something else went to the clipboard: the nodes are no longer on it.
    pub fn clear(cx: &mut App) {
        if cx.try_global::<NodeClip>().is_some_and(|clip| !clip.nodes.is_empty()) {
            cx.set_global(NodeClip::default());
        }
    }

    /// Whether the nodes on the clipboard can be pasted into `target`.
    fn fits(target: &Path, cx: &App) -> bool {
        let fits = |clip: &NodeClip| match can_transfer(&clip.nodes, target) {
            true => clip.inside,
            false => go_out_into(&clip.nodes, target),
        };
        cx.try_global::<NodeClip>().is_some_and(fits)
    }

    /// Whether nodes are on the clipboard.
    fn holds_nodes(cx: &App) -> bool {
        cx.try_global::<NodeClip>().is_some_and(|clip| !clip.nodes.is_empty())
    }

    /// Whether Paste into the container `target` has something to do: the nodes on the clipboard fit, or the
    /// clipboard may hold files and the container takes copies.
    fn pastes_into(target: &Path, cx: &App) -> bool {
        if NodeClip::holds_nodes(cx) { NodeClip::fits(target, cx) } else { takes_copies(target) }
    }
}

impl Root {
    /// The active list while it shows the children of a plugin's container.
    fn node_list(&self, cx: &App) -> Option<Entity<FileList>> {
        self.active_list().filter(|list| list.read(cx).in_vfs_level())
    }

    /// Whether `cmd` can run on the nodes the active list shows; `None`: the command is not about nodes there.
    pub(super) fn node_command_enabled(&self, cmd: Cmd, cx: &App) -> Option<bool> {
        let list = self.node_list(cx)?;
        let l = list.read(cx);
        match cmd {
            Cmd::Paste => return Some(NodeClip::pastes_into(l.folder(), cx)),
            Cmd::NewFolder => return Some(self.new_container_type(cx).is_some()),
            _ => {}
        }
        if !l.has_selected_nodes() {
            return None;
        }
        Some(match cmd {
            Cmd::Rename => l.selected_count() == 1 && l.selected_nodes_can(CAN_RENAME),
            Cmd::Delete | Cmd::DeletePermanently => l.selected_nodes_can(CAN_DELETE),
            Cmd::Cut => l.selected_nodes_can_go(true),
            Cmd::Copy => l.selected_nodes_can_go(false),
            Cmd::PasteIntoFolder => l.selected_container_node().is_some_and(|c| NodeClip::pastes_into(&c, cx)),
            Cmd::OpenInNewTab | Cmd::OpenInNewWindow if l.selected_nodes_can(CAN_ACTIVATE) => true,
            // A file to filemar: other programs open it.
            Cmd::OpenWith => l.selected_count() == 1 && l.selection_summary().node_files == 1,
            _ => return None,
        })
    }

    /// Runs `cmd` on the nodes the active list shows; false when the command is not about nodes there.
    pub(super) fn run_node_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(list) = self.node_list(cx) else { return false };
        if self.node_command_enabled(cmd, cx) != Some(true) {
            return false;
        }
        match cmd {
            Cmd::Paste => {
                let target = list.read(cx).folder().to_path_buf();
                self.paste_into_container(&list, target, window, cx);
            }
            Cmd::PasteIntoFolder => {
                if let Some(target) = list.read(cx).selected_container_node() {
                    self.paste_into_container(&list, target, window, cx);
                }
            }
            Cmd::NewFolder => {
                if let Some((node_type, label)) = self.new_container_type(cx) {
                    list.update(cx, |l, cx| l.begin_new_node(&node_type, &label, cx));
                }
            }
            Cmd::Rename => list.update(cx, |l, cx| l.begin_rename(cx)),
            Cmd::Delete | Cmd::DeletePermanently => self.delete_nodes(&list, cmd == Cmd::Delete, window, cx),
            Cmd::Cut | Cmd::Copy => {
                let cut = cmd == Cmd::Cut;
                let (nodes, inside) = {
                    let l = list.read(cx);
                    (l.selected_node_paths(), l.selected_nodes_can(if cut { CAN_MOVE } else { CAN_COPY }))
                };
                let message = super::clipboard::clipboard_message(nodes.len(), cut);
                cx.set_global(NodeClip { nodes, cut, inside });
                self.show_message(message, false, cx);
            }
            Cmd::OpenInNewTab | Cmd::OpenInNewWindow => {
                let target = if cmd == Cmd::OpenInNewTab { ACTIVATE_NEW_TAB } else { ACTIVATE_NEW_WINDOW };
                list.update(cx, |l, cx| l.activate_selected(target, cx));
            }
            Cmd::OpenWith => {
                if let Some(node) = list.read(cx).selected_node_paths().pop() {
                    self.open_node_with(node, window, cx);
                }
            }
            _ => return false,
        }
        true
    }

    /// The node type "New folder" (Ctrl+Shift+N) creates in the shown container: the first container type its
    /// type lists.
    fn new_container_type(&self, cx: &App) -> Option<(String, String)> {
        let list = self.node_list(cx)?;
        let l = list.read(cx);
        let plugin = filemar_core::virtual_folder::vfs_level(l.folder())?.plugin.to_owned();
        let is_container = |id: &str| {
            crate::plugins::vfs::types::get(&plugin, id)
                .is_some_and(|t| t.flags & filemar_plugin_api::abi::NODE_TYPE_CONTAINER != 0)
        };
        l.creatable_nodes().into_iter().find(|(id, _)| is_container(id))
    }

    /// The entries of "New" while the active list shows a plugin's container: one per node type the container's
    /// type lists, named by the type's label; none elsewhere, and none where the level's profile does not offer
    /// "New" or its plugin takes it over. `root` is this window.
    pub(super) fn new_node_entries(&self, root: &Entity<Root>, cx: &App) -> Vec<MenuEntry> {
        // Only where the level offers "New" and its plugin did not take it over.
        if !self.command_offered(Cmd::NewFolder, cx) || self.takeover_key(Cmd::NewFolder, cx).is_some() {
            return Vec::new();
        }
        let types = self.node_list(cx).map(|list| list.read(cx).creatable_nodes()).unwrap_or_default();
        let entry = |(node_type, label): (String, String)| {
            let root = root.clone();
            MenuEntry::item(label.clone(), move |window, cx| {
                root.update(cx, |root, cx| root.new_node(&node_type, &label, window, cx));
            })
        };
        types.into_iter().map(entry).collect()
    }

    /// The labels of the node types "New" offers in the active list (self-test).
    pub fn bench_creatable(&self, cx: &App) -> Vec<String> {
        let list = self.node_list(cx);
        list.map(|l| l.read(cx).creatable_nodes().into_iter().map(|(_, label)| label).collect()).unwrap_or_default()
    }

    /// Whether "New" lists node types instead of filemar's own new items (a plugin's container is shown).
    pub(super) fn in_node_list(&self, cx: &App) -> bool {
        self.node_list(cx).is_some()
    }

    /// "New <label>": the active list takes the name of a node of the type `node_type`.
    fn new_node(&mut self, node_type: &str, label: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.node_list(cx) else { return };
        self.focus_list(window, cx);
        list.update(cx, |l, cx| l.begin_new_node(node_type, label, cx));
        cx.notify();
    }

    /// Activates the node `node`, which is no container and whose type has the capabilities `caps` (a click in
    /// the navigation pane, a typed address): its plugin carries out what that means (`target`: `ACTIVATE_*`); a
    /// file to filemar opens in a program, fetched first.
    pub(super) fn activate_node(&mut self, node: PathBuf, caps: u32, target: u32, cx: &mut Context<Self>) {
        if caps & CAN_ACTIVATE != 0 {
            NodeOp::Activate { nodes: vec![node], target }.start_reporting(cx);
        } else {
            // Whether it is a file to filemar, the worker finds out with its fetching.
            self.open_node_in_program(node, cx);
        }
    }

    /// Opens the node `path` for its plugin (`open`): a container is shown in the active list, any other node is
    /// activated. What it is, the plugin says on a worker.
    pub(super) fn open_node(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let (tx, rx) = futures::channel::oneshot::channel();
        let probe = path.clone();
        crate::dialogs::spawn_worker("open node", move || {
            let found = crate::plugins::vfs::stream::node(&probe, &|| false);
            let _ = tx.send(found.map(|(stat, caps)| (!stat.is_container()).then_some(caps)).map_err(|e| e.text()));
        });
        cx.spawn_in(window, async move |root, cx| {
            let Ok(found) = rx.await else { return };
            let _ = root.update_in(cx, |root, _, cx| match found {
                Ok(Some(caps)) => root.activate_node(path, caps, ACTIVATE_DEFAULT, cx),
                Ok(None) => root.go(path, cx),
                Err(reason) => root.show_message(reason, true, cx),
            });
        })
        .detach();
    }

    /// Delete / Shift+Del on nodes: into the plugin's trash where the container's type has one and `to_trash`,
    /// else for good – after the user confirmed it.
    fn delete_nodes(&mut self, list: &Entity<FileList>, to_trash: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (nodes, trash, first) = {
            let l = list.read(cx);
            (l.selected_node_paths(), to_trash && l.container_has_trash(), l.first_selected_label())
        };
        if trash {
            return list.update(cx, |l, cx| l.delete_nodes(nodes, true, cx));
        }
        let title = match nodes.len() {
            1 => tf!("Permanently delete “{}”?", first),
            count => tf!("Permanently delete {} items?", count),
        };
        let buttons = vec![t("Delete").into(), t("Cancel").into()];
        let confirm = cx.new(|cx| Confirm::new(title, t("This cannot be undone."), buttons, cx));
        let list = list.clone();
        self.open_confirm(
            confirm,
            move |_, chosen, _, cx| {
                if chosen == 0 {
                    list.update(cx, |l, cx| l.delete_nodes(nodes.clone(), false, cx));
                }
            },
            window,
            cx,
        );
    }

    /// Paste into the container `target`: the nodes on the clipboard, else the files on it.
    fn paste_into_container(
        &mut self,
        list: &Entity<FileList>,
        target: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !NodeClip::holds_nodes(cx) {
            return self.paste(Some(target), None, window, cx);
        }
        let Some(clip) = cx.try_global::<NodeClip>() else { return };
        let (nodes, cut) = (clip.nodes.clone(), clip.cut);
        if can_transfer(&nodes, &target) {
            if clip.inside {
                cx.set_global(NodeClip::default());
                list.update(cx, |l, cx| l.transfer_nodes(nodes, target, cut, cx));
            }
            return;
        }
        self.paste_nodes_into(target, cx);
    }

    /// Pastes the nodes on the clipboard out of their root into `target` (a real folder or another root's
    /// container) with filemar's file operations; false when no nodes are on the clipboard or they cannot go
    /// there. Cut nodes are pasted once.
    pub(super) fn paste_nodes_into(&mut self, target: PathBuf, cx: &mut Context<Self>) -> bool {
        let Some(clip) = cx.try_global::<NodeClip>() else { return false };
        let (nodes, cut) = (clip.nodes.clone(), clip.cut);
        if !go_out_into(&nodes, &target) {
            return false;
        }
        if cut {
            cx.set_global(NodeClip::default());
        }
        let kind = if cut { OpKind::Move } else { OpKind::Copy };
        crate::ops::start(kind, nodes, Some(target), &self.id, cx);
        true
    }
}
