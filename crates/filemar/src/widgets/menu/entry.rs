//! Menu entries: items with label, a hint on the right (shortcut or note), check mark, icon, colored dot and tooltip,
//! rows of choices (words, icons or color dots side by side), submenus (a keyed one gets its entries later, while it
//! is open), headers and separators.

use crate::toolbar::Glyph;
use filemar_core::keys::KeyboardShortcut;
use filemar_ui_base::pen::Pen;
use filemar_view::registry::ModeIcon;
use gpui::{App, Rgba, SharedString, Window};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Names one submenu of the menus built in this run, so its entries can be replaced while the menu is open; every
/// [`SubmenuKey::new`] is another key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SubmenuKey(u64);

impl SubmenuKey {
    pub(crate) fn new() -> SubmenuKey {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        SubmenuKey(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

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

/// The mark column of an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Check {
    /// The item has no mark column (it is no toggle and no choice).
    None,
    Off,
    On,
    /// Neither on nor off: true for some of the items it concerns only (a dash instead of the check mark).
    Partial,
}

/// What choosing an item does.
#[derive(Clone)]
pub(crate) enum ItemRole {
    /// Runs `action`; a disabled one is grayed and left out by [`prune`].
    Action { enabled: bool, action: MenuAction },
    /// A line that only informs ("No subfolders"): never choosable, kept by [`prune`].
    Note,
}

/// The icon an item shows before its label: what it stands for, where that has a picture of its own.
#[derive(Clone, Copy)]
pub(crate) enum MenuIcon {
    /// A view mode's line art, the one the View button shows while the mode is the list's.
    Mode(ModeIcon),
}

impl MenuIcon {
    /// Draws the icon into a 16 × 16 point box around the pen's center, in the pen's color.
    pub(super) fn paint(self, pen: &mut Pen<'_>) {
        match self {
            MenuIcon::Mode(icon) => icon.paint(pen),
        }
    }
}

/// How an item stands out among the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Emphasis {
    Normal,
    /// The default action (what a double click does), in bold like Explorer's.
    Default,
    /// The current one of a list (the active tab): an accent bar at its left edge and bolder text.
    Current,
}

/// How one choice of a [`MenuEntry::Choices`] row is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ChoiceFace {
    /// Its label on a small button.
    Word,
    /// An icon over its label; it keeps its place, grayed, while it cannot be chosen.
    Icon(Glyph),
    /// A dot in a color (`None`: an empty dot, no color), its label as the tooltip.
    Swatch(Option<Rgba>),
    /// A dot with a plus, beside the [`ChoiceFace::Swatch`]es: opens the color dialog for any color; its label as the
    /// tooltip.
    AnyColor,
}

impl ChoiceFace {
    /// Whether a choice that cannot be chosen now stays in its row, so the others keep their places.
    fn keeps_place(self) -> bool {
        match self {
            ChoiceFace::Icon(_) => true,
            ChoiceFace::Word | ChoiceFace::Swatch(_) | ChoiceFace::AnyColor => false,
        }
    }
}

/// One of the things a [`MenuEntry::Choices`] row offers side by side.
#[derive(Clone)]
pub(crate) struct MenuChoice {
    pub(super) label: SharedString,
    pub(super) face: ChoiceFace,
    pub(super) enabled: bool,
    /// The one in effect (the folder's color): shown with a ring.
    pub(super) current: bool,
    pub(super) action: MenuAction,
}

impl MenuChoice {
    pub(crate) fn new(
        label: impl Into<SharedString>,
        face: ChoiceFace,
        action: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        MenuChoice { label: label.into(), face, enabled: true, current: false, action: Rc::new(action) }
    }

    /// Whether the choice can be chosen now.
    pub(crate) fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }

    /// Marks the choice as the one in effect.
    pub(crate) fn current(mut self, on: bool) -> Self {
        self.current = on;
        self
    }
}

#[derive(Clone)]
pub(crate) enum MenuEntry {
    Item {
        label: SharedString,
        hint: Option<MenuHint>,
        check: Check,
        role: ItemRole,
        /// An icon before the label (the views' modes).
        icon: Option<MenuIcon>,
        /// A colored dot before the label (group and folder colors).
        dot: Option<Rgba>,
        /// Middle click (the "List all tabs" menu closes a tab with it).
        middle: Option<MenuAction>,
        emphasis: Emphasis,
        /// Shown on hover (the tab list shows each tab's folder).
        tooltip: Option<SharedString>,
        /// Starts one step in, below a [`MenuEntry::Header`] (the tabs of a group).
        indent: bool,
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
        /// Names a submenu whose entries arrive after the menu opened (`PopupMenu::replace_submenu`).
        key: Option<SubmenuKey>,
    },
    /// Several things to choose side by side in one row, after `label` (`None`: the choices fill the row): commands
    /// that belong together, the most used commands as icons, the colors of a folder.
    Choices {
        label: Option<SharedString>,
        choices: Vec<MenuChoice>,
    },
    Separator,
}

