//! The plugins' buttons, toolbars, menu bar entries and status bar items (API 0.3). Buttons and entries run plugin
//! commands (`registry::command_key`); icons are the plugins' registered icons ([`super::view`]).

use super::registry::command_key;
use filemar_plugin_host::client::{Button, Contribution, StatusItem};

/// A button of a running plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginButton {
    pub plugin: String,
    pub id: String,
    /// filemar's id of the command it runs.
    pub command: String,
    /// The plugin's toolbar id; empty: the command bar.
    pub toolbar: String,
    /// The plugin's icon id; empty: none.
    pub icon: String,
    pub label: String,
}

/// A toolbar of a running plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginToolbar {
    pub plugin: String,
    pub id: String,
    /// `plugin.<plugin id>.<toolbar id>`: the settings' key (hidden toolbars).
    pub key: String,
    pub title: String,
}

/// An entry of a menu bar menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginMenuBarItem {
    pub plugin: String,
    pub id: String,
    /// filemar's id of the command.
    pub command: String,
    /// `MENUBAR_*`.
    pub menu: u32,
}

/// A status bar item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginStatusItem {
    pub plugin: String,
    pub id: String,
    pub text: String,
    pub tooltip: String,
    pub icon: String,
    /// filemar's id of the command run on a click; empty: none.
    pub command: String,
}

#[derive(Default)]
pub struct UiContributions {
    buttons: Vec<PluginButton>,
    toolbars: Vec<PluginToolbar>,
    menu_items: Vec<PluginMenuBarItem>,
    status: Vec<PluginStatusItem>,
}

impl UiContributions {
    /// Takes a contribution of this kind; `false` for other kinds.
    pub fn add(&mut self, plugin: &str, contribution: &Contribution) -> bool {
        let p = plugin.to_owned();
        match contribution {
            Contribution::Button(Button { id, command, toolbar, icon, label }) => {
                self.buttons.retain(|b| !(b.plugin == plugin && b.id == *id));
                self.buttons.push(PluginButton {
                    plugin: p,
                    id: id.clone(),
                    command: command_key(plugin, command),
                    toolbar: toolbar.clone(),
                    icon: icon.clone(),
                    label: label.clone(),
                });
            }
            Contribution::Toolbar { id, title } => {
                self.toolbars.retain(|t| !(t.plugin == plugin && t.id == *id));
                let key = command_key(plugin, id);
                self.toolbars.push(PluginToolbar { plugin: p, id: id.clone(), key, title: title.clone() });
            }
            Contribution::MenuBarItem { id, command, menu } => {
                self.menu_items.retain(|m| !(m.plugin == plugin && m.id == *id));
                let command = command_key(plugin, command);
                self.menu_items.push(PluginMenuBarItem { plugin: p, id: id.clone(), command, menu: *menu });
            }
            Contribution::StatusItem(StatusItem { id, text, tooltip, icon, command }) => {
                self.status.retain(|s| !(s.plugin == plugin && s.id == *id));
                let command = if command.is_empty() { String::new() } else { command_key(plugin, command) };
                self.status.push(PluginStatusItem {
                    plugin: p,
                    id: id.clone(),
                    text: text.clone(),
                    tooltip: tooltip.clone(),
                    icon: icon.clone(),
                    command,
                });
            }
            _ => return false,
        }
        true
    }

    /// Changes a status bar item's text; false if there is no such item.
    pub fn set_status(&mut self, plugin: &str, id: &str, text: String, tooltip: String) -> bool {
        let Some(item) = self.status.iter_mut().find(|s| s.plugin == plugin && s.id == id) else { return false };
        (item.text, item.tooltip) = (text, tooltip);
        true
    }

    pub fn withdraw(&mut self, plugin: &str, ids: &[String]) {
        let gone = |p: &str, id: &str| p == plugin && ids.iter().any(|x| x == id);
        self.buttons.retain(|b| !gone(&b.plugin, &b.id));
        self.toolbars.retain(|t| !gone(&t.plugin, &t.id));
        self.menu_items.retain(|m| !gone(&m.plugin, &m.id));
        self.status.retain(|s| !gone(&s.plugin, &s.id));
    }

    pub fn remove_plugin(&mut self, plugin: &str) {
        self.buttons.retain(|b| b.plugin != plugin);
        self.toolbars.retain(|t| t.plugin != plugin);
        self.menu_items.retain(|m| m.plugin != plugin);
        self.status.retain(|s| s.plugin != plugin);
    }

    pub fn clear(&mut self) {
        *self = UiContributions::default();
    }

    /// The buttons of the command bar, in the order they were registered.
    pub fn command_bar(&self) -> impl Iterator<Item = &PluginButton> {
        self.buttons.iter().filter(|b| b.toolbar.is_empty())
    }

    pub fn toolbars(&self) -> &[PluginToolbar] {
        &self.toolbars
    }

    /// The buttons of `toolbar`.
    pub fn toolbar_buttons<'a>(&'a self, toolbar: &'a PluginToolbar) -> impl Iterator<Item = &'a PluginButton> {
        self.buttons.iter().filter(|b| b.plugin == toolbar.plugin && b.toolbar == toolbar.id)
    }

    /// The entries of menu bar menu `menu` (`MENUBAR_*`).
    pub fn menu_items(&self, menu: u32) -> impl Iterator<Item = &PluginMenuBarItem> {
        self.menu_items.iter().filter(move |m| m.menu == menu)
    }

    pub fn status_items(&self) -> &[PluginStatusItem] {
        &self.status
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbars_keep_their_buttons_and_withdrawing_clears_them() {
        let mut ui = UiContributions::default();
        ui.add("p", &Contribution::Toolbar { id: "bar".into(), title: "Bar".into() });
        let button = |id: &str, toolbar: &str| {
            Contribution::Button(Button {
                id: id.into(),
                command: "run".into(),
                toolbar: toolbar.into(),
                ..Button::default()
            })
        };
        ui.add("p", &button("a", "bar"));
        ui.add("p", &button("b", ""));
        assert_eq!(ui.command_bar().map(|b| b.command.as_str()).collect::<Vec<_>>(), ["plugin.p.run"]);
        let bar = ui.toolbars()[0].clone();
        assert_eq!(ui.toolbar_buttons(&bar).count(), 1);
        ui.withdraw("p", &["bar".into(), "a".into()]);
        assert!(ui.toolbars().is_empty() && ui.toolbar_buttons(&bar).count() == 0);
        assert!(!ui.set_status("p", "s", "x".into(), String::new()));
    }
}
