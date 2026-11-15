//! What a list keeps of a plugin's folder: its nodes by item index ([`NodeList`], texts in one arena) and what
//! the list shows besides them (status, columns, preselection, message). One model for both kinds: the children of
//! a container of a plugin's root (API 0.9), whose head comes from the container's description and its profile
//! ([`crate::plugins::vfs`]), and the path lists of API 0.4–0.8, whose paths become nodes that stand for real files
//! when they are read.

use super::FileList;
use filemar_core::virtual_folder;
use filemar_plugin_api::abi::{FIELD_PATH, PROFILE_LOCATION, PROFILE_TYPE};
use filemar_plugin_host::client::{NodeList, Profile, Value};
use gpui::Context;
use std::path::{Path, PathBuf};

/// What a list shows of a container besides its children.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LevelHead {
    /// The status bar text.
    pub status: String,
    /// Paths of the nodes to select once shown.
    pub selected: Vec<String>,
    /// The fields of the container's profile: the columns after the name, and the order of a node's values.
    pub fields: Vec<String>,
    /// The profile shows a column with the name of each node's type.
    pub type_column: bool,
    /// The profile shows a column with the place of nodes that lie deeper.
    pub location_column: bool,
    /// The first field whose values are real paths: a node with a value there stands for that file.
    pub path_field: Option<usize>,
    /// A message instead of nodes, and the id of the plugin's command shown as its button.
    pub message: Option<(String, String)>,
    /// The id of the container's own node type (what can be done in it); empty: its plugin did not say.
    pub container_type: String,
}

impl LevelHead {
    /// Takes what `plugin`'s profile says is shown (`None`: nothing but the name).
    pub fn show(&mut self, plugin: &str, profile: Option<&Profile>) {
        let flags = profile.map_or(0, |p| p.flags);
        self.fields = profile.map(|p| p.fields.clone()).unwrap_or_default();
        (self.type_column, self.location_column) = (flags & PROFILE_TYPE != 0, flags & PROFILE_LOCATION != 0);
        let is_path = |field: &String| crate::plugins::vfs::types::field_kind(plugin, field) == Some(FIELD_PATH);
        self.path_field = self.fields.iter().position(is_path);
    }
}

/// A batch of a read: its nodes (in the order of the listing batch they come with) and, from the first answer,
/// the head.
#[derive(Debug, Default)]
pub struct LevelBatch {
    pub entries: NodeList,
    pub head: Option<LevelHead>,
}

/// What a node type shows in the list: its name and the ids of its icon and of the icon drawn over it.
#[derive(Clone, Debug, Default)]
pub struct ShownType {
    pub label: String,
    pub icon: String,
    pub overlay: String,
    /// What filemar may ask of a node of the type (`CAN_*`).
    pub capabilities: u32,
    /// Which of filemar's own items its nodes behave like (`ROLE_*`).
    pub role: u32,
}

/// The nodes of the shown plugin folder.
#[derive(Clone, Debug, Default)]
pub struct Level {
    pub entries: NodeList,
    pub head: LevelHead,
    /// What the node types of `entries` show, by their index in [`NodeList::types`].
    pub types: Vec<ShownType>,
}

/// Hands a changed description (of the level `path`; `None`: a changed profile, any level) to every list, which
/// then selects the entries with the addresses `selected` (none: its selection stays).
pub fn described(path: Option<&str>, selected: &[String], cx: &mut gpui::App) {
    let handles: Vec<_> = crate::windows::Windows::get(cx).list.iter().map(|w| w.handle).collect();
    for handle in handles {
        let _ = handle.update(cx, |root, _, cx| {
            for list in root.lists() {
                list.update(cx, |l, cx| l.level_described(path, selected, cx));
            }
        });
    }
}

impl Level {
    /// Takes a batch of `plugin`'s nodes (`None`: of a path list): appended to a streamed read, or replacing
    /// everything (`replace`: a complete reload).
    pub fn take(&mut self, batch: LevelBatch, replace: bool, plugin: Option<&str>) {
        if replace {
            self.entries = batch.entries;
        } else {
            self.entries.append(batch.entries);
        }
        match batch.head {
            // A message that ends a read after nodes came keeps what the container's first answer said.
            Some(head) if head.message.is_some() && !self.entries.is_empty() => self.head.message = head.message,
            Some(head) => self.head = head,
            None => {}
        }
        self.sync_types(plugin);
    }

