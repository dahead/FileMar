//! The field's context menu (right click): undo and redo, cut, copy, paste, delete and select all, each the same as
//! its key in the field ([`super::keys`]) and grayed while it would change nothing. The host shows the menu
//! ([`super::FieldHost::open_menu`]) with the texts it gives ([`FieldTexts`]); while the menu has the keyboard the
//! field does not report losing it, so an edit that ends when the field is left stays open behind it.

use super::buffer::EditBuffer;
use super::history::{Edit, UndoStep};
use super::keys::KeyAction;
use super::options::FieldOptions;
use gpui::{App, Keystroke, SharedString, Window};
use std::rc::Rc;

/// What an entry of the field's menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldAction {
    History(UndoStep),
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
}

/// The menu's texts, in the host's language.
#[derive(Clone, Debug)]
pub struct FieldTexts {
    pub undo: SharedString,
    pub redo: SharedString,
    pub cut: SharedString,
    pub copy: SharedString,
    pub paste: SharedString,
    pub delete: SharedString,
    pub select_all: SharedString,
}

impl Default for FieldTexts {
    fn default() -> Self {
        Self {
            undo: "Undo".into(),
            redo: "Redo".into(),
            cut: "Cut".into(),
            copy: "Copy".into(),
            paste: "Paste".into(),
            delete: "Delete".into(),
            select_all: "Select all".into(),
        }
    }
}

/// Carries out a chosen entry on the field.
pub(crate) type MenuRun = Rc<dyn Fn(&mut Window, &mut App)>;

/// An entry of the menu as the host shows it.
pub enum MenuItem {
    Action {
        label: SharedString,
        /// The key that does the same in the field.
        shortcut: Keystroke,
        /// Grayed while it would change nothing.
        enabled: bool,
        run: MenuRun,
    },
    Separator,
}

/// Where the menu's separators fall: the entries of one group stand together.
const GROUPS: [&[FieldAction]; 3] = [
    &[
        FieldAction::History(UndoStep::Undo),
        FieldAction::History(UndoStep::Redo),
    ],
    &[
        FieldAction::Cut,
        FieldAction::Copy,
        FieldAction::Paste,
        FieldAction::Delete,
    ],
    &[FieldAction::SelectAll],
];

impl FieldAction {
    fn label(self, texts: &FieldTexts) -> SharedString {
        match self {
            FieldAction::History(UndoStep::Undo) => texts.undo.clone(),
            FieldAction::History(UndoStep::Redo) => texts.redo.clone(),
            FieldAction::Cut => texts.cut.clone(),
            FieldAction::Copy => texts.copy.clone(),
            FieldAction::Paste => texts.paste.clone(),
            FieldAction::Delete => texts.delete.clone(),
            FieldAction::SelectAll => texts.select_all.clone(),
        }
    }

    /// The key that does the same in the field.
    fn shortcut(self) -> Keystroke {
        let key = match self {
            FieldAction::History(UndoStep::Undo) => "ctrl-z",
            FieldAction::History(UndoStep::Redo) => "ctrl-y",
            FieldAction::Cut => "ctrl-x",
            FieldAction::Copy => "ctrl-c",
            FieldAction::Paste => "ctrl-v",
            FieldAction::Delete => "delete",
            FieldAction::SelectAll => "ctrl-a",
        };
        Keystroke::parse(key).expect("the field's shortcuts are valid keystrokes")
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
            FieldAction::Delete => KeyAction::Delete {
                to: buffer.caret(),
                kind: Edit::Other,
            },
            FieldAction::SelectAll => KeyAction::SelectAll,
        }
    }
}

/// The menu's entries; `run` carries out the chosen action on the field.
pub(super) fn entries(
    buffer: &EditBuffer,
    options: FieldOptions,
    texts: &FieldTexts,
    run: impl Fn(FieldAction, &mut Window, &mut App) + Clone + 'static,
) -> Vec<MenuItem> {
    let mut out = Vec::new();
    for (i, group) in GROUPS.iter().enumerate() {
        if i > 0 {
            out.push(MenuItem::Separator);
        }
        for &action in *group {
            let run = run.clone();
            out.push(MenuItem::Action {
                label: action.label(texts),
                shortcut: action.shortcut(),
                enabled: action.applies(buffer, options),
                run: Rc::new(move |window, cx| run(action, window, cx)),
            });
        }
    }
    out
}
