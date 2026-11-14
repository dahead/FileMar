//! What the user does with a plugin's nodes in the list: activate, rename, delete, create, copy and move them, and
//! search the shown container. The capabilities of the nodes' types and of the container's type say what is
//! offered; filemar asks (the inline name, the confirmation) and the plugin does it as a job
//! ([`crate::plugins::vfs::ops`]). The plugin says what changed in the list; the node an operation answers – the
//! renamed one, the new one – is selected once the list shows it.

use super::FileList;
use crate::plugins::vfs::ops::NodeOp;
use crate::plugins::vfs::types;
use filemar_core::i18n::t;
use filemar_core::places::FavoriteNode;
use filemar_core::virtual_folder;
use filemar_plugin_api::abi::{
    CAN_ACTIVATE, CAN_COPY, CAN_DELETE, CAN_MOVE, CAN_SEARCH, HAS_TRASH, NODE_TYPE_CONTAINER, ROLE_FILE,
};
use filemar_plugin_host::client::NodeParts;
use gpui::Context;
use std::path::PathBuf;

/// The id of the row that takes the name of a node to create; no plugin's node has it (ids are texts).
const DRAFT_ID: &str = "\u{0}filemar-new-node";

#[derive(Default)]
pub(super) struct NodeOpsState {
    /// The address of the node to select once the list shows it (just renamed or created).
    select: Option<String>,
    /// What the search box asked the container's plugin to find; `None`: the container's children are shown.
    pub query: Option<String>,
}

impl FileList {
    /// Whether item `i` is a plugin's node whose type has `capability` (`CAN_*`).
    pub(super) fn node_can(&self, i: usize, capability: u32) -> bool {
        self.is_virtual_entry(i) && self.level.capabilities(i) & capability != 0
    }

    /// Whether the selection is nodes only, each of a type with `capability`.
    pub fn selected_nodes_can(&self, capability: u32) -> bool {
        let s = self.selection_summary();
        s.virtual_entries > 0 && s.virtual_entries == s.files + s.folders && s.node_caps & capability != 0
    }

    /// Whether the selection is nodes only that can be copied (`moving`: moved): into a container of their root
    /// as their types allow (`CAN_COPY`, `CAN_MOVE`), or out of it as folders and files – containers and nodes
    /// whose contents can be read, deleted after a move (`CAN_DELETE`).
    pub fn selected_nodes_can_go(&self, moving: bool) -> bool {
        self.selected_nodes_can(if moving { CAN_MOVE } else { CAN_COPY }) || self.selected_nodes_go_out(moving)
    }

    /// Whether the selection is nodes only that can be copied (`moving`: moved) out of their root.
    pub fn selected_nodes_go_out(&self, moving: bool) -> bool {
        let s = self.selection_summary();
        let only_nodes = s.virtual_entries > 0 && s.virtual_entries == s.files + s.folders;
        only_nodes && s.nodes_out == s.virtual_entries && (!moving || s.node_caps & CAN_DELETE != 0)
    }

    /// filemar's file operations changed `folders`: the shown container is read again when it is one of them (a
    /// copy into it; a move out of it).
    pub fn recheck_node_level(&mut self, folders: &[PathBuf], cx: &mut Context<Self>) {
        if self.in_vfs_level() && !self.is_unloaded() && folders.contains(&self.folder) {
            self.refresh(cx);
        }
    }

    /// Whether the selection holds a plugin's node (commands then go by the capabilities of the nodes' types).
    pub fn has_selected_nodes(&self) -> bool {
        self.selection_summary().virtual_entries > 0
    }

    /// The `CAN_*` flags of the type of the shown container; 0 outside a plugin's root.
    fn container_caps(&self) -> u32 {
        match virtual_folder::vfs_level(&self.folder) {
            Some(level) => types::capabilities(level.plugin, &self.level.head.container_type),
            None => 0,
        }
    }

    /// The search box searches the shown container through its plugin.
    pub fn container_searchable(&self) -> bool {
        self.container_caps() & CAN_SEARCH != 0
    }

