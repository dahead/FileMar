//! The field's context menu (right click): undo and redo, cut, copy, paste, delete and select all, each the same as
//! its key in the field ([`super::keys`]) and grayed while it would change nothing. The menu draws above dialogs;
//! while it has the keyboard the field does not report losing it, so an address being edited or a name being
//! renamed stays open behind it.

use super::buffer::EditBuffer;
use super::history::Edit;
use super::keys::KeyAction;
use super::options::FieldOptions;
use crate::widgets::menu::MenuEntry;
use filemar_core::keys::{Key, KeyboardShortcut, Modifiers};
use filemar_core::undo::HistoryStep;
use filemar_i18n::{t, tr_mark};

/// What an entry of the field's menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FieldAction {
    History(HistoryStep),
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
}

/// Where the menu's separators fall: the entries of one group stand together.
const GROUPS: [&[FieldAction]; 3] = [
    &[FieldAction::History(HistoryStep::Undo), FieldAction::History(HistoryStep::Redo)],
    &[FieldAction::Cut, FieldAction::Copy, FieldAction::Paste, FieldAction::Delete],
    &[FieldAction::SelectAll],
];

impl FieldAction {
    fn label(self) -> &'static str {
        match self {
            FieldAction::History(HistoryStep::Undo) => tr_mark!("common.undo"),
            FieldAction::History(HistoryStep::Redo) => tr_mark!("cmd.redo"),
            FieldAction::Cut => tr_mark!("cmd.cut"),
            FieldAction::Copy => tr_mark!("common.copy"),
            FieldAction::Paste => tr_mark!("common.paste"),
            FieldAction::Delete => tr_mark!("common.delete"),
            FieldAction::SelectAll => tr_mark!("cmd.select_all"),
        }
    }

    /// The key that does the same in the field.
    fn shortcut(self) -> KeyboardShortcut {
        let ctrl = |key| KeyboardShortcut::new(Modifiers::CTRL, key);
        match self {
            FieldAction::History(HistoryStep::Undo) => ctrl(Key::Z),
            FieldAction::History(HistoryStep::Redo) => ctrl(Key::Y),
            FieldAction::Cut => ctrl(Key::X),
            FieldAction::Copy => ctrl(Key::C),
            FieldAction::Paste => ctrl(Key::V),
            FieldAction::Delete => KeyboardShortcut::new(Modifiers::NONE, Key::Delete),
            FieldAction::SelectAll => ctrl(Key::A),
        }
    }

    /// Whether it would change something now (a password is never copied out).
    fn applies(self, buffer: &EditBuffer, options: FieldOptions) -> bool {
        match self {
            FieldAction::History(step) => buffer.can_undo(step),
            FieldAction::Cut | FieldAction::Copy => buffer.has_selection() && !options.masked,
            FieldAction::Delete => buffer.has_selection(),
            FieldAction::Paste => true,
            FieldAction::SelectAll => buffer.selected() != (0..buffer.text().len()),
        }
    }

    /// What the field does for it: the same as its key.
    pub(super) fn key_action(self, buffer: &EditBuffer) -> KeyAction {
        match self {
            FieldAction::History(step) => KeyAction::History(step),
            FieldAction::Cut => KeyAction::Cut,
            FieldAction::Copy => KeyAction::Copy,
            FieldAction::Paste => KeyAction::Paste,
            // With a selection the caret is one end of it: only the selection goes.
            FieldAction::Delete => KeyAction::Delete { to: buffer.caret(), kind: Edit::Other },
            FieldAction::SelectAll => KeyAction::SelectAll,
        }
    }
}

/// The menu's entries; `run` carries out the chosen action on the field.
pub(super) fn entries(
    buffer: &EditBuffer,
    options: FieldOptions,
    run: impl Fn(FieldAction, &mut gpui::Window, &mut gpui::App) + Clone + 'static,
) -> Vec<MenuEntry> {
    let mut out = Vec::new();
    for (i, group) in GROUPS.iter().enumerate() {
        if i > 0 {
            out.push(MenuEntry::Separator);
        }
        for &action in *group {
            let run = run.clone();
            out.push(
                MenuEntry::item(t(action.label()), move |window, cx| run(action, window, cx))
                    .shortcut(Some(action.shortcut()))
                    .enabled(action.applies(buffer, options)),
            );
        }
    }
    out
}
