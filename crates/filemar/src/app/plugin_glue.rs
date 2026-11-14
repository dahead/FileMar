//! The plugins in a window: running a plugin command on the list's folder and selection (or on a navigation pane
//! entry), its entries in the context menus and in Tools → Plugins, its shortcuts, and the question after a plugin
//! was turned off because it crashed or hung the plugin host.

use super::Root;
use crate::dialogs::confirm::Confirm;
use crate::plugins::registry::{MenuTarget, PluginCommand};
use crate::shared::Shared;
use crate::widgets::menu::MenuEntry;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_plugin_host::client::{Invocation, LossCause};
use gpui::{AppContext as _, Context, WeakEntity, Window};
use std::path::{Path, PathBuf};

/// What a plugin command runs on, when not on the active list.
#[derive(Clone)]
pub struct Target {
    pub folder: PathBuf,
    pub selection: Vec<PathBuf>,
}

impl Root {
    /// Runs plugin command `key` on `target`, or on the active list's folder, selection and focused item.
    pub fn run_plugin_command(&mut self, key: &str, target: Option<Target>, cx: &mut Context<Self>) {
        let invocation = match target {
            Some(target) => Invocation {
                command: String::new(),
                folder: lossy(&target.folder),
                focused: target.selection.first().map(|p| lossy(p)),
                selection: target.selection.iter().map(|p| lossy(p)).collect(),
            },
            None => self.list_invocation(cx),
        };
        let window = self.id.clone();
        let ran = Shared::get(cx).plugins.invoke(key, &window, invocation);
        if !ran {
            self.show_message(t("This plugin command is no longer available.").to_owned(), true, cx);
        }
    }

    fn list_invocation(&self, cx: &gpui::App) -> Invocation {
        let Some(list) = self.active_list() else { return Invocation::default() };
        let list = list.read(cx);
        Invocation {
            command: String::new(),
            folder: lossy(list.folder()),
            selection: list.selected_paths().iter().map(|p| lossy(p)).collect(),
            focused: list.focused_path().map(|p| lossy(&p)),
        }
    }

    /// The folders of this window's lists that plugins get events about, each once.
    pub fn plugin_folders(&self, cx: &gpui::App) -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> = Vec::new();
        for list in self.all_lists() {
            if let Some(folder) = list.read(cx).plugin_folder()
                && !folders.iter().any(|f| f == folder)
            {
                folders.push(folder.to_path_buf());
            }
        }
        folders
    }

    /// The plugin command whose shortcut `keys` is, if no built-in command has them.
    pub(super) fn plugin_shortcut(keys: crate::commands::key::KeyboardShortcut, cx: &gpui::App) -> Option<String> {
        let shared = Shared::get(cx);
        let command = shared.plugins.contributions.command_for(keys, &shared.settings.shortcuts)?;
        Some(command.key.clone())
    }

    /// Plugin `id` was turned off: after a crash it says so and lets the user turn it on again; one the user gave
    /// up on (it did not respond) is only named in the status bar.
    pub fn plugin_disabled(
        &mut self,
        id: String,
        name: String,
        cause: LossCause,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = match cause {
            LossCause::Crash => {
                tf!("“{}” crashed and was turned off. filemar and the other plugins keep running.", name)
            }
            LossCause::Hang => {
                tf!("“{}” stopped responding and was turned off. filemar and the other plugins keep running.", name)
            }
        };
        if self.has_dialog() || cause == LossCause::Hang {
            self.show_message(text, true, cx);
            return;
        }
        let title = t("A plugin was turned off");
        let buttons = vec![t("Keep it off").into(), t("Turn it on again").into()];
        let confirm = cx.new(|cx| Confirm::new(title, text, buttons, cx).cancel_with(0));
        self.open_confirm(
            confirm,
            move |_, answer, _, cx| {
                if answer == 1 {
                    crate::plugins::pump::turn_on(&id, cx);
                }
            },
            window,
            cx,
        );
    }
}

/// The plugin entries of a context menu opened on `target` in `root`'s window, in the plugins' submenus; `on` is
/// what they run on (`None`: the active list).
pub(super) fn menu_entries(
    root: &WeakEntity<Root>,
    target: MenuTarget<'_>,
    on: Option<Target>,
    cx: &gpui::App,
) -> Vec<MenuEntry> {
    let shared = Shared::get(cx);
    let placed = placed(target, on, root, cx);
    super::plugin_menus::nest(&shared.plugins.ui, placed)
}

/// The entries of the drop-down of `plugin`'s button whose menu is `menu`, run on the active list.
pub(super) fn dropdown_entries(root: &WeakEntity<Root>, plugin: &str, menu: &str, cx: &gpui::App) -> Vec<MenuEntry> {
    let placed = placed(MenuTarget::Dropdown(plugin), None, root, cx);
    super::plugin_menus::dropdown(&Shared::get(cx).plugins.ui, menu, placed)
}

