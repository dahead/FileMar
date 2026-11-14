//! A message a plugin shows instead of a level's entries (API 0.9, e.g. "Not connected"): centered in the empty
//! list like filemar's own messages, with a button below that runs one of the plugin's commands (e.g. "Connect").
//! Refresh asks the plugin again.

use super::geom::{Rect, V2, v2};
use super::text::{Align, Painter, Size};
use super::{FileList, ListEvent};
use crate::shared::Shared;
use crate::theme::metrics as m;
use gpui::Context;

/// Padding of the button around its label.
const PAD: f32 = 12.0;

impl FileList {
    /// The plugin's message for the shown level, if it sent one.
    pub(super) fn plugin_message(&self) -> Option<&str> {
        let (text, _) = self.level.head.message.as_ref().filter(|_| self.in_plugin_folder())?;
        Some(text)
    }

    /// Before painting: the title of the message's command (`None`: no button, or the command is gone) and the
    /// icons of the shown level's plugin (taken again only when they changed).
    pub(super) fn sync_level(&mut self, cx: &Context<Self>) {
        let key = self.message_command();
        let plugins = &Shared::get(cx).plugins;
        self.vfolder.button = key.and_then(|key| plugins.contributions.command(&key).map(|c| c.title.clone()));
        let Some(level) = filemar_core::virtual_folder::vfs_level(&self.folder) else {
            self.vfolder.icons.clear();
            return;
        };
        let kept = &self.vfolder.icons;
        let same = plugins.view.icons_of(level.plugin).count() == kept.len()
            && plugins.view.icons_of(level.plugin).zip(kept).all(|((id, i), (kept_id, k))| id == kept_id && i == k);
        if !same {
            self.vfolder.icons =
                plugins.view.icons_of(level.plugin).map(|(id, i)| (id.to_owned(), i.clone())).collect();
        }
    }

    /// The icon the plugin gave entry `i` (a registered icon of its own).
    pub(super) fn entry_plugin_icon(&self, i: usize) -> Option<&crate::icons::IconSet> {
        let id = self.entry_icon(i)?;
        self.level_icon(id)
    }

    /// The icon `id` of the shown level's plugin.
    pub(super) fn level_icon(&self, id: &str) -> Option<&crate::icons::IconSet> {
        self.vfolder.icons.iter().find(|(kept, _)| kept == id).map(|(_, icon)| icon)
    }

    /// The link after a plugin's message in the status bar (entries are shown): its title and command key.
    pub(super) fn message_link(&self) -> Option<(String, String)> {
        if self.view.is_empty() || self.message.is_none() {
            return None;
        }
        Some((self.vfolder.button.clone()?, self.message_command()?))
    }

    /// filemar's key of the message's command.
    fn message_command(&self) -> Option<String> {
        let (_, command) = self.level.head.message.as_ref().filter(|(_, c)| !c.is_empty())?;
        let plugin = filemar_core::virtual_folder::plugin_folder(&self.folder)?.plugin;
        Some(crate::plugins::registry::command_key(plugin, command))
    }

    /// Paints the button below the message centered at `x`, its top at `top`.
    pub(super) fn paint_message_button(&self, painter: &mut Painter, x: f32, top: f32) {
        let Some(label) = &self.vfolder.button else {
            self.vfolder.button_rect.set(None);
            return;
        };
        let p = self.palette;
        let width = f32::from(painter.shape(label, Size::Body, p.text).width) + 2.0 * PAD;
        let rect = Rect::from_min_max(v2(x - width / 2.0, top), v2(x + width / 2.0, top + m::CONTROL_HEIGHT));
        let hovered = rect.contains(self.pointer.pos);
        let fill = if hovered {
            crate::theme::mix(p.content, p.text, 0.12)
        } else {
            crate::theme::mix(p.content, p.text, 0.06)
        };
        painter.rect(rect, m::RADIUS_CONTROL as f32, fill);
        painter.stroke(rect, m::RADIUS_CONTROL as f32, 1.0, crate::theme::mix(p.divider, p.text, 0.2));
        painter.text(rect.center(), Align::Center, label, Size::Body, p.text);
        self.vfolder.button_rect.set(Some(rect));
    }

