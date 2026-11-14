//! The plugins' navigation pane sections and their entries (API 0.4). Sections show after filemar's own while they
//! have entries; the user collapses and hides them (setting `hidden_plugin_sections`, key
//! `plugin.<plugin id>.<section id>`).

use super::registry::COMMAND_PREFIX;
use super::view::ViewContributions;
use crate::icons::IconSet;
use filemar_plugin_host::client::SidebarEntry;
use gpui::{Rgba, SharedString};
use std::path::PathBuf;
use std::sync::Arc;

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
}

#[derive(Default)]
pub struct Places {
    sections: Vec<PluginSection>,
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
            node,
            entries,
        };
        self.sections.push(section);
        self.generation += 1;
    }

    /// Replaces the entries of `plugin`'s section `id` (icons resolved from `view`).
    pub fn set_entries(&mut self, plugin: &str, id: &str, entries: Vec<SidebarEntry>, view: &ViewContributions) {
        let Some(section) = self.sections.iter_mut().find(|s| s.plugin == plugin && s.id == id) else { return };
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
            })
            .collect();
        section.entries = entries.into();
        self.generation += 1;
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
    }

    pub fn clear(&mut self) {
        self.retain(|_| false);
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