/// The plugin entries that belong in the menu of `target`, each with the menu its plugin shows it in.
fn placed(
    target: MenuTarget<'_>,
    on: Option<Target>,
    root: &WeakEntity<Root>,
    cx: &gpui::App,
) -> Vec<super::plugin_menus::Placed> {
    let shared = Shared::get(cx);
    let hits = shared.plugins.contributions.menu_hits(target);
    hits.into_iter()
        .map(|hit| super::plugin_menus::Placed {
            plugin: hit.command.plugin.clone(),
            parent: hit.parent.to_owned(),
            entry: command_entry(hit.command, &shared.settings.shortcuts, root, on.clone(), cx),
        })
        .collect()
}

/// Tools → Plugins: every plugin command, in a submenu per plugin when there are several plugins.
pub(super) fn tools_menu(root: &WeakEntity<Root>, cx: &gpui::App) -> Option<MenuEntry> {
    let shared = Shared::get(cx);
    let commands = shared.plugins.contributions.commands();
    if commands.is_empty() {
        return None;
    }
    let entry = |c: &PluginCommand| command_entry(c, &shared.settings.shortcuts, root, None, cx);
    let mut plugins: Vec<&str> = Vec::new();
    for c in commands {
        if !plugins.contains(&c.plugin.as_str()) {
            plugins.push(&c.plugin);
        }
    }
    let entries = match plugins[..] {
        [_] => commands.iter().map(entry).collect(),
        _ => plugins
            .iter()
            .map(|id| MenuEntry::Submenu {
                label: shared.plugins.name(id).into(),
                entries: commands.iter().filter(|c| c.plugin == *id).map(entry).collect(),
            })
            .collect(),
    };
    Some(MenuEntry::Submenu { label: t("Plugins").into(), entries })
}

/// The plugins' entries of menu bar menu `menu`, in their submenus: in a level of a plugin's root (`level`) the
/// entries its profile names, elsewhere those no profile names.
pub(super) fn menu_bar_entries(
    root: &WeakEntity<Root>,
    menu: crate::commands::Menu,
    level: Option<&crate::plugins::vfs::offers::Offered>,
    cx: &gpui::App,
) -> Vec<MenuEntry> {
    use crate::commands::Menu;
    use filemar_plugin_api::abi::*;
    let flag = match menu {
        Menu::File => MENUBAR_FILE,
        Menu::Edit => MENUBAR_EDIT,
        Menu::View => MENUBAR_VIEW,
        Menu::Go => MENUBAR_GO,
        Menu::Tabs => MENUBAR_TABS,
        Menu::Favorites => MENUBAR_FAVORITES,
        Menu::Tools => MENUBAR_TOOLS,
        Menu::Help => MENUBAR_HELP,
        Menu::Shell => return Vec::new(),
    };
    let shared = Shared::get(cx);
    let plugins = &shared.plugins;
    let here = |item: &&crate::plugins::ui::PluginMenuBarItem| match level {
        Some(o) => item.plugin == o.plugin && o.profile.offers.menu_bar_items.contains(&item.id),
        None => !crate::plugins::vfs::profiles::names(&item.plugin, &item.id, |o| &o.menu_bar_items),
    };
    let placed = plugins
        .ui
        .menu_items(flag)
        .filter(here)
        .filter_map(|item| Some((item, plugins.contributions.command(&item.command)?)))
        .map(|(item, c)| super::plugin_menus::Placed {
            plugin: item.plugin.clone(),
            parent: item.parent.clone(),
            entry: command_entry(c, &shared.settings.shortcuts, root, None, cx),
        })
        .collect();
    super::plugin_menus::nest(&plugins.ui, placed)
}

/// A menu entry that runs a plugin command (description as tooltip, shortcut in effect).
fn command_entry(
    command: &PluginCommand,
    overrides: &std::collections::BTreeMap<String, String>,
    root: &WeakEntity<Root>,
    on: Option<Target>,
    cx: &gpui::App,
) -> MenuEntry {
    let shortcut = Shared::get(cx).plugins.contributions.shortcut(command, overrides);
    let (root, key) = (root.clone(), command.key.clone());
    let mut entry = MenuEntry::item(command.title.clone(), move |_, cx| {
        let _ = root.update(cx, |root, cx| root.run_plugin_command(&key, on.clone(), cx));
    })
    .shortcut(shortcut.map(crate::commands::keymap::label));
    if !command.description.is_empty() {
        entry = entry.tooltip(command.description.clone());
    }
    entry
}

/// The `DRIVE_*` flag of the drives `selected` in This PC when they are all of one kind, else 0.
pub(super) fn drives_flag(selected: &[(PathBuf, bool)], cx: &gpui::App) -> u32 {
    let shared = Shared::get(cx);
    let mut flags =
        selected.iter().map(|(path, _)| shared.drive_kind(path).map_or(0, crate::plugins::view::drive_flag));
    let first = flags.next().unwrap_or(0);
    if flags.all(|f| f == first) { first } else { 0 }
}

fn lossy(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
