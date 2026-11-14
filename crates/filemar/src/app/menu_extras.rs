//! Entries of the menus that are not in the command table because they are found at runtime: the detected shells
//! (Shell menu, command bar's shell drop-down: open, open as tab, default shell), and at the end of the Tools menu
//! the plugins' commands (Plugins ▸) and the custom commands (disabled where they do not apply to the selection;
//! not in a plugin's level), the plugins' views in the View menu, and the plugins' menu bar entries.

use super::Root;
use crate::commands::Menu;
use crate::shared::Shared;
use crate::widgets::menu::MenuEntry;
use filemar_core::i18n::t;
use gpui::{BorrowAppContext as _, Context};

impl Root {
    /// What follows the table's commands in `menu`.
    pub(super) fn menu_extras(&self, menu: Menu, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let level = self.level_offers(cx);
        let mut out = match menu {
            Menu::Shell => self.shell_lists(cx),
            Menu::File => {
                // In a plugin's container: the node types that can be created there.
                let entries = self.new_node_entries(&cx.entity(), cx);
                match entries.is_empty() {
                    true => Vec::new(),
                    false => vec![MenuEntry::Separator, MenuEntry::Submenu { label: t("New").into(), entries }],
                }
            }
            Menu::Tools => self.custom_entries(level.is_none(), cx),
            // The plugins' views that go with the list, after filemar's; in a level no plugin toolbars.
            Menu::View => {
                let mut out = self.view_surface_entries(cx);
                if !out.is_empty() {
                    out.insert(0, MenuEntry::Separator);
                }
                if level.is_none() {
                    out.extend(
                        super::plugin_ui::toolbars_menu(cx).map(|e| [MenuEntry::Separator, e]).into_iter().flatten(),
                    );
                }
                out
            }
            _ => Vec::new(),
        };
        let plugin_entries = super::plugin_glue::menu_bar_entries(&cx.weak_entity(), menu, level.as_ref(), cx);
        if !plugin_entries.is_empty() {
            out.push(MenuEntry::Separator);
            out.extend(plugin_entries);
        }
        out
    }

    fn shell_lists(&self, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let shared = Shared::get(cx);
        let Some(shells) = shared.shells.get().filter(|s| !s.is_empty()).cloned() else { return Vec::new() };
        let default =
            filemar_core::terminal::shell::find(&shells, &shared.settings.default_shell).map(|s| s.id.clone());
        let entity = cx.entity();
        let list = |as_tab: bool| -> Vec<MenuEntry> {
            shells
                .iter()
                .map(|shell| {
                    let (entity, id) = (entity.clone(), shell.id.clone());
                    MenuEntry::item(shell.name.clone(), move |window, cx| {
                        entity.update(cx, |root, cx| root.open_shell(Some(&id), as_tab, window, cx));
                    })
                })
                .collect()
        };
        let defaults = shells
            .iter()
            .map(|shell| {
                let id = shell.id.clone();
                MenuEntry::item(shell.name.clone(), move |_, cx| {
                    cx.update_global::<Shared, _>(|s, _| {
                        s.settings.default_shell = id.clone();
                        s.save_settings();
                    });
                })
                .checked(default.as_deref() == Some(shell.id.as_str()))
            })
            .collect();
        vec![
            MenuEntry::Separator,
            MenuEntry::Submenu { label: t("Open shell").into(), entries: list(false) },
            MenuEntry::Submenu { label: t("Open shell as tab").into(), entries: list(true) },
            MenuEntry::Submenu { label: t("Default shell").into(), entries: defaults },
        ]
    }

    /// Tools ▸ Plugins and the custom commands (`custom`: not in a plugin's level, whose nodes no program opens).
    fn custom_entries(&self, custom: bool, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let plugins = super::plugin_glue::tools_menu(&cx.weak_entity(), cx);
        let commands = Shared::get(cx).settings.custom_commands.clone();
        if !custom || commands.iter().all(|c| c.program.trim().is_empty()) {
            return plugins.map(|p| vec![MenuEntry::Separator, p]).unwrap_or_default();
        }
        let entity = cx.entity();
        let mut out = vec![MenuEntry::Separator];
        out.extend(plugins);
        for (i, command) in commands.iter().enumerate().filter(|(_, c)| !c.program.trim().is_empty()) {
            let enabled = self.custom_applies(command, cx);
            let entity = entity.clone();
            out.push(
                MenuEntry::item(command.name.clone(), move |_, cx| {
                    entity.update(cx, |root, cx| root.run_custom_command(i, cx));
                })
                .enabled(enabled),
            );
        }
        out
    }
}
