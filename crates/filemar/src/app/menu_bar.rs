//! Menu bar built from the command registry: one menu per [`Menu`], separators between groups, submenus, check
//! marks for toggles and the shortcut on the right. On a Mac the system's menu bar shows the same rows ([`rows`],
//! `system_menu`) and the window has none. Menus without a ready command are not shown. Shown always
//! (setting) or after Alt / F10 (Explorer: pressing and releasing Alt alone toggles it); while only shell tabs are
//! shown, only after Alt / F10 (F10 goes to a focused shell, so there it is Alt alone).
//!
//! Alt alone or F10 also give the bar the keyboard (Windows): the first title is highlighted, Left / Right move along
//! the titles, Down / Up / Enter / Space open the menu, Esc or Alt / F10 again leave the bar. In an open menu Left /
//! Right open the neighboring menu, and Esc closes it but keeps its title highlighted (Explorer): a second Esc leaves
//! the bar. A click or a switch to another window while Alt is down means Alt was not pressed alone.

use super::Root;
use super::bar_mode::BarMode;
use super::command_state::CommandStates;
use super::menu_request::OpenedBy;
use super::menu_row::{MenuChoice, MenuRow};
use super::menus;
use super::menus::Menus;
use super::part::{MenuRequest, WinCx, WindowRequest};
use super::terminal_actions::ShellTarget;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{COMMANDS, Cmd, Command, Menu, Submenu};
use crate::widgets::dropdown::below;
use filemar_core::keys::Key;
use filemar_core::settings::ColumnId;
use filemar_core::step::Step;
use filemar_platform::MenuBarPlace;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers, MouseButton,
    ParentElement as _, Pixels, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_popup::Layer;
use gpui_popup_menu::{Direction, MenuEntry, MenuEvent, PopupMenu};

/// Whether the window shows the menu bar (else the system does).
fn in_window() -> bool {
    filemar_platform::current().capabilities().menu_bar == MenuBarPlace::Window
}

/// Menu bar state of a window.
#[derive(Default)]
pub(super) struct MenuBarState {
    /// Opened with Alt / F10 (shown even while `always_show_menu` is off, or in a window of shell tabs alone).
    open: bool,
    /// The open menu of the bar.
    menu: Option<(Menu, Entity<PopupMenu>, Subscription)>,
    /// The bar has the keyboard (after Alt or F10, no menu open): this title is highlighted.
    keyboard: Option<Menu>,
    /// Alt is down and nothing else happened since it was pressed.
    alt_alone: bool,
    alt_down: bool,
}

impl MenuBarState {
    /// Shown in a window with the bars of `bar_mode`.
    fn visible(&self, bar_mode: BarMode, cx: &App) -> bool {
        in_window() && bar_mode.menu_bar(self.open, SettingsStore::read(cx).appearance.always_show_menu)
    }

    /// Follows the Alt key; true when Alt was just released after being pressed on its own.
    fn track_alt(&mut self, m: Modifiers) -> bool {
        let mut toggle = false;
        if m.alt && !self.alt_down {
            self.alt_alone = !m.control && !m.shift && !m.platform;
        } else if m.alt && (m.control || m.shift) {
            self.alt_alone = false;
        } else if !m.alt && self.alt_down {
            toggle = self.alt_alone;
            self.alt_alone = false;
        }
        self.alt_down = m.alt;
        toggle
    }

    /// Any key or click while Alt is down means Alt was used for a shortcut, not to open the menu bar.
    pub(super) fn alt_used(&mut self) {
        self.alt_alone = false;
    }

    /// The window was activated or deactivated: an Alt pressed before (Alt+Tab) is not "Alt alone".
    pub(super) fn alt_reset(&mut self, window: &Window) {
        self.alt_alone = false;
        self.alt_down = window.modifiers().alt;
    }

    /// A click leaves the bar's keyboard mode.
    pub(super) fn leave_keyboard(&mut self) {
        self.keyboard = None;
    }

