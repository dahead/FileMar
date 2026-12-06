//! Menu entries: items with label, a hint on the right (shortcut or note), check mark, colored dot and tooltip,
//! submenus, headers and separators.

use filemar_core::keys::KeyboardShortcut;
use gpui::{App, Rgba, SharedString, Window};
use std::rc::Rc;

/// What an entry does when chosen.
pub(super) type MenuAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// The right column of a menu row.
#[derive(Clone)]
pub(crate) enum MenuHint {
    /// The keys that run the entry's command, worded when the row is drawn.
    Shortcut(KeyboardShortcut),
    /// What the entry leads to or names, already worded: a folder's address, a window's title.
    Note(SharedString),
}

impl MenuHint {
    /// The text in the row.
    pub(super) fn text(&self) -> SharedString {
        match self {
            MenuHint::Shortcut(shortcut) => shortcut.label().into(),
            MenuHint::Note(text) => text.clone(),
        }
    }
}

pub(crate) enum MenuEntry {
    Item {
        label: SharedString,
        hint: Option<MenuHint>,
        /// `Some` shows a check mark column (toggles, radio choices).
        checked: Option<bool>,
        /// Neither on nor off: true for some of the selected items only (a dash instead of the check mark).
        partial: bool,
        enabled: bool,
        /// A line that only informs ("No subfolders"): never choosable, kept by [`prune`].
        note: bool,
        action: MenuAction,
        /// A colored dot before the label (group and folder colors).
        dot: Option<Rgba>,
        /// Middle click (the "List all tabs" menu closes a tab with it).
        middle: Option<MenuAction>,
        /// The default action (what a double click does), in bold like Explorer's.
        bold: bool,
        /// Shown on hover (the tab list shows each tab's folder).
        tooltip: Option<SharedString>,
        /// Starts one step in, below a [`MenuEntry::Header`] (the tabs of a group).
        indent: bool,
        /// The current one of a list (the active tab): an accent bar at its left edge and bold text.
        current: bool,
    },
    /// A title over the entries that follow, not choosable; `color` shows it as a colored chip (tab groups).
    Header {
        label: SharedString,
        color: Option<Rgba>,
    },
    Submenu {
        label: SharedString,
        entries: Vec<MenuEntry>,
        /// A check mark: the submenu holds the current choice (the view shown).
        checked: bool,
    },
    Separator,
}

impl MenuEntry {
    pub(crate) fn item(label: impl Into<SharedString>, action: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        let action: MenuAction = Rc::new(action);
        MenuEntry::Item {
            label: label.into(),
            hint: None,
            checked: None,
            partial: false,
            enabled: true,
            note: false,
            action,
            dot: None,
            middle: None,
            bold: false,
            tooltip: None,
            indent: false,
            current: false,
        }
    }

    pub(crate) fn submenu(label: impl Into<SharedString>, entries: Vec<MenuEntry>) -> Self {
        MenuEntry::Submenu { label: label.into(), entries, checked: false }
    }

    /// Whether the entry shows a check mark.
    pub(crate) fn is_checked(&self) -> bool {
        matches!(self, MenuEntry::Item { checked: Some(true), .. } | MenuEntry::Submenu { checked: true, .. })
    }

    /// A line that only informs ("No subfolders", "Reading subfolders…"), shown grayed and never hidden by [`prune`].
    pub(crate) fn note(label: impl Into<SharedString>) -> Self {
        let mut entry = MenuEntry::item(label, |_, _| {});
        if let MenuEntry::Item { enabled, note, .. } = &mut entry {
            *enabled = false;
            *note = true;
        }
        entry
    }

    /// Indents the entry one step (below a header).
    pub(crate) fn indented(mut self) -> Self {
        if let MenuEntry::Item { indent, .. } = &mut self {
            *indent = true;
        }
        self
    }

    /// Marks the entry as the current one of a list (accent bar, bold text) instead of a check mark.
    pub(crate) fn current(mut self, on: bool) -> Self {
        if let MenuEntry::Item { current, .. } = &mut self {
            *current = on;
        }
        self
    }

