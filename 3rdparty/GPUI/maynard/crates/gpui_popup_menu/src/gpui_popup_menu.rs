//! A popup menu for GPUI: a context menu, a button's menu, a drop-down's list or a menu of a menu bar. Entries
//! ([`MenuEntry`]) are items with label, shortcut or note, check mark, icon, colored dot and tooltip
//! ([`MenuItem`]), rows of choices side by side ([`MenuChoice`]), submenus ([`Submenu`]), headers and separators.
//! The owner opens a [`PopupMenu`] on the layer above what opens it, draws it with [`PopupMenu::placed`] as a child
//! of that element, and drops it on [`MenuEvent::Dismissed`].
//!
//! Keys: Up / Down / Home / End / Page Up / Page Down move the highlight (kept in view), Enter / Space choose,
//! Right opens a submenu, Left and Esc close only the submenu they are in. In a row of choices Left / Right go from
//! choice to choice first. A menu of a menu bar ([`PopupMenu::set_bar_menu`]) reports Left / Right as
//! [`MenuEvent::Neighbor`] so the bar opens the next menu, and Esc as [`MenuEvent::Escape`] so the bar keeps the
//! menu's title highlighted. Submenus open and close after the pointer rests, so a diagonal move to a submenu's
//! entry does not close it on the way. Colors, sizes, the wording of shortcuts and tooltips come from the
//! application's [`MenuHost`].
//!
//! The keyboard cursor the menu moves with ([`Move`], [`Rows`]) serves any list widget.
//!
//! Parts: `entry` (what a menu holds), `popup` (the menu entity), `view` (its drawing), `cursor` (the keyboard
//! cursor) and `host` (the application's part).

mod cursor;
mod entry;
mod host;
mod popup;
mod view;

#[cfg(test)]
mod tests;

pub use cursor::{Move, Rows, page_rows};
pub use entry::{
    Check, Chip, ChoiceFace, Emphasis, MenuChoice, MenuEntry, MenuHint, MenuIcon, MenuItem,
    Submenu, SubmenuKey, prune,
};
pub use host::{MenuColors, MenuHost, MenuMarks, MenuMetrics, set_menu_host};
pub use popup::{Direction, MenuEvent, MenuSize, PopupMenu};

/// The key context of a focused menu.
pub const KEY_CONTEXT: &str = "Menu";
