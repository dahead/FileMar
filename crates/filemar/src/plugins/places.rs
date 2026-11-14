//! The plugins' navigation pane sections and their entries (API 0.4). Sections show after filemar's own while they
//! have entries; the user collapses and hides them (setting `hidden_plugin_sections`, key
//! `plugin.<plugin id>.<section id>`).

use super::registry::COMMAND_PREFIX;
use super::view::ViewContributions;
use crate::icons::IconSet;
use filemar_plugin_host::client::SidebarEntry;
use gpui::{Rgba, SharedString};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The entries as the pane shows them, their icons resolved from `view`.
fn resolved(plugin: &str, entries: Vec<SidebarEntry>, view: &ViewContributions) -> Arc<[PluginEntry]> {
    let entries: Vec<PluginEntry> = entries
        .into_iter()
        .map(|e| PluginEntry {
            icon: (!e.icon.is_empty()).then(|| view.icon(plugin, &e.icon).cloned()).flatten(),
            color: super::view::argb(e.color),
            color_dark: super::view::argb(e.color_dark),
            label: e.label.into(),
            path: PathBuf::from(e.path),
            tooltip: e.tooltip.into(),
            node_type: Some(e.node_type).filter(|t| !t.is_empty()),
            container: e.container,
            has_children: e.has_children,
        })
        .collect();
    entries.into()
}

/// An entry of a plugin's section.
#[derive(Clone, Debug)]
pub struct PluginEntry {
    pub label: SharedString,
    pub path: PathBuf,
    pub tooltip: SharedString,
    pub icon: Option<IconSet>,
    /// A dot before the label (no icon), in a light and a dark theme.
    pub color: Option<Rgba>,
    pub color_dark: Option<Rgba>,
    /// The entry is a node of this type of the plugin's (a section that shows a node's children).
    pub node_type: Option<String>,
    /// A node that is a container: a click shows its children in the list.
    pub container: bool,
    /// A node that has children the pane can show: it expands.
    pub has_children: bool,
}

/// A section of a running plugin.
#[derive(Clone, Debug)]
pub struct PluginSection {
    /// Unique in this process (never reused).
    pub serial: u32,
    pub plugin: String,
    pub id: String,
    /// `plugin.<plugin id>.<section id>`: the settings' key.
    pub key: String,
    pub title: SharedString,
    /// The path of the node whose children are the entries (API 0.9); `None`: the plugin sets the entries.
    pub node: Option<String>,
    pub entries: Arc<[PluginEntry]>,
    /// filemar holds the node whose children the section shows.
    _hold: Option<super::vfs::Hold>,
}

#[derive(Default)]
pub struct Places {
    sections: Vec<PluginSection>,
    /// What the pane shows below expanded nodes, by the node's path; a node is in here from the moment a window
    /// asks for its children (empty until they are read).
    children: HashMap<PathBuf, Option<Arc<[PluginEntry]>>>,
    next_serial: u32,
    /// Bumped on every change (the navigation panes build their rows again).
    pub generation: u64,
}

impl Places {
    pub fn add_section(&mut self, plugin: &str, id: String, title: String, node: Option<String>) {
        let entries = self.section(plugin, &id).map_or_else(|| Arc::from(Vec::new()), |s| s.entries.clone());
        self.sections.retain(|s| !(s.plugin == plugin && s.id == id));
        self.next_serial += 1;
        let key = format!("{COMMAND_PREFIX}{plugin}.{id}");
        let section = PluginSection {
            serial: self.next_serial,
            plugin: plugin.to_owned(),
            id,
            key,
            title: title.into(),
            _hold: node.as_deref().and_then(|node| super::vfs::Hold::new(std::path::Path::new(node))),
            node,
            entries,
        };
        self.sections.push(section);
        self.generation += 1;
    }

    /// Replaces the entries of `plugin`'s section `id` (icons resolved from `view`).
    pub fn set_entries(&mut self, plugin: &str, id: &str, entries: Vec<SidebarEntry>, view: &ViewContributions) {
        let Some(section) = self.sections.iter_mut().find(|s| s.plugin == plugin && s.id == id) else { return };
        section.entries = resolved(plugin, entries, view);
        self.generation += 1;
    }

    /// A window expanded the node `node`: its children are read (again), and from now on whenever they change.
    pub fn want_children(&mut self, node: &Path) {
        self.children.entry(node.to_owned()).or_insert(None);
    }

    /// The children of `plugin`'s node `node` were read for the pane.
    pub fn set_children(&mut self, plugin: &str, node: &str, entries: Vec<SidebarEntry>, view: &ViewContributions) {
        self.children.insert(PathBuf::from(node), Some(resolved(plugin, entries, view)));
        self.generation += 1;
    }

    /// What the pane shows below the expanded node `node`; `None` until they are read.
    pub fn children(&self, node: &Path) -> Option<&Arc<[PluginEntry]>> {
        self.children.get(node)?.as_ref()
    }

    /// Whether `node` is known to have no children the pane can show (no expander).
    pub fn is_leaf(&self, node: &Path) -> bool {
        self.children(node).is_some_and(|c| c.is_empty())
    }

    /// Whether the pane has asked for the children of `node` (they are read again when they change).
    pub fn shows_children(&self, node: &Path) -> bool {
        self.children.contains_key(node)
    }

    fn section(&self, plugin: &str, id: &str) -> Option<&PluginSection> {
        self.sections.iter().find(|s| s.plugin == plugin && s.id == id)
    }

    /// Removes `plugin`'s sections with these ids.
    pub fn withdraw(&mut self, plugin: &str, ids: &[String]) {
        self.retain(|s| !(s.plugin == plugin && ids.contains(&s.id)));
    }

    pub fn remove_plugin(&mut self, plugin: &str) {
        self.retain(|s| s.plugin != plugin);
        let of_plugin =
            |node: &Path| filemar_core::virtual_folder::plugin_folder(node).is_some_and(|f| f.plugin == plugin);
        self.children.retain(|node, _| !of_plugin(node));
    }

    pub fn clear(&mut self) {
        self.retain(|_| false);
        self.children.clear();
    }

    fn retain(&mut self, keep: impl Fn(&PluginSection) -> bool) {
        let before = self.sections.len();
        self.sections.retain(|s| keep(s));
        if self.sections.len() != before {
            self.generation += 1;
        }
    }

    /// The sections of `plugin` that show the children of the node `path`: their ids.
    pub fn showing(&self, plugin: &str, path: &str) -> Vec<String> {
        let shows = |s: &&PluginSection| s.plugin == plugin && s.node.as_deref() == Some(path);
        self.sections.iter().filter(shows).map(|s| s.id.clone()).collect()
    }

    /// Every section, in the order the plugins registered them.
    pub fn sections(&self) -> &[PluginSection] {
        &self.sections
    }
}
