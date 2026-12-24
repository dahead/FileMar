//! The rows of the menu bar's menus as values ([`MenuRow`]): what a row chooses, its name and its shortcut. The menu
//! bar in the window turns them into entries of a popup menu, the system's menu bar into items of its own, so both
//! show the same menus.

use super::found::Found;
use crate::commands::{Cmd, Command, keymap};
use filemar_core::keys::KeyboardShortcut;
use gpui::{App, SharedString};
use gpui_popup_menu::{MenuEntry, Submenu};

/// What a row of the menu bar chooses.
#[derive(Clone, PartialEq)]
pub(super) enum MenuChoice {
    /// A command of the table.
    Command(Cmd),
    /// Something found at runtime.
    Found(Found),
}

/// A row that chooses a `C`.
#[derive(Clone, PartialEq)]
pub(super) struct ChoiceRow<C> {
    pub(super) choice: C,
    pub(super) name: SharedString,
    /// The shortcut that chooses it now.
    pub(super) shortcut: Option<KeyboardShortcut>,
    /// A submenu holding it is checked while this row is: so the menu tells where the view shown is.
    marks_submenu: bool,
}

impl<C> ChoiceRow<C> {
    /// The row choosing `choice` instead.
    pub(super) fn with<D>(self, choice: D) -> ChoiceRow<D> {
        ChoiceRow { choice, name: self.name, shortcut: self.shortcut, marks_submenu: self.marks_submenu }
    }
}

#[derive(Clone, PartialEq)]
pub(super) enum MenuRow<C> {
    Separator,
    Choice(ChoiceRow<C>),
    Submenu { name: SharedString, rows: Vec<MenuRow<C>> },
}

impl<C> MenuRow<C> {
    pub(super) fn choice(choice: C, name: impl Into<SharedString>, shortcut: Option<KeyboardShortcut>) -> Self {
        MenuRow::Choice(ChoiceRow { choice, name: name.into(), shortcut, marks_submenu: false })
    }

    pub(super) fn submenu(name: impl Into<SharedString>, rows: Vec<MenuRow<C>>) -> Self {
        MenuRow::Submenu { name: name.into(), rows }
    }

    /// The row under another name (a separator has none).
    pub(super) fn named(mut self, text: &'static str) -> Self {
        match &mut self {
            MenuRow::Separator => {}
            MenuRow::Choice(ChoiceRow { name, .. }) | MenuRow::Submenu { name, .. } => *name = text.into(),
        }
        self
    }

    /// The row with its choices made `D`s by `f`.
    pub(super) fn map<D>(self, f: &impl Fn(C) -> D) -> MenuRow<D> {
        match self {
            MenuRow::Separator => MenuRow::Separator,
            MenuRow::Choice(ChoiceRow { choice, name, shortcut, marks_submenu }) => {
                MenuRow::Choice(ChoiceRow { choice: f(choice), name, shortcut, marks_submenu })
            }
            MenuRow::Submenu { name, rows } => {
                MenuRow::Submenu { name, rows: rows.into_iter().map(|row| row.map(f)).collect() }
            }
        }
    }

    /// The row as an entry of a popup menu, each choice made by `entry`.
    pub(super) fn entry(self, entry: &impl Fn(ChoiceRow<C>) -> MenuEntry) -> MenuEntry {
        match self {
            MenuRow::Separator => MenuEntry::Separator,
            MenuRow::Choice(row) => entry(row),
            MenuRow::Submenu { name, rows } => {
                let mut current = false;
                let entries = rows
                    .into_iter()
                    .map(|row| {
                        let marks = matches!(&row, MenuRow::Choice(row) if row.marks_submenu);
                        let entry = row.entry(entry);
                        current |= marks && entry.is_checked();
                        entry
                    })
                    .collect();
                Submenu::new(name, entries).checked(current).into()
            }
        }
    }
}

impl MenuRow<MenuChoice> {
    /// The row that runs `command`.
    pub(super) fn command(command: &Command, cx: &App) -> Self {
        MenuRow::Choice(ChoiceRow {
            choice: MenuChoice::Command(command.id),
            name: command.text().into(),
            shortcut: keymap::applying(command.id, cx),
            marks_submenu: matches!(command.id, Cmd::View(_)),
        })
    }
}

impl From<MenuRow<Found>> for MenuRow<MenuChoice> {
    fn from(row: MenuRow<Found>) -> Self {
        row.map(&MenuChoice::Found)
    }
}
