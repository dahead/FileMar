//! The window's menus as one part: the open popup menu (context menus, the navigation bar's drop-downs, the tab
//! menus), the menu bar's state (`menu_bar.rs`) and the command bar's drop-downs (`toolbar.rs`). The part opens and
//! closes the popup, follows the menu bar's keyboard (`menu_bar.rs`), draws the command bar with its drop-downs
//! (`toolbar.rs`) and owns the command Always show menu bar. A menu's entries are built by functions over the
//! window's [`CommandStates`](super::command_state::CommandStates) (their enabled and checked states come from every
//! part): the part asks the window for them with a request, and the window hands them to the part.

use super::menu_bar::MenuBarState;
use super::menus;
use super::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use super::toolbar::ToolMenu;
use crate::commands::Cmd;
use crate::widgets::menu::{self, MenuEntry, MenuEvent, PopupMenu};
use gpui::{AnyElement, App, Entity, IntoElement as _, Pixels, Point, Subscription};

#[derive(Default)]
pub(super) struct Menus {
    /// The open popup menu and where it is shown.
    popup: Option<(Entity<PopupMenu>, Point<Pixels>, Subscription)>,
    bar: MenuBarState,
    /// The drop-downs of the command bar's buttons.
    tools: ToolMenu,
}

impl Menus {
    /// Whether a popup menu is open.
    pub(super) fn popup_open(&self) -> bool {
        self.popup.is_some()
    }

    /// The open popup menu.
    pub(super) fn popup(&self) -> Option<&Entity<PopupMenu>> {
        self.popup.as_ref().map(|(menu, _, _)| menu)
    }

    /// The open popup menu at its place, drawn over the window.
    pub(super) fn popup_overlay(&self) -> Option<AnyElement> {
        self.popup.as_ref().map(|(menu, at, _)| menu::overlay(menu, *at).into_any_element())
    }

    pub(super) fn bar(&self) -> &MenuBarState {
        &self.bar
    }

    pub(super) fn bar_mut(&mut self) -> &mut MenuBarState {
        &mut self.bar
    }

    pub(super) fn tools(&self) -> &ToolMenu {
        &self.tools
    }

    pub(super) fn tools_mut(&mut self) -> &mut ToolMenu {
        &mut self.tools
    }

    /// Something of the menus lies over the window: the popup or a menu of the menu bar.
    pub(super) fn covers(&self) -> bool {
        self.popup.is_some() || self.bar.menu_open()
    }

    /// Drops every open menu (the window is gone: their entries hold the window in their closures).
    pub(super) fn close_all(&mut self) {
        self.popup = None;
        self.tools.close();
        self.bar.drop_menu();
    }

    /// Opens a popup menu at window position `at`; it closes itself when an entry is chosen or on a click outside.
    /// What cannot be chosen now is left out (`menu::prune`), and a menu left with nothing does not open.
    pub(super) fn open(&mut self, entries: Vec<MenuEntry>, at: Point<Pixels>, wcx: &mut WinCx<'_, '_>) {
        let entries = menu::prune(entries);
        if entries.is_empty() {
            return;
        }
        let menu = PopupMenu::open(entries, wcx.window, wcx.cx);
        let sub = wcx.cx.subscribe_in(&menu, wcx.window, |root, menu, _: &MenuEvent, window, cx| {
            // The chosen entry may have given the focus elsewhere (address bar, a dialog): it keeps it.
            let menu_focus = gpui::Focusable::focus_handle(menu.read(cx), cx);
            let refocus = menu_focus.contains_focused(window, cx) || window.focused(cx).is_none();
            root.with_part(menus::at, window, cx, |m, wcx| m.popup_closed(refocus, wcx));
        });
        self.popup = Some((menu, at, sub));
        wcx.request(WindowRequest::Notify);
    }

    /// The popup closed; `refocus`: the menu still had the keyboard, the list takes it back.
    fn popup_closed(&mut self, refocus: bool, wcx: &mut WinCx<'_, '_>) {
        if refocus {
            wcx.request(WindowRequest::FocusList);
        }
        self.popup = None;
        wcx.request(WindowRequest::Notify);
    }
}

impl CommandTarget for Menus {
    /// Its one command, Always show menu bar, is a setting's toggle the window runs.
    fn run(&mut self, _: Cmd, _: &mut WinCx<'_, '_>) {}

    fn enabled(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }

    fn checked(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }
}

pub(super) use super::bars::menus_at as at;
