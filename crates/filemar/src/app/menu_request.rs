//! The popup menus a part asks the window to open (`WindowRequest::Menu`): the window builds the entries that need
//! the command states (a command list, a menu of the menu bar, a command bar drop-down, the list's context menu) and
//! hands them to the menus part.

use super::Root;
use super::command_state::CommandStates;
use super::context_menu::{self, ItemMenu, ListMenu};
use super::item_actions::{self, ItemActions};
use super::menu_bar;
use super::menus;
use super::toolbar::{self, DropDown};
use crate::commands::{Cmd, Menu};
use crate::widgets::menu::MenuEntry;
use gpui::{Context, Pixels, Point, Window};

/// What opened a menu of the menu bar: by the keyboard its first entry is highlighted.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OpenedBy {
    Pointer,
    Keyboard,
}

/// A popup menu to open, or a step of the one that is open.
pub(super) enum MenuRequest {
    /// These entries at a window position, with a width and a highest height (`None`: as the entries need).
    Entries(Vec<MenuEntry>, Point<Pixels>, Option<(Pixels, Option<Pixels>)>),
    /// These commands as the menus show them (`None`: a separator) at a window position.
    Commands(Vec<Option<Cmd>>, Point<Pixels>),
    /// This menu of the menu bar, opened by the pointer or the keyboard.
    Bar(Menu, OpenedBy),
    /// The drop-down of the command bar's button with this id.
    Tool(&'static str, DropDown),
    /// The list's context menu of this kind at a window position.
    List(Point<Pixels>, ItemMenu),
    /// The popup menu just opened chooses the entry under the pointer when the button is released (a menu opened by
    /// holding a button).
    ChooseOnRelease,
    /// Highlight entry `usize` of the open popup menu.
    Highlight(usize),
}

impl Root {
    /// Opens the menu `request` asks for (or steps the open one).
    pub(super) fn menu_request(&mut self, request: MenuRequest, window: &mut Window, cx: &mut Context<Self>) {
        match request {
            MenuRequest::Entries(entries, at, size) => {
                self.with_part(menus::at, window, cx, |m, wcx| m.open(entries, at, wcx));
                if let Some((width, height)) = size
                    && let Some(menu) = self.bars.menus().popup()
                {
                    menu.update(cx, |menu, _| menu.set_size(width, height));
                }
            }
            MenuRequest::Commands(cmds, at) => {
                let states = CommandStates::of(self, window, cx);
                let entries =
                    cmds.into_iter().map(|cmd| cmd.map_or(MenuEntry::Separator, |cmd| states.entry(cmd, cx))).collect();
                self.with_part(menus::at, window, cx, |m, wcx| m.open(entries, at, wcx))
            }
            MenuRequest::Bar(menu, by) => {
                let entries = menu_bar::menu_entries(menu, &CommandStates::of(self, window, cx), cx);
                self.with_part(menus::at, window, cx, |m, wcx| m.open_bar(menu, entries, by, wcx));
            }
            MenuRequest::Tool(id, menu) => {
                let entries = toolbar::drop_down_entries(menu, &CommandStates::of(self, window, cx), cx);
                self.with_part(menus::at, window, cx, |m, wcx| m.open_tool(id, entries, wcx));
            }
            MenuRequest::List(at, kind) => {
                let states = CommandStates::of(self, window, cx);
                match context_menu::list_menu(kind, &states, self.actions.items(), window, cx) {
                    Some(ListMenu::Native) => {
                        self.with_part(item_actions::at, window, cx, |_, wcx| ItemActions::show_native_menu(wcx))
                    }
                    Some(ListMenu::Entries(entries)) => {
                        self.with_part(menus::at, window, cx, |m, wcx| m.open(entries, at, wcx))
                    }
                    None => {}
                }
            }
            MenuRequest::ChooseOnRelease => {
                if let Some(menu) = self.bars.menus().popup() {
                    menu.update(cx, |menu, _| menu.choose_on_release());
                }
            }
            MenuRequest::Highlight(i) => {
                if let Some(menu) = self.bars.menus().popup() {
                    menu.update(cx, |menu, _| menu.highlight(i));
                }
            }
        }
    }
}
