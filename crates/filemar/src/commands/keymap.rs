//! The shortcuts in effect: the table's defaults with the user's changes from the settings applied. One keymap for
//! the whole process, the [`Keymap`] GPUI global, set at the start before any window exists.

use super::cmd::Cmd;
use super::command::{Command, CommandIx};
use filemar_core::keys::KeyboardShortcut;
use filemar_core::shortcuts::{Binding, Shortcuts};
use filemar_ui_base::keys::keyboard;
use gpui::{App, Global};
use std::collections::HashMap;

/// The shortcuts in effect both ways: per entry of the command table (in its order) and the commands per shortcut
/// (in table order). Built from the defaults, rebuilt by [`apply`] when the user's shortcuts change.
struct Table {
    by_command: Vec<Option<KeyboardShortcut>>,
    by_shortcut: HashMap<KeyboardShortcut, Vec<CommandIx>>,
    /// The user's shortcuts this table was built from.
    overrides: Shortcuts,
}

impl Table {
    fn build(overrides: &Shortcuts) -> Self {
        let by_command: Vec<Option<KeyboardShortcut>> = CommandIx::all()
            .map(|i| {
                let command = i.command();
                match command.id.command_id().and_then(|id| overrides.get(&id)) {
                    Some(binding) => binding.shortcut(),
                    None => command.default_shortcut,
                }
            })
            .collect();
        let mut by_shortcut: HashMap<KeyboardShortcut, Vec<CommandIx>> = HashMap::new();
        for i in CommandIx::all() {
            if let Some(s) = by_command[i.get()]
                && i.command().ready
            {
                by_shortcut.entry(s).or_default().push(i);
            }
        }
        Table { by_command, by_shortcut, overrides: overrides.clone() }
    }
}

/// The keymap of the process.
pub(crate) struct Keymap(Table);

impl Global for Keymap {}

impl Keymap {
    /// The keymap of the defaults with the user's `overrides` applied.
    pub(crate) fn new(overrides: &Shortcuts) -> Self {
        Keymap(Table::build(overrides))
    }
}

fn table(cx: &App) -> &Table {
    &cx.global::<Keymap>().0
}

/// Builds the keymap from the defaults and the user's `overrides`; nothing to do when they did not change.
pub(crate) fn apply(overrides: &Shortcuts, cx: &mut App) {
    if table(cx).overrides == *overrides {
        return;
    }
    cx.set_global(Keymap::new(overrides));
}

/// The binding that gives `cmd` `shortcut`, `None` when that is its default (the settings keep no entry then).
pub(crate) fn binding(cmd: Cmd, shortcut: Option<KeyboardShortcut>) -> Option<Binding> {
    (shortcut != Command::get(cmd).default_shortcut).then(|| Binding::of(shortcut))
}

/// The shortcut of `cmd` in effect.
pub(crate) fn shortcut(cmd: Cmd, cx: &App) -> Option<KeyboardShortcut> {
    CommandIx::of(cmd).and_then(|i| table(cx).by_command[i.get()])
}

/// Whether `cmd` keeps its default shortcut (its second shortcuts apply only then).
pub(crate) fn keeps_default(cmd: Cmd, cx: &App) -> bool {
    shortcut(cmd, cx) == Command::get(cmd).default_shortcut
}

/// The ready commands using `shortcut`, in table order.
fn with_using<R>(
    shortcut: KeyboardShortcut,
    cx: &App,
    f: impl FnOnce(&mut dyn Iterator<Item = &'static Command>) -> R,
) -> R {
    let table = table(cx);
    let found = table.by_shortcut.get(&shortcut).map_or(&[][..], Vec::as_slice);
    f(&mut found.iter().map(|i| i.command()).filter(|c| c.shown()))
}

/// The ready command `shortcut` runs (the first in table order, should two share it).
pub(crate) fn command_for(shortcut: KeyboardShortcut, cx: &App) -> Option<&'static Command> {
    with_using(shortcut, cx, |using| using.next())
}

/// A ready command other than `cmd` using `shortcut`: the one a new shortcut of `cmd` would collide with.
pub(crate) fn rival(cmd: Cmd, shortcut: KeyboardShortcut, cx: &App) -> Option<&'static Command> {
    with_using(shortcut, cx, |mut using| Iterator::find(&mut using, |c| c.id != cmd))
}

/// The shortcut of `cmd` when pressing it runs `cmd`: what menus and tooltips show.
pub(crate) fn applying(cmd: Cmd, cx: &App) -> Option<KeyboardShortcut> {
    shortcut(cmd, cx).filter(|&s| command_for(s, cx).is_some_and(|c| c.id == cmd))
}

/// The shortcut in effect for `cmd`, as the user reads it.
pub(crate) fn shortcut_label(cmd: Cmd, cx: &App) -> Option<String> {
    applying(cmd, cx).map(|shortcut| shortcut.label(keyboard()))
}
