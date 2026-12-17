//! Menu entries ([`MenuEntry`]): items with label, a hint on the right (shortcut or note), check mark, icon,
//! colored dot and tooltip ([`MenuItem`]), rows of choices side by side (words, icons or color dots), submenus (a
//! keyed one gets its entries later, while it is open), headers and separators.

use gpui::{AnyElement, App, Hsla, Keystroke, SharedString, Window};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Names one submenu of the menus built in this run, so its entries can be replaced while the menu is open; every
/// [`SubmenuKey::new`] is another key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubmenuKey(u64);

impl SubmenuKey {
    #[allow(
        clippy::new_without_default,
        reason = "every key is another one: a default key would suggest a fixed value"
    )]
    pub fn new() -> SubmenuKey {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        SubmenuKey(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// What an entry does when chosen.
pub(crate) type MenuAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// The right column of a menu row.
#[derive(Clone, Debug)]
pub enum MenuHint {
    /// The keys that run the entry's command, worded by the [`crate::MenuHost`] when the row is drawn.
    Shortcut(Keystroke),
    /// What the entry leads to or names, already worded: a folder's address, a window's title.
    Note(SharedString),
}

/// The mark in the check column of an item that has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Off,
    On,
    /// Neither on nor off: true for some of the things it concerns only (a dash instead of the check mark).
    Partial,
}

impl Check {
    /// The mark drawn for it.
    pub(crate) fn mark(self) -> &'static str {
        match self {
            Check::On => "✓",
            Check::Partial => "–",
            Check::Off => "",
        }
    }
}

/// What choosing an item does.
#[derive(Clone)]
pub(crate) enum ItemRole {
    /// Runs `action`; a disabled one is grayed and left out by [`prune`].
    Action { enabled: bool, action: MenuAction },
    /// A line that only informs ("No subfolders"): never choosable, kept by [`prune`].
    Note,
}

/// A picture drawn before an item's label or over a choice's: the application draws it in the color it is given,
/// which grays it while the entry cannot be chosen.
#[derive(Clone)]
pub struct MenuIcon(Rc<dyn Fn(Hsla) -> AnyElement>);

impl MenuIcon {
    /// An icon `draw` makes in the color it gets; before an item's label it gets a square of the menu's
    /// [`crate::MenuMetrics::icon_size`].
    pub fn new(draw: impl Fn(Hsla) -> AnyElement + 'static) -> MenuIcon {
        MenuIcon(Rc::new(draw))
    }

    pub(crate) fn element(&self, color: Hsla) -> AnyElement {
        (self.0)(color)
    }
}

impl std::fmt::Debug for MenuIcon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MenuIcon")
    }
}

/// How an item stands out among the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emphasis {
    Normal,
    /// The default action (what a double click does), in bold.
    Default,
    /// The current one of a list (the active tab): an accent bar at its left edge and bolder text.
    Current,
}

/// A colored chip a header's label stands on, with the color its text takes there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chip {
    pub fill: Hsla,
    pub text: Hsla,
}

/// How one choice of a [`MenuEntry::Choices`] row is drawn.
#[derive(Clone, Debug)]
pub enum ChoiceFace {
    /// Its label on a small button.
    Word,
    /// An icon over its label; it keeps its place, grayed, while it cannot be chosen.
    Icon(MenuIcon),
    /// A dot in a color (`None`: an empty dot, no color), its label as the tooltip.
    Swatch(Option<Hsla>),
    /// A dot with a plus, beside the [`ChoiceFace::Swatch`]es: opens a color dialog for any color; its label as the
    /// tooltip.
    AnyColor,
}

impl ChoiceFace {
    /// Whether a choice that cannot be chosen now stays in its row, so the others keep their places.
    fn keeps_place(&self) -> bool {
        match self {
            ChoiceFace::Icon(_) => true,
            ChoiceFace::Word | ChoiceFace::Swatch(_) | ChoiceFace::AnyColor => false,
        }
    }

