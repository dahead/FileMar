//! What a menu offers besides the commands of the table because it is found at runtime ([`Found`]): the detected
//! shells, the user's tags, saved searches and custom commands. Each knows what choosing it does and how its entry
//! looks now; the menus' rows naming them are built where their things live.

use super::Root;
use super::menu_row::ChoiceRow;
use super::part::WinRead;
use super::terminal_actions::ShellTarget;
use super::{item_actions, saved_searches, tagging, workspace};
use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use crate::list::TagCheck;
use filemar_core::custom_commands::CustomCommandId;
use filemar_core::folder_colors::Rgb;
use filemar_core::launch::ShellId;
use filemar_fs::path::{Place, SearchView};
use filemar_fs::search::SavedSearchId;
use filemar_fs::tags::TagId;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::keys::AsKeystroke;
use gpui::{App, Context, Entity, Window};
use gpui_popup_menu::{MenuEntry, MenuItem};

#[derive(Clone, PartialEq)]
pub(super) enum Found {
    /// A new shell of this kind.
    NewShell {
        shell: ShellId,
        target: ShellTarget,
    },
    /// The shell "New shell" starts.
    DefaultShell(ShellId),
    /// Puts the tag on the selection, or takes it off when every selected item carries it.
    Tag(TagId),
    SavedSearch(SavedSearchId),
    CustomCommand(CustomCommandId),
}

/// The mark of an entry.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    /// An action, which has none.
    None,
    Off,
    On,
    /// True for some of the selected items only.
    Partial,
}

impl Mark {
    /// The mark of a toggle or choice that is `on`.
    pub(super) fn of(on: bool) -> Mark {
        if on { Mark::On } else { Mark::Off }
    }

    fn put_on(self, entry: MenuItem) -> MenuItem {
        match self {
            Mark::None => entry,
            Mark::Off => entry.checked(false),
            Mark::On => entry.checked(true),
            Mark::Partial => entry.partly_checked(),
        }
    }
}

/// How an entry looks now.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct ChoiceState {
    pub(super) enabled: bool,
    pub(super) mark: Mark,
}

impl Found {
    /// Does what the entry says, in window `root`.
    pub(super) fn choose(&self, root: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
        match self {
            Found::NewShell { shell, target } => {
                root.with_part(workspace::at, window, cx, |w, wcx| w.shells().open_shell(Some(shell), *target, wcx))
            }
            Found::DefaultShell(shell) => {
                SettingsStore::change(cx, |s| s.terminal.default_shell = Some(shell.clone()));
            }
            Found::Tag(tag) => {
                root.with_part(item_actions::at, window, cx, |_, wcx| tagging::toggle_tag(tag, wcx));
            }
            Found::SavedSearch(id) => {
                let place = Place::SavedSearch(SearchView::of(*id));
                root.with_part(workspace::at, window, cx, |w, wcx| w.go(place, wcx));
            }
            Found::CustomCommand(id) => {
                root.with_part(item_actions::at, window, cx, |_, wcx| item_actions::run_custom_command(*id, wcx));
            }
        }
    }

    /// How its entry looks in the window `read` reads.
    pub(super) fn state(&self, read: WinRead<'_>, cx: &App) -> ChoiceState {
        let settings = SettingsStore::read(cx);
        match self {
            Found::NewShell { .. } => ChoiceState { enabled: true, mark: Mark::None },
            Found::DefaultShell(shell) => {
                let shells = Discovery::get(cx).shell_list(&settings.terminal.custom_shells).unwrap_or_default();
                let default = filemar_core::launch::find_shell(&shells, settings.terminal.default_shell.as_ref());
                ChoiceState { enabled: true, mark: Mark::of(default.is_some_and(|s| s.id == *shell)) }
            }
            Found::Tag(tag) => {
                let Some(list) = read.active_list() else {
                    return ChoiceState { enabled: false, mark: Mark::Off };
                };
                let list = list.read(cx);
                let selection = list.selection_tags();
                let mark = match selection.check(settings.list.tags.as_ref().and_then(|tags| tags.bit(tag))) {
                    TagCheck::None => Mark::Off,
                    TagCheck::All => Mark::On,
                    TagCheck::Some => Mark::Partial,
                };
                ChoiceState { enabled: list.tags_writable() && !selection.is_empty(), mark }
            }
            Found::SavedSearch(id) => {
                ChoiceState { enabled: true, mark: Mark::of(saved_searches::shown_id(read) == Some(*id)) }
            }
            Found::CustomCommand(id) => {
                let command = settings.tools.custom_commands.iter().find(|c| c.id == *id);
                let enabled = command.is_some_and(|command| item_actions::custom_applies(read, command, cx));
                ChoiceState { enabled, mark: Mark::None }
            }
        }
    }

    /// The color its entry shows as a dot.
    fn color(&self, cx: &App) -> Option<Rgb> {
        match self {
            Found::Tag(tag) => {
                let tags = SettingsStore::read(cx).list.tags.as_ref()?;
                tags.iter().find(|def| def.id() == *tag).map(|def| def.color)
            }
            Found::NewShell { .. } | Found::DefaultShell(_) | Found::SavedSearch(_) | Found::CustomCommand(_) => None,
        }
    }
}

impl ChoiceRow<Found> {
    /// The row as an entry of a popup menu of the window `entity`, which `read` reads.
    pub(super) fn found_entry(self, read: WinRead<'_>, entity: &Entity<Root>, cx: &App) -> MenuEntry {
        let ChoiceRow { choice, name, shortcut, .. } = self;
        let ChoiceState { enabled, mark } = choice.state(read, cx);
        let color = choice.color(cx);
        let entity = entity.clone();
        let entry =
            MenuItem::new(name, move |window, cx| entity.update(cx, |root, cx| choice.choose(root, window, cx)))
                .shortcut(shortcut.map(AsKeystroke::keystroke))
                .enabled(enabled);
        let entry = match color {
            Some(color) => entry.dot(color.to_rgba()),
            None => entry,
        };
        mark.put_on(entry).into()
    }
}