    /// Nodes deleted from the shown container can go to its plugin's trash.
    pub fn container_has_trash(&self) -> bool {
        self.container_caps() & HAS_TRASH != 0
    }

    /// The node types the user can create in the shown container: (type id, label).
    pub fn creatable_nodes(&self) -> Vec<(String, String)> {
        match virtual_folder::vfs_level(&self.folder) {
            Some(level) if self.nodes.query.is_none() => {
                types::creatable(level.plugin, &self.level.head.container_type)
            }
            _ => Vec::new(),
        }
    }

    /// The paths of the selected nodes, in view order.
    pub fn selected_node_paths(&self) -> Vec<PathBuf> {
        let nodes = self.sel.in_order(&self.view).filter(|&i| self.is_virtual_entry(i as usize));
        nodes.filter_map(|i| self.entry_path(i as usize)).collect()
    }

    /// The selected nodes as favorites: their paths, labels and node types.
    pub fn selected_node_favorites(&self) -> Vec<FavoriteNode> {
        let entries = &self.level.entries;
        let nodes = self.sel.in_order(&self.view).map(|i| i as usize);
        nodes
            .filter(|&i| i < entries.len() && self.is_virtual_entry(i))
            .filter_map(|i| {
                let path = self.entry_path(i)?.to_string_lossy().into_owned();
                let (label, node_type) = (self.listing.name(i).to_owned(), entries.node_type(i).to_owned());
                Some(FavoriteNode { path, label, node_type })
            })
            .collect()
    }

    /// The shown container of a plugin as a favorite: named as its tab is.
    pub fn container_favorite(&self) -> Option<FavoriteNode> {
        if !self.in_vfs_level() {
            return None;
        }
        let path = self.folder.to_string_lossy().into_owned();
        let described = crate::plugins::vfs::levels::get(&path).map(|d| d.title).filter(|t| !t.is_empty());
        let label = described.unwrap_or_else(|| crate::tabs::folder_title(&self.folder).into_owned());
        Some(FavoriteNode { path, label, node_type: self.level.head.container_type.clone() })
    }

    /// The label of the first selected item (what a confirmation names).
    pub fn first_selected_label(&self) -> String {
        self.sel.in_order(&self.view).next().map(|i| self.listing.name(i as usize).to_owned()).unwrap_or_default()
    }

    /// Hands the activation of those of `items` whose type has `CAN_ACTIVATE` to their plugin (`target`:
    /// `ACTIVATE_*`) and takes them out of `items`; true when there were any.
    pub(super) fn activate_nodes(&mut self, items: &mut Vec<u32>, target: u32, cx: &mut Context<Self>) -> bool {
        let nodes: Vec<PathBuf> = items
            .iter()
            .filter(|&&i| self.node_can(i as usize, CAN_ACTIVATE))
            .filter_map(|&i| self.entry_path(i as usize))
            .collect();
        if nodes.is_empty() {
            return false;
        }
        items.retain(|&i| !self.node_can(i as usize, CAN_ACTIVATE));
        self.run_node_op(NodeOp::Activate { nodes, target }, cx);
        true
    }

    /// "Open in new tab" / "Open in new window" for the selected nodes that their plugin activates; true when
    /// there were any.
    pub fn activate_selected(&mut self, target: u32, cx: &mut Context<Self>) -> bool {
        let mut items: Vec<u32> = self.sel.in_order(&self.view).collect();
        self.activate_nodes(&mut items, target, cx)
    }

    /// Opens the nodes among `items` that filemar opens itself (the plugin does not activate them): files to
    /// filemar (`ROLE_FILE`) with the programs the system opens them with, fetched first; any other says that its
    /// plugin does not open it.
    pub(super) fn open_nodes(&mut self, items: &[u32], cx: &mut Context<Self>) {
        let mut files = Vec::new();
        let mut others = false;
        for &i in
            items.iter().filter(|&&i| self.is_virtual_entry(i as usize) && !self.listing.item(i as usize).is_dir())
        {
            match self.entry_path(i as usize).filter(|_| self.level.role(i as usize) == ROLE_FILE) {
                Some(path) => files.push(path),
                None => others = true,
            }
        }
        if others {
            self.show_message(t("Its plugin does not open this item.").to_owned(), false, cx);
        }
        if !files.is_empty() {
            self.open_nodes_in_programs(files);
        }
    }