    /// Whether the label shows as a tooltip instead of in the row.
    pub(crate) fn label_as_tooltip(&self) -> bool {
        match self {
            ChoiceFace::Swatch(_) | ChoiceFace::AnyColor => true,
            ChoiceFace::Word | ChoiceFace::Icon(_) => false,
        }
    }
}

/// One of the things a [`MenuEntry::Choices`] row offers side by side.
#[derive(Clone)]
pub struct MenuChoice {
    pub(crate) label: SharedString,
    pub(crate) face: ChoiceFace,
    pub(crate) enabled: bool,
    /// The one in effect (a folder's color): shown with a ring.
    pub(crate) current: bool,
    pub(crate) action: MenuAction,
}

impl MenuChoice {
    pub fn new(
        label: impl Into<SharedString>,
        face: ChoiceFace,
        action: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        MenuChoice {
            label: label.into(),
            face,
            enabled: true,
            current: false,
            action: Rc::new(action),
        }
    }

    /// Whether the choice can be chosen now.
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }

    /// Marks the choice as the one in effect.
    pub fn current(mut self, on: bool) -> Self {
        self.current = on;
        self
    }
}

/// An entry that does something when chosen, or a line that only informs ([`MenuItem::note`]).
#[derive(Clone)]
pub struct MenuItem {
    pub(crate) label: SharedString,
    pub(crate) hint: Option<MenuHint>,
    /// `None`: the item has no check column (it is no toggle and no choice).
    pub(crate) check: Option<Check>,
    pub(crate) role: ItemRole,
    pub(crate) icon: Option<MenuIcon>,
    /// A colored dot before the label (group and folder colors).
    pub(crate) dot: Option<Hsla>,
    /// What a middle click does (a list of tabs closes a tab with it).
    pub(crate) middle: Option<MenuAction>,
    pub(crate) emphasis: Emphasis,
    /// Shown on hover.
    pub(crate) tooltip: Option<SharedString>,
    /// Starts one step in, below a [`MenuEntry::Header`].
    pub(crate) indent: bool,
}

impl MenuItem {
    /// An item labeled `label` that runs `action` when chosen.
    pub fn new(
        label: impl Into<SharedString>,
        action: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        MenuItem::with_role(
            label,
            ItemRole::Action {
                enabled: true,
                action: Rc::new(action),
            },
        )
    }

    /// A line that only informs ("No subfolders", "Reading subfolders…"), shown grayed and never left out by
    /// [`prune`].
    pub fn note(label: impl Into<SharedString>) -> Self {
        MenuItem::with_role(label, ItemRole::Note)
    }

    fn with_role(label: impl Into<SharedString>, role: ItemRole) -> Self {
        MenuItem {
            label: label.into(),
            hint: None,
            check: None,
            role,
            icon: None,
            dot: None,
            middle: None,
            emphasis: Emphasis::Normal,
            tooltip: None,
            indent: false,
        }
    }

    /// Indents the item one step (below a header).
    pub fn indented(mut self) -> Self {
        self.indent = true;
        self
    }

    /// Marks the item as the current one of a list (accent bar, bolder text) instead of a check mark.
    pub fn current(mut self, on: bool) -> Self {
        if on {
            self.emphasis = Emphasis::Current;
        }
        self
    }

    /// Words the item anew: a command's item that names what it acts on now.
    pub fn labeled(mut self, text: impl Into<SharedString>) -> Self {
        self.label = text.into();
        self
    }

    /// A tooltip shown on hover.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Shows the item in bold (the default action).
    pub fn bold(mut self) -> Self {
        self.emphasis = Emphasis::Default;
        self
    }

    /// Shows `picture` before the label.
    pub fn icon(mut self, picture: MenuIcon) -> Self {
        self.icon = Some(picture);
        self
    }

    /// Shows a dot in `color` before the label.
    pub fn dot(mut self, color: impl Into<Hsla>) -> Self {
        self.dot = Some(color.into());
        self
    }

