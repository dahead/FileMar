//! Menu bar built from the command registry: one menu per [`Menu`], separators between groups, submenus, check
//! marks for toggles and the shortcut on the right. Menus without a ready command are not shown. Shown always
//! (setting) or after Alt / F10 (Explorer: pressing and releasing Alt alone toggles it).

use super::Root;
use crate::commands::{COMMANDS, Cmd, Command, Menu};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::menu::{MenuEntry, MenuEvent, PopupMenu};
use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, ModifiersChangedEvent, MouseButton,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, Window, anchored, deferred, div,
    prelude::FluentBuilder as _, px,
};

/// Menu bar state of a window.
#[derive(Default)]
pub struct MenuBarState {
    /// Shown with Alt/F10 while `always_show_menu` is off.
    pub open: bool,
    /// The open menu of the bar.
    pub menu: Option<(Menu, Entity<PopupMenu>, Subscription)>,
    /// Alt is down and nothing else happened since it was pressed.
    alt_alone: bool,
    alt_down: bool,
}

impl Root {
    pub(super) fn menu_bar_visible(&self, cx: &App) -> bool {
        Shared::get(cx).settings.always_show_menu || self.menu_bar.open
    }

    /// Alt pressed and released on its own toggles the menu bar.
    pub(super) fn modifiers_changed(&mut self, e: &ModifiersChangedEvent, _: &mut Window, cx: &mut Context<Self>) {
        let m = e.modifiers;
        let bar = &mut self.menu_bar;
        if m.alt && !bar.alt_down {
            bar.alt_alone = !m.control && !m.shift && !m.platform;
        } else if m.alt && (m.control || m.shift) {
            bar.alt_alone = false;
        } else if !m.alt && bar.alt_down {
            if bar.alt_alone {
                bar.open = !bar.open;
                cx.notify();
            }
            bar.alt_alone = false;
        }
        bar.alt_down = m.alt;
    }

    /// Any key or click while Alt is down means Alt was used for a shortcut, not to open the menu bar.
    pub(super) fn alt_used(&mut self) {
        self.menu_bar.alt_alone = false;
    }

    pub(super) fn menu_bar(&self, p: &Palette, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = div().flex().flex_none().items_center().h(px(m::MENU_BAR_HEIGHT)).px(px(4.0)).bg(p.layer);
        for menu in Menu::ALL {
            if !COMMANDS.iter().any(|c| c.shown() && c.menu == menu) {
                continue;
            }
            let open = self.menu_bar.menu.as_ref().filter(|(m, _, _)| *m == menu).map(|(_, e, _)| e.clone());
            let is_open = open.is_some();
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
                                root.open_bar_menu(menu, window, cx);
                            }
                            cx.notify();
                        }),
                    )
                    .on_hover(cx.listener(move |root, over: &bool, window, cx| {
                        // While a menu is open, moving to another title opens that one.
                        if *over && root.menu_bar.menu.as_ref().is_some_and(|(m, _, _)| *m != menu) {
                            root.open_bar_menu(menu, window, cx);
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

    pub(super) fn open_bar_menu(&mut self, menu: Menu, window: &mut Window, cx: &mut Context<Self>) {
        let entries = self.menu_entries(menu, window, cx);
        let popup = PopupMenu::open(entries, window, cx);
        let sub = cx.subscribe_in(&popup, window, |root, _, _: &MenuEvent, window, cx| {
            root.menu_bar.menu = None;
            if !Shared::get(cx).settings.always_show_menu {
                root.menu_bar.open = false;
            }
            root.focus_list(window, cx);
            cx.notify();
        });
        self.menu_bar.menu = Some((menu, popup, sub));
        cx.notify();
    }

    /// The entries of `menu`: its commands in table order, separators between groups, submenus.
    pub fn menu_entries(&self, menu: Menu, window: &Window, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let items: Vec<&Command> =
            COMMANDS.iter().filter(|c| c.shown() && c.menu == menu && !self.shell_entry_hidden(c.id)).collect();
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
                let mut entries: Vec<MenuEntry> =
                    items[i..end].iter().map(|c| self.command_entry(c.id, window, cx)).collect();
                let plugins = super::plugin_order_menu::submenu_entries(self, submenu, cx);
                if !plugins.is_empty() {
                    entries.push(MenuEntry::Separator);
                    entries.extend(plugins);
                }
                out.push(MenuEntry::Submenu { label: filemar_core::i18n::t(submenu).into(), entries });
                i = end;
                continue;
            }
            out.push(self.command_entry(item.id, window, cx));
            i += 1;
        }
        out.extend(self.menu_extras(menu, cx));
        out
    }

    /// A menu entry that runs `cmd`, with its shortcut, check mark and enabled state.
    pub fn command_entry(&self, cmd: Cmd, window: &Window, cx: &mut Context<Self>) -> MenuEntry {
        let entity = cx.entity();
        let command = Command::get(cmd);
        let mut entry = MenuEntry::item(command.text(), move |window, cx| {
            entity.update(cx, |root, cx| root.run_command(cmd, window, cx));
        })
        .shortcut(command.shortcut_label_in(self.second.is_some()))
        .enabled(self.command_enabled(cmd, cx));
        if let Some(on) = self.command_checked(cmd, window, cx) {
            entry = entry.checked(on);
        }
        entry
    }
}

/// The menu bar row, or nothing while it is hidden.
pub(super) fn slot(root: &Root, p: &Palette, window: &Window, cx: &mut Context<Root>) -> Option<AnyElement> {
    root.menu_bar_visible(cx).then(|| root.menu_bar(p, window, cx).into_any_element())
}