    /// Opens the nodes `nodes` with the programs the system opens their kinds of files with, one after the other on
    /// a worker; errors show in the status bar.
    pub fn open_nodes_in_programs(&self, nodes: Vec<PathBuf>) {
        let (platform, send) = (self.platform, self.sender());
        crate::dialogs::spawn_worker("open nodes", move || {
            for node in nodes {
                match crate::plugins::vfs::opened::open(&node, crate::plugins::vfs::opened::Program::Default, platform)
                {
                    Err(e) if !e.is_empty() => send(super::Async::Error(e)),
                    _ => {}
                }
            }
        });
    }

    /// The list enters item `i`: a container among a plugin's nodes is remembered with its type.
    pub(super) fn note_entered(&self, i: usize) {
        if let (Some(path), true) = (self.entry_path(i), self.is_virtual_entry(i))
            && let Some(path) = path.to_str()
        {
            crate::plugins::vfs::kinds::note(path, self.level.entries.node_type(i));
        }
    }

    /// Runs `op` as a job of its plugin; its end comes back to this list ([`Self::node_op_done`]).
    pub fn run_node_op(&mut self, op: NodeOp, cx: &mut Context<Self>) {
        let list = cx.entity().downgrade();
        op.start(cx, move |result, cx| {
            let _ = list.update(cx, |l, cx| l.node_op_done(result, cx));
        });
    }

    /// An operation ended: why it failed shows in the status bar; the node it answered is selected once shown.
    fn node_op_done(&mut self, result: Result<Option<PathBuf>, String>, cx: &mut Context<Self>) {
        match result {
            Ok(node) => {
                self.nodes.select = node.and_then(|path| path.to_str().map(str::to_owned));
                if self.nodes.query.is_some() {
                    // What was found may have changed: the plugin searches again.
                    self.refresh(cx);
                } else {
                    self.select_answered_node(cx);
                }
            }
            Err(reason) if reason.is_empty() => {}
            Err(reason) => self.show_message(reason, true, cx),
        }
    }

    /// Selects the node an operation answered if the list shows it by now (else when the plugin's change comes).
    pub(super) fn select_answered_node(&mut self, cx: &mut Context<Self>) {
        let Some(address) = self.nodes.select.take() else { return };
        match self.entries_at(std::slice::from_ref(&address)).first().copied() {
            Some(item) => {
                self.sel.clear();
                self.sel.set(item, true);
                (self.sel.cursor, self.sel.anchor, self.scroll.to_item) = (Some(item), Some(item), Some(item));
                cx.notify();
            }
            None if self.in_vfs_level() => self.nodes.select = Some(address),
            None => {}
        }
    }

    /// Deletes the selected nodes (`trash`: into the plugin's trash). The caller asked the user where needed.
    pub fn delete_nodes(&mut self, nodes: Vec<PathBuf>, trash: bool, cx: &mut Context<Self>) {
        if !nodes.is_empty() {
            self.run_node_op(NodeOp::Delete { nodes, trash }, cx);
        }
    }

    /// Copies or moves `sources` into the container `target` (pasted or dropped here).
    pub fn transfer_nodes(&mut self, sources: Vec<PathBuf>, target: PathBuf, moving: bool, cx: &mut Context<Self>) {
        self.run_node_op(NodeOp::Transfer { sources, target, moving }, cx);
    }

    /// The single selected container among a plugin's nodes (the target of "Paste into folder").
    pub fn selected_container_node(&self) -> Option<PathBuf> {
        let mut selected = self.sel.in_order(&self.view);
        let (item, None) = (selected.next()? as usize, selected.next()) else { return None };
        (self.is_virtual_entry(item) && self.listing.item(item).is_dir()).then(|| self.entry_path(item)).flatten()
    }