    /// A press on the message's button runs its command; false when `p` is not on it.
    pub(super) fn press_message_button(&mut self, p: V2, cx: &mut Context<Self>) -> bool {
        if !self.view.is_empty() || !self.vfolder.button_rect.get().is_some_and(|r| r.contains(p)) {
            return false;
        }
        if let Some(key) = self.message_command() {
            cx.emit(ListEvent::PluginCommand(key));
        }
        true
    }
}

/// What the self-test reads of one shown node.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BenchNode {
    pub name: String,
    pub type_label: String,
    pub values: Vec<String>,
    pub cells: Vec<String>,
}

impl BenchLevel {
    /// The node shown as `name`.
    pub fn node(&self, name: &str) -> Option<&BenchNode> {
        self.nodes.iter().find(|n| n.name == name)
    }
}

/// What the self-test reads of a shown plugin level.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BenchLevel {
    /// The shown columns' settings keys (`name`, `plugin.<plugin>.<id>`, …), as last painted.
    pub columns: Vec<String>,
    /// Every shown node by name with the text of its type and, per field of the profile, its value as the plugin
    /// gave it (a number in digits, nothing for none) and as its cell shows it.
    pub nodes: Vec<BenchNode>,
    /// The plugin's message and its button's title.
    pub message: Option<String>,
    pub button: Option<String>,
    /// The plugin's status bar text of the level.
    pub status: String,
    /// The progress of the running read: its fraction in percent and its item.
    pub progress: Option<(u32, String)>,
    /// The text of the "Folder" column of every shown item by name.
    pub folders: Vec<(String, String)>,
}

impl FileList {
    /// The shown level as the self-test checks it.
    pub fn bench_level(&self) -> BenchLevel {
        use filemar_plugin_host::client::Value;
        let columns = self.header.cols.iter().map(|&(c, ..)| self.header.bench_key(c)).collect();
        let name = |i: u32| self.display_name(i as usize).to_owned();
        let plugin = filemar_core::virtual_folder::vfs_level(&self.folder).map(|l| l.plugin).unwrap_or_default();
        let kind = |field: &str| crate::plugins::vfs::types::field_kind(plugin, field).unwrap_or_default();
        let node = |i: u32| {
            let values = self.level.head.fields.iter().map(|field| self.node_value(plugin, field, i as usize));
            let raw = |value: Option<Value<'_>>| match value {
                Some(Value::Text(text)) => text.to_owned(),
                Some(Value::Number(number)) => number.to_string(),
                Some(Value::None) | None => String::new(),
            };
            let cell = |(value, field): (Option<Value<'_>>, &String)| {
                let mut text = String::new();
                crate::plugins::vfs::facts::value_text(value.unwrap_or_default(), kind(field), &mut text);
                text
            };
            BenchNode {
                name: name(i),
                type_label: self.node_type_label(i as usize).unwrap_or_default().to_owned(),
                values: values.clone().map(raw).collect(),
                cells: values.zip(&self.level.head.fields).map(cell).collect(),
            }
        };
        BenchLevel {
            columns,
            nodes: if self.in_vfs_level() { self.view.iter().map(|&i| node(i)).collect() } else { Vec::new() },
            message: self.plugin_message().map(str::to_owned),
            button: self.vfolder.button.clone(),
            status: self.virtual_status().to_owned(),
            progress: self.vfolder.progress.as_ref().map(|p| ((p.fraction * 100.0).round() as u32, p.item.clone())),
            folders: self
                .view
                .iter()
                .map(|&i| {
                    let mut folder = String::new();
                    self.result_folder(i as usize, &mut folder);
                    (name(i), folder)
                })
                .collect(),
        }
    }

    /// Presses the button below the plugin's message (self-test).
    pub fn bench_press_message_button(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(rect) = self.vfolder.button_rect.get() else { return false };
        self.press_message_button(rect.center(), cx)
    }
}
