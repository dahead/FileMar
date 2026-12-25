//! One entry of the command table ([`Command`]): label, shortcut, menu position and the columns that say who runs it
//! ([`Owner`]), what it works on ([`Scope`]) and what kind it is ([`Kind`]: a setting's toggle is flipped and checked
//! by the window itself, never by its owner) and the icon a command bar button of it shows. The table's entries are written with [`command`] and the [`Draft`]
//! steps, so none lacks an owner or a scope.

use super::cmd::{Cmd, Menu};
use super::owner::Owner;
use super::scope::Scope;
use super::submenu::Submenu;
use super::table::COMMANDS;
use crate::toolbar::Glyph;
use filemar_core::keys::{Keyboard, KeyboardShortcut};
use filemar_core::settings::Settings;
use filemar_i18n::tr_mark;
use filemar_platform::{MenuBarPlace, TrashName};
use filemar_ui_base::keys::keyboard;
use filemar_view::view_submenu::SubmenuPart;
use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};

#[derive(Clone, Copy)]
pub(crate) struct Command {
    pub(crate) id: Cmd,
    /// Label as a message id (translated by [`Command::text`]).
    pub(crate) label: &'static str,
    /// Shortcut unless the user changed it (`commands::keymap`). The entries write down the one of Linux and Windows;
    /// [`Command::on_keyboard`] puts this system's in its place.
    pub(crate) default_shortcut: Option<KeyboardShortcut>,
    /// The Mac's own shortcut, where it is not the usual one with Cmd for Ctrl.
    mac_shortcut: Option<KeyboardShortcut>,
    pub(crate) menu: Menu,
    /// Commands of one group stand together; a separator divides groups. Only the menu's layout.
    pub(crate) group: u8,
    /// Shown in this submenu of [`Self::menu`] instead of directly in it.
    pub(crate) submenu: Option<Submenu>,
    /// Commands of one part of a submenu stand together; a separator divides its parts. Only the submenu's layout.
    pub(crate) part: SubmenuPart,
    /// Implemented. Commands of later phases are registered (ids, shortcuts reserved) but hidden until then.
    pub(crate) ready: bool,
    /// The part of the window that runs it and answers its state.
    pub(crate) owner: Owner,
    /// What it works on.
    pub(crate) scope: Scope,
    /// An action of its owner or a setting's toggle.
    pub(crate) kind: Kind,
    /// The icon of a command bar button that runs it; a command without one shows its label there.
    pub(crate) glyph: Option<Glyph>,
}

/// What running a command does.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// Its owner runs it and answers its state.
    Action,
    /// Flips a boolean setting; the window runs it and shows the setting as its check mark (the owner still answers
    /// whether it can run now).
    Toggle(Toggle),
}

/// A boolean setting a command flips: how to read it and how to flip it.
#[derive(Clone, Copy)]
pub(crate) struct Toggle {
    pub(crate) get: fn(&Settings) -> bool,
    pub(crate) flip: fn(&mut Settings),
}

/// An entry of the table until it names its owner ([`Draft::by`]) and its scope ([`Owned::on`]).
pub(super) struct Draft(Command);

impl Draft {
    /// The entry flips the boolean setting `toggle` names (the window runs and checks it, [`Kind::Toggle`]).
    pub(super) const fn toggles(mut self, toggle: Toggle) -> Self {
        self.0.kind = Kind::Toggle(toggle);
        self
    }

    /// The entry with a shortcut of its own on a Mac.
    pub(super) const fn mac(mut self, shortcut: KeyboardShortcut) -> Self {
        self.0.mac_shortcut = Some(shortcut);
        self
    }

    /// The entry with `glyph` as the icon of its command bar button.
    pub(super) const fn glyph(mut self, glyph: Glyph) -> Self {
        self.0.glyph = Some(glyph);
        self
    }

    /// The entry in part `part` of its submenu (a separator divides the parts).
    pub(super) const fn part(mut self, part: SubmenuPart) -> Self {
        self.0.part = part;
        self
    }

    /// The entry, run and answered by the part `owner` names.
    pub(super) const fn by(mut self, owner: Owner) -> Owned {
        self.0.owner = owner;
        Owned(self.0)
    }
}

/// An entry of the table with its owner, until it names its scope.
pub(super) struct Owned(Command);

impl Owned {
    /// The entry, working on what `scope` names.
    pub(super) const fn on(mut self, scope: Scope) -> Command {
        self.0.scope = scope;
        self.0
    }
}

/// An entry; [`Draft::by`] and [`Owned::on`] complete it.
pub(super) const fn command(
    id: Cmd,
    menu: Menu,
    group: u8,
    submenu: Option<Submenu>,
    label: &'static str,
    shortcut: Option<KeyboardShortcut>,
    ready: bool,
) -> Draft {
    Draft(Command {
        id,
        label,
        default_shortcut: shortcut,
        mac_shortcut: None,
        menu,
        group,
        submenu,
        part: SubmenuPart::First,
        ready,
        owner: Owner::List,
        scope: Scope::Window,
        kind: Kind::Action,
        glyph: None,
    })
}