    /// What a middle click on the item does (the menu closes).
    pub fn on_middle(mut self, action: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.middle = Some(Rc::new(action));
        self
    }

    /// Shows `shortcut` on the right: the keys that do what the item does.
    pub fn shortcut(mut self, shortcut: Option<Keystroke>) -> Self {
        self.hint = shortcut.map(MenuHint::Shortcut);
        self
    }

    /// Shows `text` on the right: what the item leads to or names (a folder's address, a window's title).
    pub fn detail(mut self, text: impl Into<SharedString>) -> Self {
        self.hint = Some(MenuHint::Note(text.into()));
        self
    }

    /// Shows a check mark, or an empty check column.
    pub fn checked(mut self, on: bool) -> Self {
        self.check = Some(if on { Check::On } else { Check::Off });
        self
    }

    /// Shows a dash in the check column: on for some of the things it concerns only.
    pub fn partly_checked(mut self) -> Self {
        self.check = Some(Check::Partial);
        self
    }

    /// Whether the item can be chosen now (a note never can).
    pub fn enabled(mut self, on: bool) -> Self {
        if let ItemRole::Action { enabled, .. } = &mut self.role {
            *enabled = on;
        }
        self
    }

    /// Whether choosing the item does something now.
    pub(crate) fn choosable(&self) -> bool {
        match self.role {
            ItemRole::Action { enabled, .. } => enabled,
            ItemRole::Note => false,
        }
    }

    /// What choosing the item runs, while it can be chosen.
    pub(crate) fn action(&self) -> Option<&MenuAction> {
        match &self.role {
            ItemRole::Action {
                enabled: true,
                action,
            } => Some(action),
            ItemRole::Action { enabled: false, .. } | ItemRole::Note => None,
        }
    }

    /// An action that cannot be chosen now: left out by [`prune`].
    fn disabled_action(&self) -> bool {
        match self.role {
            ItemRole::Action { enabled, .. } => !enabled,
            ItemRole::Note => false,
        }
    }
}

impl From<MenuItem> for MenuEntry {
    fn from(item: MenuItem) -> Self {
        MenuEntry::Item(item)
    }
}

/// An entry that opens more entries beside the menu.
#[derive(Clone)]
pub struct Submenu {
    pub(crate) label: SharedString,
    pub(crate) entries: Vec<MenuEntry>,
    /// A check mark: the submenu holds the current choice.
    pub(crate) checked: bool,
    /// Names a submenu whose entries arrive after the menu opened ([`crate::PopupMenu::replace_submenu`]).
    pub(crate) key: Option<SubmenuKey>,
}

impl Submenu {
    pub fn new(label: impl Into<SharedString>, entries: Vec<MenuEntry>) -> Self {
        Submenu {
            label: label.into(),
            entries,
            checked: false,
            key: None,
        }
    }

    /// A submenu showing `entries` until the open menu gets others for `key` (what is read on a worker).
    pub fn keyed(label: impl Into<SharedString>, key: SubmenuKey, entries: Vec<MenuEntry>) -> Self {
        Submenu {
            key: Some(key),
            ..Submenu::new(label, entries)
        }
    }

    /// Shows a check mark: the submenu holds the current choice.
    pub fn checked(mut self, on: bool) -> Self {
        self.checked = on;
        self
    }
}

impl From<Submenu> for MenuEntry {
    fn from(submenu: Submenu) -> Self {
        MenuEntry::Submenu(submenu)
    }
}

#[derive(Clone)]
pub enum MenuEntry {
    Item(MenuItem),
    /// A title over the entries that follow, not choosable; on a colored [`Chip`] (tab groups) or in small text.
    Header {
        label: SharedString,
        chip: Option<Chip>,
    },
    Submenu(Submenu),
    /// Several things to choose side by side in one row, after `label` (`None`: the choices fill the row): commands
    /// that belong together, the most used commands as icons, the colors of a folder.
    Choices {
        label: Option<SharedString>,
        choices: Vec<MenuChoice>,
    },
    Separator,
}

