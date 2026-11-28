//! Menu bar built from the command registry: one menu per [`Menu`], separators between groups, submenus, check
//! marks for toggles and the shortcut on the right. Menus without a ready command are not shown. Shown always
//! (setting) or after Alt / F10 (Explorer: pressing and releasing Alt alone toggles it).
//!
//! Alt alone or F10 also give the bar the keyboard (Windows): the first title is highlighted, Left / Right move along
//! the titles, Down / Up / Enter / Space open the menu, Esc or Alt / F10 again leave the bar. In an open menu Left /
//! Right open the neighboring menu, and Esc closes it but keeps its title highlighted (Explorer): a second Esc leaves
//! the bar. A click or a switch to another window while Alt is down means Alt was not pressed alone.

use super::Root;
use crate::commands::key::Key;
use crate::commands::{COMMANDS, Cmd, Command, Menu};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::menu::{MenuEntry, MenuEvent, PopupMenu};
use crate::widgets::menu_fold as fold;
use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers,
    ModifiersChangedEvent, MouseButton, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription,
    Window, anchored, deferred, div, prelude::FluentBuilder as _, px,
};

/// Menu bar state of a window.
#[derive(Default)]
pub(super) struct MenuBarState {
    /// Shown with Alt/F10 while `always_show_menu` is off.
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
    fn visible(&self, cx: &App) -> bool {
        Shared::get(cx).settings().always_show_menu || self.open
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
        let mut bar = div().flex().flex_none().items_center().h(px(m::MENU_BAR_HEIGHT)).px(px(4.0)).bg(p.layer);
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
                            cx.stop_propagation();
                            if root.menu_bar.menu.as_ref().is_some_and(|(m, _, _)| *m == menu) {
                                root.menu_bar.menu = None;
                                root.focus_list(window, cx);
                            } else {
                                root.open_bar_menu(menu, false, window, cx);
                            }
                            cx.notify();
                        }),
                    )
                    .on_hover(cx.listener(move |root, over: &bool, window, cx| {
                        // While a menu is open, moving to another title opens that one.
                        if *over && root.menu_bar.menu.as_ref().is_some_and(|(m, _, _)| *m != menu) {
                            root.open_bar_menu(menu, false, window, cx);
                        }
                    }))
                    .child(menu.label())
                    .children(open.map(|entity| {
                        div()
                            .absolute()
                            .top(px(m::MENU_BAR_HEIGHT - 4.0))
                            .left_0()
                            .child(deferred(anchored().snap_to_window().child(entity)).with_priority(1))
                    })),
            );
        }
        let _ = window;
        bar
    }
}

impl Root {
    /// Alt pressed and released on its own gives the menu bar the keyboard (or takes it back).
    pub(super) fn modifiers_changed(&mut self, e: &ModifiersChangedEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Alt alone does nothing while a dialog or an overlay is open (they are modal).
        if self.is_modal() {
            self.menu_bar.alt_reset(window);
            return;
        }
        if self.menu_bar.track_alt(e.modifiers) {
            self.toggle_bar_keyboard(window, cx);
        }
    }

