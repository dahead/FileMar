//! Popup menus (context menus, menu bar menus, drop-downs): entries with label, shortcut, check mark, icon and submenu,
//! and rows of choices side by side ([`entry`]), keyboard navigation and dismissal by a click outside. The owner keeps the [`PopupMenu`] entity,
//! shows it with [`overlay`] and drops it on [`MenuEvent::Dismissed`].
//!
//! Keys (Windows menus): Up / Down / Home / End move the highlight (kept in view), Enter / Space choose, Right opens
//! a submenu, Left and Esc close only the submenu they are in. In a row of choices Left / Right go from choice to
//! choice first. A menu of the menu bar ([`PopupMenu::set_bar_menu`])
//! reports Left / Right as [`MenuEvent::Neighbor`] so the bar opens the next menu, and Esc as [`MenuEvent::Escape`]
//! so the bar keeps the menu's title highlighted. Submenus open and close after the pointer rests
//! ([`m::MENU_HOVER_DELAY`]), so a diagonal move to a submenu's entry does not close it on the way. A menu taller
//! than the window scrolls ([`view`]).

mod entry;
mod popup;
mod view;

pub(crate) use entry::{ChoiceFace, MenuChoice, MenuEntry, MenuIcon, SubmenuKey, prune};
pub(crate) use popup::{MenuEvent, MenuSize, PopupMenu};
pub(crate) use view::overlay;