impl MenuEntry {
    /// Whether the entry shows a check mark.
    pub fn is_checked(&self) -> bool {
        match self {
            MenuEntry::Item(item) => item.check == Some(Check::On),
            MenuEntry::Submenu(submenu) => submenu.checked,
            MenuEntry::Header { .. } | MenuEntry::Choices { .. } | MenuEntry::Separator => false,
        }
    }

    /// The entry without icons, its submenus' entries included (a menu bar's menus show none).
    pub fn without_icons(self) -> Self {
        match self {
            MenuEntry::Item(item) => MenuEntry::Item(MenuItem { icon: None, ..item }),
            MenuEntry::Submenu(submenu) => MenuEntry::Submenu(Submenu {
                entries: submenu
                    .entries
                    .into_iter()
                    .map(MenuEntry::without_icons)
                    .collect(),
                ..submenu
            }),
            other @ (MenuEntry::Header { .. }
            | MenuEntry::Choices { .. }
            | MenuEntry::Separator) => other,
        }
    }

    /// Whether the keyboard's highlight stops on the entry.
    pub(crate) fn selectable(&self) -> bool {
        match self {
            MenuEntry::Item(item) => item.choosable(),
            MenuEntry::Submenu(_) => true,
            MenuEntry::Choices { choices, .. } => choices.iter().any(|c| c.enabled),
            MenuEntry::Separator | MenuEntry::Header { .. } => false,
        }
    }

    /// Whether the entry only divides the others (a separator or a header).
    fn divides(&self) -> bool {
        match self {
            MenuEntry::Separator | MenuEntry::Header { .. } => true,
            MenuEntry::Item(_) | MenuEntry::Submenu(_) | MenuEntry::Choices { .. } => false,
        }
    }

    /// Whether the entry is a separator.
    fn separates(&self) -> bool {
        match self {
            MenuEntry::Separator => true,
            MenuEntry::Item(_)
            | MenuEntry::Header { .. }
            | MenuEntry::Submenu(_)
            | MenuEntry::Choices { .. } => false,
        }
    }

    /// Whether the entry is a header.
    fn heads(&self) -> bool {
        match self {
            MenuEntry::Header { .. } => true,
            MenuEntry::Item(_)
            | MenuEntry::Separator
            | MenuEntry::Submenu(_)
            | MenuEntry::Choices { .. } => false,
        }
    }

    /// The entry with only what can be chosen now (see [`prune`]); `None` when nothing of it is left.
    fn pruned(self) -> Option<MenuEntry> {
        match self {
            MenuEntry::Item(item) if item.disabled_action() => None,
            MenuEntry::Submenu(submenu) => {
                // What is left is enabled, a note or a kept submenu: a note alone still says why nothing is there.
                let entries = prune(submenu.entries);
                if entries.iter().all(MenuEntry::divides) {
                    return None;
                }
                Some(MenuEntry::Submenu(Submenu { entries, ..submenu }))
            }
            MenuEntry::Choices { label, mut choices } => {
                choices.retain(|c| c.enabled || c.face.keeps_place());
                choices
                    .iter()
                    .any(|c| c.enabled)
                    .then_some(MenuEntry::Choices { label, choices })
            }
            other => Some(other),
        }
    }
}