    /// A menu of the bar is open.
    pub(super) fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    /// Drops the open menu (the window closes).
    pub(super) fn drop_menu(&mut self) {
        self.menu = None;
    }

    /// Esc hides the bar shown with Alt / F10; false while it is not shown that way.
    pub(super) fn hide(&mut self) -> bool {
        std::mem::replace(&mut self.open, false)
    }

    /// The bar with its titles and the open menu under its title.
    fn bar(&self, p: &Palette, window: &Window, cx: &mut Context<Root>) -> impl IntoElement {
        let mut bar = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(m::MENU_BAR_HEIGHT))
            .px(px(4.0))
            .dress(&p.surface(Part::Bar, State::Rest));
        for menu in bar_menus() {
            let open = self.menu.as_ref().filter(|(m, _, _)| *m == menu).map(|(_, e, _)| e.clone());
            let is_open = open.is_some() || self.keyboard == Some(menu);
            bar = bar.child(
                div()
                    .id(menu.label())
                    .relative()
                    .flex()
                    .items_center()
                    .h(px(m::MENU_BAR_HEIGHT - 4.0))
                    .px(px(10.0))
                    .rounded(px(m::RADIUS_CONTROL as f32))
                    .when(is_open, |d| d.bg(mix(p.layer, p.text, 0.08)))
                    .hover(|s| s.bg(mix(p.layer, p.text, 0.06)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |root, _, window, cx| {
                            root.with_part(menus::at, window, cx, |m, wcx| m.bar_title_pressed(menu, wcx));
                        }),
                    )
                    .on_hover(cx.listener(move |root, over: &bool, window, cx| {
                        if *over {
                            root.with_part(menus::at, window, cx, |m, wcx| m.bar_title_hovered(menu, wcx));
                        }
                    }))
                    .child(menu.label())
                    .children(open.map(|entity| PopupMenu::placed(&entity, below(Pixels::ZERO), cx))),
            );
        }
        let _ = window;
        bar
    }
}

impl Menus {
    /// Alt pressed and released on its own gives the menu bar the keyboard (or takes it back); `modal`: a dialog or
    /// an overlay is open, where Alt alone does nothing.
    pub(super) fn modifiers_changed(&mut self, modifiers: Modifiers, modal: bool, wcx: &mut WinCx<'_, '_>) {
        if modal || !in_window() {
            self.bar_mut().alt_reset(wcx.window);
            return;
        }
        if self.bar_mut().track_alt(modifiers) {
            self.toggle_bar_keyboard(wcx);
        }
    }

    /// Alt alone or F10: the bar takes the keyboard with its first title highlighted, or gives it back.
    pub(super) fn toggle_bar_keyboard(&mut self, wcx: &mut WinCx<'_, '_>) {
        if self.bar().keyboard.is_some() || self.bar().menu.is_some() {
            self.leave_bar(wcx);
            return;
        }
        let bar = self.bar_mut();
        bar.open = true;
        bar.keyboard = bar_menus().next();
        wcx.request(WindowRequest::FocusMenuBar);
        wcx.request(WindowRequest::Notify);
    }

    /// The bar gives the keyboard back to the file list (and hides unless it is always shown).
    fn leave_bar(&mut self, wcx: &mut WinCx<'_, '_>) {
        let bar = self.bar_mut();
        bar.keyboard = None;
        bar.menu = None;
        bar.open = false;
        wcx.request(WindowRequest::FocusList);
        wcx.request(WindowRequest::Notify);
    }

