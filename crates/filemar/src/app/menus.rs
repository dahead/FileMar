//! The window's menus as one part: the open popup menu (context menus, the navigation bar's drop-downs, the tab menus),
//! the menu bar's state and the command bar's drop-downs. The part opens and closes the popup, follows the menu bar's
//! keyboard, draws the command bar with its drop-downs and owns the commands Always show menu bar and the showing and
//! hiding of the command bar's groups. A menu's entries are built by functions over the window's
//! [`CommandStates`](super::command_state::CommandStates) (their enabled and checked states come from every part): the
//! part asks the window for them with a request, and the window hands them to the part.

use super::menu_bar::MenuBarState;
use super::menu_veil::MenuVeil;
use super::menus;
use super::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use super::toolbar::ToolMenu;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::widgets::context_press::ContextPress;
use filemar_core::navigation::Visibility;
use filemar_ui_base::theme::Palette;
use gpui::{AnyElement, App, Entity, IntoElement as _, Pixels, Point, Subscription};
use gpui_focus::{PreviousFocus, Restored};
use gpui_popup::{Layer, Placement};
use gpui_popup_menu::{MenuEntry, MenuEvent, PopupMenu, SubmenuKey};

pub(super) struct Menus {
    /// The open popup menu and where it is shown.
    popup: Option<(Entity<PopupMenu>, Point<Pixels>, Subscription)>,
    /// What a context menu lays over the window.
    veil: MenuVeil,
    bar: MenuBarState,
    /// The drop-downs of the command bar's buttons.
    tools: ToolMenu,
}

impl Menus {
    pub(super) fn new(cx: &mut App) -> Self {
        Menus { popup: None, veil: MenuVeil::default(), bar: Default::default(), tools: ToolMenu::new(cx) }
    }

    /// Whether a popup menu is open.
    pub(super) fn popup_open(&self) -> bool {
        self.popup.is_some()
    }

    /// The open popup menu.
    pub(super) fn popup(&self) -> Option<&Entity<PopupMenu>> {
        self.popup.as_ref().map(|(menu, _, _)| menu)
    }

    /// The open popup menu's submenu `key` gets `entries` (nothing happens when that menu is closed by now).
    pub(super) fn replace_submenu(&self, key: SubmenuKey, entries: Vec<MenuEntry>, cx: &mut App) {
        if let Some(menu) = self.popup() {
            menu.update(cx, |menu, cx| menu.replace_submenu(key, entries, cx));
        }
    }

    /// The open popup menu at its place, drawn over the window; a child of the window's root.
    pub(super) fn popup_overlay(&self, cx: &App) -> Option<AnyElement> {
        self.popup.as_ref().map(|(menu, at, _)| PopupMenu::placed(menu, Placement::At(*at), cx).into_any_element())
    }

    /// The veil of a context menu over the window; a child of the window's root right before
    /// [`Self::popup_overlay`], so that the menu lies over it.
    pub(super) fn veil_overlay(&self, p: &'static Palette, cx: &App) -> Option<AnyElement> {
        self.veil.overlay(p, cx)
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
    /// What cannot be chosen now is left out (`gpui_popup_menu::prune`), and a menu left with nothing does not open.
    pub(super) fn open(&mut self, entries: Vec<MenuEntry>, at: Point<Pixels>, wcx: &mut WinCx<'_, '_>) {
        if self.show(entries, at, wcx) {
            self.veil.lift(wcx.cx);
        }
    }

    /// Opens a context menu like [`Self::open`]; the window recedes behind it and what it is about.
    pub(super) fn open_context(&mut self, entries: Vec<MenuEntry>, press: ContextPress, wcx: &mut WinCx<'_, '_>) {
        if self.show(entries, press.at, wcx) {
            self.veil.lay(press.about, wcx.cx);
        }
    }

    /// Opens a popup menu; returns whether it has an entry that can be chosen, so that it opened.
    fn show(&mut self, entries: Vec<MenuEntry>, at: Point<Pixels>, wcx: &mut WinCx<'_, '_>) -> bool {
        let entries = gpui_popup_menu::prune(entries);
        if entries.is_empty() {
            return false;
        }
        let previous = PreviousFocus::remember(wcx.window, wcx.cx);
        let menu = PopupMenu::open(entries, Layer::WINDOW, wcx.window, wcx.cx);
        let sub = wcx.cx.subscribe_in(&menu, wcx.window, move |root, menu, _: &MenuEvent, window, cx| {
            // The element the menu opened over gets the keyboard back (the list when that is gone); the chosen
            // entry may have given it elsewhere (address bar, a dialog), which keeps it.
            let menu_focus = gpui::Focusable::focus_handle(menu.read(cx), cx);
            let restored = previous.restore(&menu_focus, window, cx);
            root.with_part(menus::at, window, cx, |m, wcx| m.popup_closed(restored, wcx));
        });
        self.popup = Some((menu, at, sub));
        wcx.request(WindowRequest::Notify);
        true
    }

    /// The popup closed and the keyboard went where `restored` says; the list takes it when nothing else could.
    fn popup_closed(&mut self, restored: Restored, wcx: &mut WinCx<'_, '_>) {
        if restored == Restored::Gone {
            wcx.request(WindowRequest::FocusList);
        }
        self.popup = None;
        self.veil.lift(wcx.cx);
        wcx.request(WindowRequest::Notify);
    }
}

impl CommandTarget for Menus {
    /// Shows or hides a group of the command bar in every window. Always show menu bar is a setting's toggle the
    /// window runs.
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        if let Cmd::ToolbarGroup(group) = cmd {
            SettingsStore::change(wcx.cx, |s| {
                let toolbar = &mut s.layout.toolbar;
                toolbar.set_visibility(group, toolbar.visibility(group).toggled());
            });
        }
    }

    fn enabled(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }

    fn checked(&self, cmd: Cmd, _: WinRead<'_>, cx: &App) -> Option<bool> {
        match cmd {
            Cmd::ToolbarGroup(group) => {
                Some(SettingsStore::read(cx).layout.toolbar.visibility(group) == Visibility::Shown)
            }
            _ => None,
        }
    }
}

pub(super) use super::bars::menus_at as at;