    /// A tooltip shown on hover.
    pub(crate) fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        if let MenuEntry::Item { tooltip, .. } = &mut self {
            *tooltip = Some(text.into());
        }
        self
    }

    /// Shows the entry in bold (the default action).
    pub(crate) fn bold(mut self) -> Self {
        if let MenuEntry::Item { bold, .. } = &mut self {
            *bold = true;
        }
        self
    }

    /// Shows a dot in `color` before the label.
    pub(crate) fn dot(mut self, color: Rgba) -> Self {
        if let MenuEntry::Item { dot, .. } = &mut self {
            *dot = Some(color);
        }
        self
    }

    /// What a middle click on the entry does (the menu closes).
    pub(crate) fn on_middle(mut self, action: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        if let MenuEntry::Item { middle, .. } = &mut self {
            *middle = Some(Rc::new(action));
        }
        self
    }

    /// Shows `shortcut` on the right: the keys that run what the entry does.
    pub(crate) fn shortcut(mut self, shortcut: Option<KeyboardShortcut>) -> Self {
        if let MenuEntry::Item { hint, .. } = &mut self {
            *hint = shortcut.map(MenuHint::Shortcut);
        }
        self
    }

    /// Shows `text` on the right: what the entry leads to or names (a folder's address, a window's title).
    pub(crate) fn detail(mut self, text: impl Into<SharedString>) -> Self {
        if let MenuEntry::Item { hint, .. } = &mut self {
            *hint = Some(MenuHint::Note(text.into()));
        }
        self
    }

    pub(crate) fn checked(mut self, on: bool) -> Self {
        match &mut self {
            MenuEntry::Item { checked, .. } => *checked = Some(on),
            MenuEntry::Submenu { checked, .. } => *checked = on,
            MenuEntry::Header { .. } | MenuEntry::Separator => {}
        }
        self
    }

    /// Shows a dash in the check mark column: on for some of the items it concerns only.
    pub(crate) fn partly_checked(mut self) -> Self {
        if let MenuEntry::Item { checked, partial, .. } = &mut self {
            *checked = Some(false);
            *partial = true;
        }
        self
    }

    pub(crate) fn enabled(mut self, on: bool) -> Self {
        if let MenuEntry::Item { enabled, .. } = &mut self {
            *enabled = on;
        }
        self
    }

    pub(super) fn selectable(&self) -> bool {
        match self {
            MenuEntry::Item { enabled, .. } => *enabled,
            MenuEntry::Submenu { .. } => true,
            MenuEntry::Separator | MenuEntry::Header { .. } => false,
        }
    }
}

/// The entries without what cannot be chosen now, so menus stay short: disabled items (notes stay), submenus with
/// nothing left to choose or read, headers with nothing under them, and separators at either end or next to each other.
pub(crate) fn prune(entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    let mut out: Vec<MenuEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        let entry = match entry {
            MenuEntry::Item { enabled: false, note: false, .. } => continue,
            MenuEntry::Submenu { label, entries, checked } => {
                // What is left is enabled, a note or a kept submenu: a note alone still says why nothing is there.
                let entries = prune(entries);
                if entries.iter().all(|e| matches!(e, MenuEntry::Separator | MenuEntry::Header { .. })) {
                    continue;
                }
                MenuEntry::Submenu { label, entries, checked }
            }
            other => other,
        };
        let divider = matches!(entry, MenuEntry::Separator | MenuEntry::Header { .. });
        if divider && matches!(out.last(), Some(MenuEntry::Header { .. })) {
            out.pop();
        }
        if matches!(entry, MenuEntry::Separator) && out.last().is_none_or(|e| matches!(e, MenuEntry::Separator)) {
            continue;
        }
        out.push(entry);
    }
    while matches!(out.last(), Some(MenuEntry::Separator | MenuEntry::Header { .. })) {
        out.pop();
    }
    out
}

/// A copy of an entry that shares its action.
pub(super) fn shallow_copy(e: &MenuEntry) -> MenuEntry {
    match e {
        MenuEntry::Item {
            label,
            hint,
            checked,
            partial,
            enabled,
            note,
            action,
            dot,
            middle,
            bold,
            tooltip,
            indent,
            current,
        } => MenuEntry::Item {
            label: label.clone(),
            hint: hint.clone(),
            checked: *checked,
            partial: *partial,
            enabled: *enabled,
            note: *note,
            action: action.clone(),
            dot: *dot,
            middle: middle.clone(),
            bold: *bold,
            tooltip: tooltip.clone(),
            indent: *indent,
            current: *current,
        },
        MenuEntry::Header { label, color } => MenuEntry::Header { label: label.clone(), color: *color },
        MenuEntry::Submenu { label, entries, checked } => MenuEntry::Submenu {
            label: label.clone(),
            entries: entries.iter().map(shallow_copy).collect(),
            checked: *checked,
        },
        MenuEntry::Separator => MenuEntry::Separator,
    }
}