    /// Keys while the bar has the keyboard (`focused`: the window's own focus handle has it); `false`: not the bar's
    /// (a shortcut leaves the bar and runs).
    pub(super) fn bar_key(&mut self, e: &KeyDownEvent, focused: bool, wcx: &mut WinCx<'_, '_>) -> bool {
        let Some(menu) = self.bar().keyboard else { return false };
        if !focused {
            self.bar_mut().keyboard = None;
            return false;
        }
        let m = e.keystroke.modifiers;
        if m.control || m.alt || m.platform {
            self.leave_bar(wcx);
            return false;
        }
        match Key::of(&e.keystroke) {
            Some(Key::ArrowLeft | Key::ArrowRight) => {
                let step = if Key::of(&e.keystroke) == Some(Key::ArrowRight) { Step::Next } else { Step::Previous };
                self.bar_mut().keyboard = Some(bar_neighbor(menu, step));
                wcx.request(WindowRequest::Notify);
            }
            Some(Key::ArrowDown | Key::ArrowUp | Key::Enter | Key::Space) => {
                wcx.request(WindowRequest::Menu(MenuRequest::Bar(menu, OpenedBy::Keyboard)))
            }
            Some(Key::Escape | Key::F10) => self.leave_bar(wcx),
            Some(Key::Tab) => {}
            _ => {
                self.leave_bar(wcx);
                return false;
            }
        }
        wcx.cx.stop_propagation();
        true
    }

    /// Opens `menu` of the bar with `entries` (the window built them, [`menu_entries`]); opened by the keyboard,
    /// with its first entry highlighted.
    pub(super) fn open_bar(&mut self, menu: Menu, entries: Vec<MenuEntry>, by: OpenedBy, wcx: &mut WinCx<'_, '_>) {
        let popup = PopupMenu::open(entries, Layer::WINDOW, wcx.window, wcx.cx);
        popup.update(wcx.cx, |popup, cx| {
            popup.set_bar_menu();
            if by == OpenedBy::Keyboard {
                popup.highlight_first(cx);
            }
        });
        let sub = wcx.cx.subscribe_in(&popup, wcx.window, move |root, _, e: &MenuEvent, window, cx| {
            root.with_part(menus::at, window, cx, |m, wcx| m.bar_menu_event(menu, e, wcx));
        });
        let bar = self.bar_mut();
        bar.keyboard = None;
        bar.menu = Some((menu, popup, sub));
        wcx.request(WindowRequest::Notify);
    }

    /// An event of the bar's open `menu`: a neighbor to open, Esc (the title stays highlighted), or the menu closed.
    fn bar_menu_event(&mut self, menu: Menu, e: &MenuEvent, wcx: &mut WinCx<'_, '_>) {
        match e {
            MenuEvent::Neighbor(direction) => {
                let neighbor = bar_neighbor(menu, step_of(*direction));
                wcx.request(WindowRequest::Menu(MenuRequest::Bar(neighbor, OpenedBy::Keyboard)))
            }
            MenuEvent::Escape => {
                let bar = self.bar_mut();
                bar.menu = None;
                bar.open = true;
                bar.keyboard = Some(menu);
                wcx.request(WindowRequest::FocusMenuBar);
                wcx.request(WindowRequest::Notify);
            }
            _ => {
                let bar = self.bar_mut();
                bar.menu = None;
                bar.open = false;
                wcx.request(WindowRequest::FocusList);
                wcx.request(WindowRequest::Notify);
            }
        }
    }

    /// A click on `menu`'s title: closes its open menu, or opens it.
    fn bar_title_pressed(&mut self, menu: Menu, wcx: &mut WinCx<'_, '_>) {
        wcx.cx.stop_propagation();
        if self.bar().menu.as_ref().is_some_and(|(m, _, _)| *m == menu) {
            self.bar_mut().menu = None;
            wcx.request(WindowRequest::FocusList);
        } else {
            wcx.request(WindowRequest::Menu(MenuRequest::Bar(menu, OpenedBy::Pointer)));
        }
        wcx.request(WindowRequest::Notify);
    }

    /// The pointer came onto `menu`'s title: while another menu is open, that one opens.
    fn bar_title_hovered(&mut self, menu: Menu, wcx: &mut WinCx<'_, '_>) {
        if self.bar().menu.as_ref().is_some_and(|(m, _, _)| *m != menu) {
            wcx.request(WindowRequest::Menu(MenuRequest::Bar(menu, OpenedBy::Pointer)));
        }
    }
}