    /// Reads what the node types of the nodes show (after the nodes changed).
    pub fn sync_types(&mut self, plugin: Option<&str>) {
        let Some(plugin) = plugin else { return self.types.clear() };
        let shown = |i: usize| {
            let id = self.entries.str(self.entries.types[i]);
            let registered = crate::plugins::vfs::types::get(plugin, id);
            let shown = |t: std::sync::Arc<filemar_plugin_host::client::NodeType>| ShownType {
                label: t.label.clone(),
                icon: t.icon.clone(),
                overlay: t.overlay.clone(),
                capabilities: t.capabilities,
                role: t.role,
            };
            registered.map(shown).unwrap_or_default()
        };
        self.types = (0..self.entries.types.len()).map(shown).collect();
    }

    /// What the type of node `i` shows.
    fn shown_type(&self, i: usize) -> Option<&ShownType> {
        self.types.get(usize::from(self.entries.nodes.get(i)?.node_type))
    }

    /// The `CAN_*` flags of the type of node `i`.
    pub fn capabilities(&self, i: usize) -> u32 {
        self.shown_type(i).map_or(0, |t| t.capabilities)
    }

    /// The `ROLE_*` of the type of node `i`.
    pub fn role(&self, i: usize) -> u32 {
        self.shown_type(i).map_or(0, |t| t.role)
    }

    /// The real path node `i` stands for; empty: none.
    pub fn real_path(&self, i: usize) -> &str {
        if self.entries.real_is_id(i) {
            return self.entries.id(i);
        }
        match self.head.path_field.map(|field| self.entries.value(i, field)) {
            Some(Value::Text(path)) => path,
            _ => "",
        }
    }

    pub fn heap_bytes(&self) -> usize {
        self.entries.heap_bytes()
    }
}

impl FileList {
    /// The list shows a level of a virtual file system (API 0.9).
    pub fn in_vfs_level(&self) -> bool {
        virtual_folder::vfs_level(&self.folder).is_some()
    }

    /// The real path of item `i` (only while a plugin's virtual folder is shown and the entry has one).
    pub(super) fn real_path(&self, i: usize) -> Option<&Path> {
        if i >= self.level.entries.len() || !self.in_vfs_level() {
            return None;
        }
        Some(self.level.real_path(i)).filter(|p| !p.is_empty()).map(Path::new)
    }

    /// The id of entry `i` of a virtual file system's level.
    pub(super) fn entry_id(&self, i: usize) -> Option<&str> {
        (i < self.level.entries.len() && self.in_vfs_level()).then(|| self.level.entries.id(i))
    }

    /// The address of entry `i` of a virtual file system's level: the level's path, the entry's chain and its id.
    pub(super) fn entry_path(&self, i: usize) -> Option<PathBuf> {
        let id = self.entry_id(i)?;
        let mut path = self.folder.to_str()?.to_owned();
        for segment in self.level.entries.chain(i) {
            filemar_core::chain::push(&mut path, segment);
        }
        filemar_core::chain::push(&mut path, id);
        Some(PathBuf::from(path))
    }

    /// Text of the "Folder" column of entry `i` of a virtual file system's level: its chain joined by the
    /// folder's separator (empty for an entry that lies in the level). False when the entry has no chain.
    pub(super) fn entry_folder(&self, i: usize, separator: &str, out: &mut String) -> bool {
        if i >= self.level.entries.len() || !self.in_vfs_level() || !self.level.entries.has_chain(i) {
            return false;
        }
        for (n, segment) in self.level.entries.chain(i).enumerate() {
            if n > 0 {
                out.push_str(separator);
            }
            out.push_str(segment);
        }
        true
    }

    /// The shown level's description or profile changed: the status text and the columns follow.
    pub fn level_described(&mut self, path: Option<&str>, selected: &[String], cx: &mut Context<Self>) {
        let shown = self.folder.to_str();
        if !self.in_vfs_level() || path.is_some_and(|p| Some(p) != shown) {
            return;
        }
        let described = shown.and_then(crate::plugins::vfs::levels::get).unwrap_or_default();
        let profile = crate::plugins::vfs::profiles::of_level_named(&self.folder, &described.profile);
        self.level.head.status = described.status;
        if let Some(level) = virtual_folder::vfs_level(&self.folder) {
            self.level.head.show(level.plugin, profile.as_deref());
        }
        if !selected.is_empty() {
            self.vfolder.reselect = Some(selected.to_vec());
            // A read in progress selects them when it is done.
            if self.loader.is_none() {
                self.apply_plugin_reselect();
            }
        }
        cx.notify();
    }