    /// "New": a row named like the node type `label` joins the list with its name being edited; Enter creates a
    /// node of the type `node_type` with the typed name, Esc drops the row.
    pub fn begin_new_node(&mut self, node_type: &str, label: &str, cx: &mut Context<Self>) {
        let Some(level) = virtual_folder::vfs_level(&self.folder) else { return };
        if self.loader.is_some() || self.rename.is_some() || types::get(level.plugin, node_type).is_none() {
            return;
        }
        let container = types::get(level.plugin, node_type).is_some_and(|t| t.flags & NODE_TYPE_CONTAINER != 0);
        let flags = if container { filemar_plugin_host::client::IS_CONTAINER } else { 0 };
        self.level.entries.push(NodeParts { id: DRAFT_ID, label, node_type, flags, real_is_id: false }, []);
        let plugin = level.plugin.to_owned();
        self.level.sync_types(Some(&plugin));
        let at = self.level.entries.len() - 1;
        self.listing.push_str(label, super::loader_vfs::plugin_meta(&self.level.entries, at));
        let item = (self.listing.len() - 1) as u32;
        self.order.push(item);
        self.sel.resize(self.listing.len());
        // The new row stands at the end until its node exists (no sort moves it away from the eye).
        self.rebuild_view();
        if !self.view.contains(&item) {
            self.view.push(item);
        }
        self.sel.clear();
        self.sel.set(item, true);
        (self.sel.cursor, self.sel.anchor) = (Some(item), Some(item));
        self.begin_draft_rename(item, node_type.to_owned());
        cx.notify();
    }

    /// Takes the row of a node that was not created (or is created by now) out of the list.
    pub(super) fn remove_draft(&mut self, item: u32) {
        let i = item as usize;
        if i >= self.level.entries.len() || self.level.entries.id(i) != DRAFT_ID || self.listing.item(i).is_removed() {
            return;
        }
        self.listing.mark_removed(i);
        self.removed += 1;
        self.order.retain(|&x| x != item);
        self.sel.set(item, false);
        if self.sel.cursor == Some(item) {
            (self.sel.cursor, self.sel.anchor) = (None, None);
        }
        self.rebuild_view();
    }

    /// The name of a node was entered: `draft` is the type of a node to create with it, else the node `item` is
    /// renamed.
    pub(super) fn commit_node_name(&mut self, item: u32, draft: Option<String>, name: &str, cx: &mut Context<Self>) {
        let name = name.trim();
        match draft {
            Some(node_type) => {
                self.remove_draft(item);
                if !name.is_empty() {
                    let (container, name) = (self.folder.clone(), name.to_owned());
                    self.run_node_op(NodeOp::Create { container, node_type, name }, cx);
                }
            }
            None => {
                if name.is_empty() || name == self.listing.name(item as usize) {
                    return;
                }
                let Some(node) = self.entry_path(item as usize) else { return };
                self.run_node_op(NodeOp::Rename { node, name: name.to_owned() }, cx);
            }
        }
    }

    /// The search box asks the shown container's plugin for the nodes that match `query` (empty: its children
    /// are shown again); false when the container's type cannot be searched – the box filters what is loaded.
    pub(super) fn search_container(&mut self, query: &str, cx: &mut Context<Self>) -> bool {
        let query = Some(query.trim()).filter(|q| !q.is_empty() && self.container_searchable()).map(str::to_owned);
        let searched = query.is_some();
        if self.nodes.query != query {
            self.nodes.query = query;
            self.start_loading(false);
            cx.notify();
        }
        searched
    }

    /// The nodes shown are what the container's plugin found for the search box's text.
    pub fn is_container_searched(&self) -> bool {
        self.nodes.query.is_some()
    }

    /// Leaving the container (or its plugin's results): nothing waits to be selected, no query stays.
    pub(super) fn reset_node_ops(&mut self) {
        self.nodes = NodeOpsState::default();
    }
}