/// The rows of `menu`: its commands `wanted` keeps, in table order, with separators between groups, submenus and what
/// is found at runtime. "Sort by" lists `columns`.
pub(super) fn rows(
    menu: Menu,
    columns: &[ColumnId],
    wanted: impl Fn(Cmd) -> bool,
    cx: &App,
) -> Vec<MenuRow<MenuChoice>> {
    let items: Vec<&Command> = COMMANDS.iter().filter(|c| c.shown() && c.menu == menu && wanted(c.id)).collect();
    let mut out = Vec::with_capacity(items.len() + 8);
    let mut last_group = None;
    let mut i = 0;
    while i < items.len() {
        let item = items[i];
        if last_group.is_some_and(|g| g != item.group) {
            out.push(MenuRow::Separator);
        }
        last_group = Some(item.group);
        if let Some(submenu) = item.submenu {
            let end = i + items[i..].iter().take_while(|c| c.submenu == Some(submenu)).count();
            out.push(match submenu {
                // The tags are the user's: their submenu is built from the tag list.
                Submenu::Tags => super::tagging::tags_row(cx),
                Submenu::SortBy => submenu_row(submenu, &super::sort_menu::with_columns(&items[i..end], columns), cx),
                _ => submenu_row(submenu, &items[i..end], cx),
            });
            i = end;
            continue;
        }
        // "New shell ▸" / "New shell tab ▸" list the detected shells (until they are known: the plain command).
        let shells = match item.id {
            Cmd::NewShell => super::menu_extras::new_shell_row(ShellTarget::Pane, cx),
            Cmd::NewShellTab => super::menu_extras::new_shell_row(ShellTarget::Tab, cx),
            _ => None,
        };
        out.push(shells.map_or_else(|| MenuRow::command(item, cx), MenuRow::from));
        i += 1;
    }
    out.extend(super::menu_extras::extras(menu, cx).into_iter().map(MenuRow::from));
    out
}

/// `submenu` with its commands `cmds`, a separator where their part changes.
fn submenu_row(submenu: Submenu, cmds: &[&Command], cx: &App) -> MenuRow<MenuChoice> {
    let mut rows = Vec::with_capacity(cmds.len() + 2);
    for (i, c) in cmds.iter().enumerate() {
        if i > 0 && cmds[i - 1].part != c.part {
            rows.push(MenuRow::Separator);
        }
        rows.push(MenuRow::command(c, cx));
    }
    MenuRow::submenu(submenu.text(), rows)
}

/// The entries of `menu`, without icons; what cannot run now is left out (`gpui_popup_menu::prune`).
pub(super) fn menu_entries(menu: Menu, states: &CommandStates<'_>, cx: &App) -> Vec<MenuEntry> {
    let columns = super::sort_menu::columns(states.read(), cx);
    let entries = rows(menu, &columns, |_| true, cx).into_iter().map(|row| states.row_entry(row, cx).without_icons());
    gpui_popup_menu::prune(entries.collect())
}

/// The menu bar row, or nothing while it is hidden.
pub(super) fn slot(
    root: &Root,
    bar_mode: BarMode,
    p: &Palette,
    window: &Window,
    cx: &mut Context<Root>,
) -> Option<AnyElement> {
    let bar = root.bars.menus().bar();
    bar.visible(bar_mode, cx).then(|| bar.bar(p, window, cx).into_any_element())
}

/// The menus shown in the bar, in order.
fn bar_menus() -> impl Iterator<Item = Menu> {
    Menu::ALL.into_iter().filter(|&menu| COMMANDS.iter().any(|c| c.shown() && c.menu == menu))
}

/// The menu one `step` from `menu` in the bar, wrapping around.
/// The step along the bar a menu's Left or Right asks for.
fn step_of(direction: Direction) -> Step {
    match direction {
        Direction::Previous => Step::Previous,
        Direction::Next => Step::Next,
    }
}

fn bar_neighbor(menu: Menu, step: Step) -> Menu {
    let menus: Vec<Menu> = bar_menus().collect();
    let i = menus.iter().position(|&m| m == menu).unwrap_or(0);
    menus.get(step.wrapping(i, menus.len().max(1))).copied().unwrap_or(menu)
}