/// The entries without what cannot be chosen now, so menus stay short: disabled items (notes stay), the choices
/// of a row that cannot be chosen (icons keep their place) and a row left with none, submenus with nothing left to
/// choose or read, headers with nothing under them, and separators at either end or next to each other.
pub fn prune(entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    let mut out: Vec<MenuEntry> = Vec::with_capacity(entries.len());
    for entry in entries.into_iter().filter_map(MenuEntry::pruned) {
        if entry.divides() && out.last().is_some_and(MenuEntry::heads) {
            out.pop();
        }
        if entry.separates() && out.last().is_none_or(MenuEntry::separates) {
            continue;
        }
        out.push(entry);
    }
    while out.last().is_some_and(MenuEntry::divides) {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::IntoElement as _;

    fn item(label: &str) -> MenuEntry {
        MenuItem::new(label.to_string(), |_, _| {}).into()
    }

    fn header(label: &str) -> MenuEntry {
        MenuEntry::Header {
            label: label.to_string().into(),
            chip: None,
        }
    }

    fn labels(entries: &[MenuEntry]) -> Vec<String> {
        entries
            .iter()
            .map(|e| match e {
                MenuEntry::Item(item) => item.label.to_string(),
                MenuEntry::Header { label, .. } => format!("# {label}"),
                MenuEntry::Submenu(submenu) => format!("> {}", submenu.label),
                MenuEntry::Choices { choices, .. } => format!("[{}]", choices.len()),
                MenuEntry::Separator => "-".into(),
            })
            .collect()
    }

    #[test]
    fn disabled_items_go_and_notes_stay() {
        let entries = vec![
            item("a"),
            MenuItem::new("b", |_, _| {}).enabled(false).into(),
            MenuItem::note("c").into(),
        ];
        assert_eq!(labels(&prune(entries)), ["a", "c"]);
    }

    #[test]
    fn separators_at_the_ends_or_side_by_side_go() {
        let entries = vec![
            MenuEntry::Separator,
            item("a"),
            MenuEntry::Separator,
            MenuItem::new("b", |_, _| {}).enabled(false).into(),
            MenuEntry::Separator,
            item("c"),
            MenuEntry::Separator,
        ];
        assert_eq!(labels(&prune(entries)), ["a", "-", "c"]);
    }

    #[test]
    fn headers_without_entries_under_them_go() {
        let entries = vec![header("x"), header("y"), item("a"), header("z")];
        assert_eq!(labels(&prune(entries)), ["# y", "a"]);
    }

    #[test]
    fn submenus_with_nothing_left_go_and_a_note_keeps_one() {
        let empty = Submenu::new(
            "empty",
            vec![MenuItem::new("x", |_, _| {}).enabled(false).into()],
        );
        let noted = Submenu::new("noted", vec![MenuItem::note("nothing here").into()]);
        let entries = vec![empty.into(), noted.into()];
        assert_eq!(labels(&prune(entries)), ["> noted"]);
    }

    #[test]
    fn icons_keep_their_place_in_a_row_of_choices() {
        let icon = MenuIcon::new(|_| gpui::Empty.into_any_element());
        let choice = |face: ChoiceFace, enabled: bool| {
            MenuChoice::new("c", face, |_, _| {}).enabled(enabled)
        };
        let entries = vec![
            MenuEntry::Choices {
                label: None,
                choices: vec![
                    choice(ChoiceFace::Icon(icon.clone()), false),
                    choice(ChoiceFace::Icon(icon), true),
                ],
            },
            MenuEntry::Choices {
                label: None,
                choices: vec![
                    choice(ChoiceFace::Word, false),
                    choice(ChoiceFace::Word, true),
                ],
            },
            MenuEntry::Choices {
                label: None,
                choices: vec![choice(ChoiceFace::Word, false)],
            },
        ];
        assert_eq!(labels(&prune(entries)), ["[2]", "[1]"]);
    }

    #[test]
    fn without_icons_reaches_into_submenus() {
        let icon = MenuIcon::new(|_| gpui::Empty.into_any_element());
        let entry: MenuEntry =
            Submenu::new("s", vec![MenuItem::new("a", |_, _| {}).icon(icon).into()]).into();
        let MenuEntry::Submenu(submenu) = entry.without_icons() else {
            panic!("still a submenu");
        };
        let MenuEntry::Item(item) = &submenu.entries[0] else {
            panic!("still an item");
        };
        assert!(item.icon.is_none());
    }
}