/// Position of every command in [`COMMANDS`].
static INDEX: LazyLock<HashMap<Cmd, CommandIx>> =
    LazyLock::new(|| CommandIx::all().map(|i| (i.command().id, i)).collect());

/// A position in [`COMMANDS`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CommandIx(u16);

impl CommandIx {
    /// The position of `cmd`; `None` for a view's command no registered view declares.
    pub(super) fn of(cmd: Cmd) -> Option<CommandIx> {
        INDEX.get(&cmd).copied()
    }

    /// Every position, in table order.
    pub(super) fn all() -> impl Iterator<Item = CommandIx> {
        (0..COMMANDS.len()).map(|i| CommandIx(i as u16))
    }

    pub(super) fn command(self) -> &'static Command {
        &COMMANDS[self.0 as usize]
    }

    /// The position as an index of a list in table order.
    pub(super) fn get(self) -> usize {
        self.0 as usize
    }
}

/// Commands this platform (or this process) cannot run, set once at start.
static UNAVAILABLE: OnceLock<Vec<Cmd>> = OnceLock::new();

/// Hides the commands the platform cannot run (call once at start).
pub(crate) fn set_platform() {
    let platform = filemar_platform::current();
    let mut unavailable = Vec::new();
    let elevation = platform.launcher().elevation();
    if elevation.is_none() {
        unavailable.push(Cmd::RunAsAdmin);
    }
    if !elevation.is_some_and(|elevation| elevation.elevates_windows()) {
        unavailable.extend([Cmd::RestartAsAdmin, Cmd::ShellAsOtherUser]);
    } else if platform.launcher().is_elevated() {
        unavailable.push(Cmd::RestartAsAdmin);
    }
    if platform.capabilities().menu_bar == MenuBarPlace::System {
        unavailable.push(Cmd::AlwaysShowMenuBar);
    }
    if filemar_platform::ui_thread().native_menu().is_none() {
        unavailable.push(Cmd::ShowMoreOptions);
    }
    let _ = UNAVAILABLE.set(unavailable);
}

impl Command {
    /// The command for `id`. The table has an entry for every argument value of the window's commands and for
    /// every command the registered views declare, which are the only view commands made.
    pub(crate) fn get(id: Cmd) -> &'static Command {
        match CommandIx::of(id) {
            Some(i) => i.command(),
            None => panic!("{id:?} has no entry in the command table"),
        }
    }

    /// The label in the UI language (the trash commands use the platform's name of the trash).
    pub(crate) fn text(&self) -> &'static str {
        let trash = filemar_platform::current().capabilities().trash_name;
        filemar_i18n::t(match (self.id, trash) {
            (Cmd::OpenTrash, trash) => trash.label(),
            (Cmd::EmptyTrash, TrashName::RecycleBin) => tr_mark!("cmd.empty_recycle_bin"),
            _ => self.label,
        })
    }

    /// The submenu's name in the UI language.
    pub(crate) fn submenu_text(&self) -> Option<&'static str> {
        self.submenu.map(Submenu::text)
    }

    /// The entry with the default shortcut `keyboard` gives it.
    pub(super) fn on_keyboard(mut self, keyboard: Keyboard) -> Self {
        let usual = self.default_shortcut.map(|pc| keyboard.default_for(pc));
        self.default_shortcut = match keyboard {
            Keyboard::Pc => usual,
            Keyboard::Mac => self.mac_shortcut.or(usual),
        };
        self
    }

    /// Shown in menus, the palette and the shortcut list: implemented, and possible on this platform.
    pub(crate) fn shown(&self) -> bool {
        self.ready && !UNAVAILABLE.get().is_some_and(|u| u.contains(&self.id))
    }

    /// Works on the items the user picked, so its key acts on the navigation pane's row while the pane has the
    /// keyboard and never reaches the list then.
    pub(crate) fn acts_on_items(&self) -> bool {
        self.scope == Scope::Items
    }

    /// The label in the UI language with the shortcut that runs it now: a tooltip ("Copy  Ctrl+C").
    pub(crate) fn tooltip(&self, cx: &gpui::App) -> String {
        self.tooltip_as(self.text(), cx)
    }

    /// `text` with the shortcut that runs this command now: the tooltip of a button that runs it under another
    /// name ("Close  Alt+F4"); `text` alone while it has none.
    pub(crate) fn tooltip_as(&self, text: &str, cx: &gpui::App) -> String {
        match super::keymap::applying(self.id, cx) {
            Some(keys) => format!("{text}  {}", keys.label(keyboard())),
            None => text.to_owned(),
        }
    }
}