    /// Whether item `i` is an entry of a virtual file system with nothing on the disk behind it: commands that
    /// touch the disk are off for it.
    pub fn is_virtual_entry(&self, i: usize) -> bool {
        self.entry_id(i).is_some() && self.real_path(i).is_none()
    }

    /// The value of node `i` for `plugin`'s field `field` while children of one of its containers are shown: a
    /// node's values follow the fields of the container's profile. `None` elsewhere.
    pub(super) fn node_value(&self, plugin: &str, field: &str, i: usize) -> Option<Value<'_>> {
        virtual_folder::vfs_level(&self.folder).filter(|l| l.plugin == plugin)?;
        let index = self.level.head.fields.iter().position(|id| id == field)?;
        (i < self.level.entries.len()).then(|| self.level.entries.value(i, index))
    }

    /// The ids of the node types of the selected nodes, in view order; none unless the children of a plugin's
    /// container are shown.
    pub fn selected_node_types(&self) -> Vec<&str> {
        if !self.in_vfs_level() {
            return Vec::new();
        }
        let entries = &self.level.entries;
        let selected = self.sel.in_order(&self.view).map(|i| i as usize);
        selected.filter(|&i| i < entries.len()).map(|i| entries.node_type(i)).collect()
    }

    /// The name of the type of node `i` (the Type column of a plugin's container).
    pub(super) fn node_type_label(&self, i: usize) -> Option<&str> {
        if !self.in_vfs_level() {
            return None;
        }
        self.level.shown_type(i).map(|t| t.label.as_str())
    }

    /// The tooltip of node `i`: its label, the label of its type, its address and its values under the titles of
    /// their fields; `None` for anything but a plugin's node.
    pub(super) fn node_tip(&self, i: usize) -> Option<String> {
        use crate::plugins::vfs::{address, facts};
        if !self.is_virtual_entry(i) {
            return None;
        }
        let plugin = virtual_folder::vfs_level(&self.folder)?.plugin;
        let entries = &self.level.entries;
        let address = self.entry_path(i).and_then(|path| address::joined(&path)).unwrap_or_default();
        let node = facts::Node {
            plugin,
            label: entries.label(i),
            node_type: entries.node_type(i),
            address: &address,
            fields: &self.level.head.fields,
        };
        Some(facts::tooltip(&facts::rows(&node, |field| entries.value(i, field))))
    }

    /// The id of the registered icon of the type of node `i`, if it has one.
    pub(super) fn entry_icon(&self, i: usize) -> Option<&str> {
        if i >= self.level.entries.len() || !self.in_vfs_level() {
            return None;
        }
        self.level.shown_type(i).map(|t| t.icon.as_str()).filter(|icon| !icon.is_empty())
    }

    /// The thumbnail of node `i` (`ext`: of its label; `stamp`: its time and size as the list has them), asked
    /// for when it is not there yet: of a plugin that provides thumbnails for the type, else – where the node's
    /// type allows reading – filemar's own. `None` also for a node nobody has a thumbnail for.
    pub(super) fn node_thumbnail(
        &self,
        icons: &mut crate::icons::Icons,
        i: usize,
        ext: &str,
        stamp: (i64, u64),
        px: u32,
    ) -> Option<crate::icons::Icon> {
        use crate::plugins::providers::{self, About};
        if !self.is_virtual_entry(i) {
            return None;
        }
        let own = self.node_can(i, filemar_plugin_api::abi::CAN_READ);
        let about = About::node(std::path::Path::new(""), ext);
        if !own && !providers::has(filemar_plugin_host::protocol::kinds::PROVIDER_THUMBNAIL, &about) {
            return None;
        }
        let entries = &self.level.entries;
        let key = (self.folder.as_path(), entries.id(i), entries.nodes[i].chain, stamp, px);
        icons.node_thumbnail(key, self.icon_generation.0, || {
            (self.entry_path(i).unwrap_or_default(), ext.to_owned(), px, own)
        })
    }

    /// The id of the icon drawn over the icon of node `i` (one of its plugin's, or one of filemar's), if its type
    /// names one.
    pub(super) fn entry_overlay(&self, i: usize) -> Option<&str> {
        if i >= self.level.entries.len() || !self.in_vfs_level() {
            return None;
        }
        self.level.shown_type(i).map(|t| t.overlay.as_str()).filter(|icon| !icon.is_empty())
    }

    /// The status bar text the plugin gave the shown folder.
    pub(super) fn virtual_status(&self) -> &str {
        if self.in_vfs_level() { &self.level.head.status } else { "" }
    }
}