impl MenuEntry {
    pub(crate) fn item(label: impl Into<SharedString>, action: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        MenuEntry::Item {
            label: label.into(),
            hint: None,
            check: Check::None,
            role: ItemRole::Action { enabled: true, action: Rc::new(action) },
            icon: None,
            dot: None,
            middle: None,
            emphasis: Emphasis::Normal,
            tooltip: None,
            indent: false,
        }
    }

    pub(crate) fn submenu(label: impl Into<SharedString>, entries: Vec<MenuEntry>) -> Self {
        MenuEntry::Submenu { label: label.into(), entries, checked: false, key: None }
    }

    /// A submenu showing `entries` until the open menu gets others for `key` (what is read on a worker).
    pub(crate) fn keyed_submenu(label: impl Into<SharedString>, key: SubmenuKey, entries: Vec<MenuEntry>) -> Self {
        MenuEntry::Submenu { label: label.into(), entries, checked: false, key: Some(key) }
    }

    /// Whether the entry shows a check mark.
    pub(crate) fn is_checked(&self) -> bool {
        matches!(self, MenuEntry::Item { check: Check::On, .. } | MenuEntry::Submenu { checked: true, .. })
    }

    /// A line that only informs ("No subfolders", "Reading subfolders…"), shown grayed and never hidden by [`prune`].
    pub(crate) fn note(label: impl Into<SharedString>) -> Self {
        let mut entry = MenuEntry::item(label, |_, _| {});
        if let MenuEntry::Item { role, .. } = &mut entry {
            *role = ItemRole::Note;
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

    /// Marks the entry as the current one of a list (accent bar, bolder text) instead of a check mark.
    pub(crate) fn current(mut self, on: bool) -> Self {
        if let MenuEntry::Item { emphasis, .. } = &mut self
            && on
        {
            *emphasis = Emphasis::Current;
        }
        self
    }

    /// Words the entry anew: a command's entry that names what it acts on now (the tab a number key shows).
    pub(crate) fn labeled(mut self, text: impl Into<SharedString>) -> Self {
        if let MenuEntry::Item { label, .. } = &mut self {
            *label = text.into();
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
        if let MenuEntry::Item { emphasis, .. } = &mut self {
            *emphasis = Emphasis::Default;
        }
        self
    }

    /// Shows `picture` before the label.
    pub(crate) fn icon(mut self, picture: MenuIcon) -> Self {
        if let MenuEntry::Item { icon, .. } = &mut self {
            *icon = Some(picture);
        }
        self
    }

    /// The entry without icons, its submenus' entries included (the menu bar's menus show none).
    pub(crate) fn without_icons(mut self) -> Self {
        match &mut self {
            MenuEntry::Item { icon, .. } => *icon = None,
            MenuEntry::Submenu { entries, .. } => {
                *entries = std::mem::take(entries).into_iter().map(MenuEntry::without_icons).collect();
            }
            MenuEntry::Header { .. } | MenuEntry::Choices { .. } | MenuEntry::Separator => {}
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
            MenuEntry::Item { check, .. } => *check = if on { Check::On } else { Check::Off },
            MenuEntry::Submenu { checked, .. } => *checked = on,
            MenuEntry::Header { .. } | MenuEntry::Choices { .. } | MenuEntry::Separator => {}
        }
        self
    }

    /// Shows a dash in the check mark column: on for some of the items it concerns only.
    pub(crate) fn partly_checked(mut self) -> Self {
        if let MenuEntry::Item { check, .. } = &mut self {
            *check = Check::Partial;
        }
        self
    }

    /// Whether the entry can be chosen now (a note never can).
    pub(crate) fn enabled(mut self, on: bool) -> Self {
        if let MenuEntry::Item { role: ItemRole::Action { enabled, .. }, .. } = &mut self {
            *enabled = on;
        }
        self
    }

    pub(super) fn selectable(&self) -> bool {
        match self {
            MenuEntry::Item { role, .. } => matches!(role, ItemRole::Action { enabled: true, .. }),
            MenuEntry::Submenu { .. } => true,
            MenuEntry::Choices { choices, .. } => choices.iter().any(|c| c.enabled),
            MenuEntry::Separator | MenuEntry::Header { .. } => false,
        }
    }
}

/// The entries without what cannot be chosen now, so menus stay short: disabled items (notes stay), the choices
/// of a row that cannot be chosen (icons keep their place) and a row left with none, submenus with nothing left to
/// choose or read, headers with nothing under them, and separators at either end or next to each other.
pub(crate) fn prune(entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    let mut out: Vec<MenuEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        let entry = match entry {
            MenuEntry::Item { role: ItemRole::Action { enabled: false, .. }, .. } => continue,
            MenuEntry::Submenu { label, entries, checked, key } => {
                // What is left is enabled, a note or a kept submenu: a note alone still says why nothing is there.
                let entries = prune(entries);
                if entries.iter().all(|e| matches!(e, MenuEntry::Separator | MenuEntry::Header { .. })) {
                    continue;
                }
                MenuEntry::Submenu { label, entries, checked, key }
            }
            MenuEntry::Choices { label, mut choices } => {
                choices.retain(|c| c.enabled || c.face.keeps_place());
                if !choices.iter().any(|c| c.enabled) {
                    continue;
                }
                MenuEntry::Choices { label, choices }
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