    /// Alt alone or F10: the bar takes the keyboard with its first title highlighted, or gives it back.
    pub(super) fn toggle_bar_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu_bar.keyboard.is_some() || self.menu_bar.menu.is_some() {
            self.leave_bar(window, cx);
            return;
        }
        self.menu_bar.open = true;
        self.menu_bar.keyboard = bar_menus().next();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The bar gives the keyboard back to the file list (and hides unless it is always shown).
    fn leave_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu_bar.keyboard = None;
        self.menu_bar.menu = None;
        if !Shared::get(cx).settings().always_show_menu {
            self.menu_bar.open = false;
        }
        self.focus_list(window, cx);
        cx.notify();
    }

    /// Keys while the bar has the keyboard; `false`: not the bar's (a shortcut leaves the bar and runs).
    pub(super) fn menu_bar_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(menu) = self.menu_bar.keyboard else { return false };
        if !self.focus.is_focused(window) {
            self.menu_bar.keyboard = None;
            return false;
        }
        let m = e.keystroke.modifiers;
        if m.control || m.alt || m.platform {
            self.leave_bar(window, cx);
            return false;
        }
        match Key::of(&e.keystroke) {
            Some(Key::ArrowLeft | Key::ArrowRight) => {
                self.menu_bar.keyboard = Some(bar_neighbor(menu, Key::of(&e.keystroke) == Some(Key::ArrowRight)));
                cx.notify();
            }
            Some(Key::ArrowDown | Key::ArrowUp | Key::Enter | Key::Space) => self.open_bar_menu(menu, true, window, cx),
            Some(Key::Escape | Key::F10) => self.leave_bar(window, cx),
            Some(Key::Tab) => {}
            _ => {
                self.leave_bar(window, cx);
                return false;
            }
        }
        cx.stop_propagation();
        true
    }

    /// Opens `menu` of the bar; `keyboard`: with its first entry highlighted.
    pub(super) fn open_bar_menu(&mut self, menu: Menu, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let entries = self.menu_entries(menu, window, cx);
        let popup = PopupMenu::open(entries, window, cx);
        popup.update(cx, |popup, cx| {
            popup.set_neighbors();
            if keyboard {
                popup.highlight_first(cx);
            }
        });
        let sub = cx.subscribe_in(&popup, window, move |root, _, e: &MenuEvent, window, cx| match e {
            MenuEvent::Neighbor(next) => root.open_bar_menu(bar_neighbor(menu, *next), true, window, cx),
            MenuEvent::Escape => {
                root.menu_bar.menu = None;
                root.menu_bar.open = true;
                root.menu_bar.keyboard = Some(menu);
                window.focus(&root.focus, cx);
                cx.notify();
            }
            _ => {
                root.menu_bar.menu = None;
                if !Shared::get(cx).settings().always_show_menu {
                    root.menu_bar.open = false;
                }
                root.focus_list(window, cx);
                cx.notify();
            }
        });
        self.menu_bar.keyboard = None;
        self.menu_bar.menu = Some((menu, popup, sub));
        cx.notify();
    }

    /// The entries of `menu`: its commands in table order, separators between groups, submenus; what cannot run now
    /// is left out (`menu::prune`).
    pub(crate) fn menu_entries(&self, menu: Menu, window: &Window, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let items: Vec<&Command> = COMMANDS.iter().filter(|c| c.shown() && c.menu == menu).collect();
        let mut out = Vec::with_capacity(items.len() + 8);
        let mut last_group = None;
        let mut i = 0;
        while i < items.len() {
            let item = items[i];
            if last_group.is_some_and(|g| g != item.group) {
                out.push(MenuEntry::Separator);
            }
            last_group = Some(item.group);
            if let Some(submenu) = item.submenu {
                let end = i + items[i..].iter().take_while(|c| c.submenu == Some(submenu)).count();
                // The tags are the user's: their submenu is built from the tag list.
                if submenu == filemar_i18n::tr_mark!("common.tags") {
                    out.push(super::tagging::tags_menu(self, &cx.entity(), cx));
                    i = end;
                    continue;
                }
                let entry = fold::submenu(submenu, &items[i..end], |c| self.command_entry(c.id, window, cx));
                out.push(entry);
                i = end;
                continue;
            }
            // "New shell ▸" / "New shell tab ▸" list the detected shells (until they are known: the plain command).
            let shells = match item.id {
                Cmd::NewShell => self.new_shell_submenu(false, cx),
                Cmd::NewShellTab => self.new_shell_submenu(true, cx),
                _ => None,
            };
            out.push(shells.unwrap_or_else(|| self.command_entry(item.id, window, cx)));
            i += 1;
        }
        out.extend(self.menu_extras(menu, cx));
        crate::widgets::menu::prune(out)
    }

    /// A menu entry that runs `cmd`, with its shortcut, check mark and enabled state.
    pub(crate) fn command_entry(&self, cmd: Cmd, window: &Window, cx: &mut Context<Self>) -> MenuEntry {
        let entity = cx.entity();
        let command = Command::get(cmd);
        let mut entry = MenuEntry::item(command.text(), move |window, cx| {
            entity.update(cx, |root, cx| root.run_command(cmd, window, cx));
        })
        .shortcut(crate::commands::keymap::shortcut_label(command.id, cx))
        .enabled(self.command_enabled(cmd, cx));
        if let Some(on) = self.command_checked(cmd, window, cx) {
            entry = entry.checked(on);
        }
        if let Some(color) = cmd.folder_color() {
            entry = entry.dot(crate::tabs::menu::rgb(color));
        }
        entry
    }
}

/// The menu bar row, or nothing while it is hidden.
pub(super) fn slot(root: &Root, p: &Palette, window: &Window, cx: &mut Context<Root>) -> Option<AnyElement> {
    root.menu_bar.visible(cx).then(|| root.menu_bar.bar(p, window, cx).into_any_element())
}

/// The menus shown in the bar, in order.
fn bar_menus() -> impl Iterator<Item = Menu> {
    Menu::ALL.into_iter().filter(|&menu| COMMANDS.iter().any(|c| c.shown() && c.menu == menu))
}

/// The menu `step` places after (`+1`) or before (`-1`) `menu` in the bar, wrapping around.
fn bar_neighbor(menu: Menu, next: bool) -> Menu {
    let menus: Vec<Menu> = bar_menus().collect();
    let n = menus.len().max(1);
    let i = menus.iter().position(|&m| m == menu).unwrap_or(0);
    menus.get(if next { (i + 1) % n } else { (i + n - 1) % n }).copied().unwrap_or(menu)
}
