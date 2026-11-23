//! Menu entries: items with label, shortcut, check mark, colored dot and tooltip, submenus, headers and separators.

use gpui::{App, Rgba, SharedString, Window};
use std::rc::Rc;

/// What an entry does when chosen.
pub type MenuAction = Rc<dyn Fn(&mut Window, &mut App)>;

pub enum MenuEntry {
    Item {
        label: SharedString,
        shortcut: Option<SharedString>,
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
    pub fn item(label: impl Into<SharedString>, action: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        let action: MenuAction = Rc::new(action);
        MenuEntry::Item {
            label: label.into(),
            shortcut: None,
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

    pub fn submenu(label: impl Into<SharedString>, entries: Vec<MenuEntry>) -> Self {
        MenuEntry::Submenu { label: label.into(), entries, checked: false }
    }

    /// Whether the entry shows a check mark.
    pub fn is_checked(&self) -> bool {
        matches!(self, MenuEntry::Item { checked: Some(true), .. } | MenuEntry::Submenu { checked: true, .. })
    }

    /// A line that only informs ("No subfolders", "Reading subfolders…"), shown grayed and never hidden by [`prune`].
    pub fn note(label: impl Into<SharedString>) -> Self {
        let mut entry = MenuEntry::item(label, |_, _| {});
        if let MenuEntry::Item { enabled, note, .. } = &mut entry {
            *enabled = false;
            *note = true;
        }
        entry
    }

    /// Indents the entry one step (below a header).
    pub fn indented(mut self) -> Self {
        if let MenuEntry::Item { indent, .. } = &mut self {
            *indent = true;
        }
        self
    }

    /// Marks the entry as the current one of a list (accent bar, bold text) instead of a check mark.
    pub fn current(mut self, on: bool) -> Self {
        if let MenuEntry::Item { current, .. } = &mut self {
            *current = on;
        }
        self
    }

    /// A tooltip shown on hover.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        if let MenuEntry::Item { tooltip, .. } = &mut self {
            *tooltip = Some(text.into());
        }
        self
    }

    /// Shows the entry in bold (the default action).
    pub fn bold(mut self) -> Self {
        if let MenuEntry::Item { bold, .. } = &mut self {
            *bold = true;
        }
        self
    }

    /// Shows a dot in `color` before the label.
    pub fn dot(mut self, color: Rgba) -> Self {
        if let MenuEntry::Item { dot, .. } = &mut self {
            *dot = Some(color);
        }
        self
    }

    /// What a middle click on the entry does (the menu closes).
    pub fn on_middle(mut self, action: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        if let MenuEntry::Item { middle, .. } = &mut self {
            *middle = Some(Rc::new(action));
        }
        self
    }

    pub fn shortcut(mut self, text: Option<String>) -> Self {
        if let MenuEntry::Item { shortcut, .. } = &mut self {
            *shortcut = text.map(SharedString::from);
        }
        self
    }

    pub fn checked(mut self, on: bool) -> Self {
        match &mut self {
            MenuEntry::Item { checked, .. } => *checked = Some(on),
            MenuEntry::Submenu { checked, .. } => *checked = on,
            MenuEntry::Header { .. } | MenuEntry::Separator => {}
        }
        self
    }

    /// Shows a dash in the check mark column: on for some of the items it concerns only.
    pub fn partly_checked(mut self) -> Self {
        if let MenuEntry::Item { checked, partial, .. } = &mut self {
            *checked = Some(false);
            *partial = true;
        }
        self
    }

    pub fn enabled(mut self, on: bool) -> Self {
        if let MenuEntry::Item { enabled, .. } = &mut self {
            *enabled = on;
        }
        self
    }

    /// Whether something in it can be clicked: an enabled item, or a submenu holding one (at any depth).
    pub fn clickable(&self) -> bool {
        match self {
            MenuEntry::Item { enabled, .. } => *enabled,
            MenuEntry::Submenu { entries, .. } => entries.iter().any(MenuEntry::clickable),
            MenuEntry::Separator | MenuEntry::Header { .. } => false,
        }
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
/// nothing left to choose, headers with nothing under them, and separators at either end or next to each other.
pub fn prune(entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    let mut out: Vec<MenuEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        let entry = match entry {
            MenuEntry::Item { enabled: false, note: false, .. } => continue,
            MenuEntry::Submenu { label, entries, checked } => {
                let entries = prune(entries);
                if !entries.iter().any(MenuEntry::clickable) {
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
            shortcut,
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
            shortcut: shortcut.clone(),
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
