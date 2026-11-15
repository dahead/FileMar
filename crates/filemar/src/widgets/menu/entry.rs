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
            action,
            dot: None,
            middle: None,
            bold: false,
            tooltip: None,
            indent: false,
            current: false,
        }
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
        if let MenuEntry::Item { checked, .. } = &mut self {
            *checked = Some(on);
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

/// A copy of an entry that shares its action.
pub(super) fn shallow_copy(e: &MenuEntry) -> MenuEntry {
    match e {
        MenuEntry::Item {
            label,
            shortcut,
            checked,
            partial,
            enabled,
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
            action: action.clone(),
            dot: *dot,
            middle: middle.clone(),
            bold: *bold,
            tooltip: tooltip.clone(),
            indent: *indent,
            current: *current,
        },
        MenuEntry::Header { label, color } => MenuEntry::Header { label: label.clone(), color: *color },
        MenuEntry::Submenu { label, entries } => {
            MenuEntry::Submenu { label: label.clone(), entries: entries.iter().map(shallow_copy).collect() }
        }
        MenuEntry::Separator => MenuEntry::Separator,
    }
}

#[cfg(test)]
mod tests {
    use super::MenuEntry;

    fn submenu(entries: Vec<MenuEntry>) -> MenuEntry {
        MenuEntry::Submenu { label: "s".into(), entries }
    }

    #[test]
    fn submenu_of_grayed_out_items_is_not_clickable() {
        let inner = submenu(vec![MenuEntry::item("a", |_, _| {}).enabled(false)]);
        let outer = submenu(vec![MenuEntry::item("b", |_, _| {}).enabled(false), MenuEntry::Separator, inner]);
        assert!(!outer.clickable());
    }

    #[test]
    fn submenu_with_an_enabled_item_deep_inside_is_clickable() {
        let inner = submenu(vec![MenuEntry::item("a", |_, _| {})]);
        let outer = submenu(vec![MenuEntry::item("b", |_, _| {}).enabled(false), inner]);
        assert!(outer.clickable());
    }
}
