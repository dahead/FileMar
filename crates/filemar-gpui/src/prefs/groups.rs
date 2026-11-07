//! Tab groups page: the groups of all windows in tab bar order – name, color, order, move to another or a new
//! window, ungroup, close – and a new group with a tab of the current folder. The page works through a
//! [`GroupHost`] the window provides (the tabs port fills it; [`MockGroups`] stands in until then), so every change
//! shows in the tab bars at once.

use super::SettingsDialog;
use super::rows::Rows;
use crate::theme::metrics as m;
use crate::widgets::controls::{rgb, small_button, swatch};
use crate::widgets::dropdown::menu_button;
use crate::widgets::menu::MenuEntry;
use crate::widgets::{InputEvent, TextInput, Tooltip, button, text_field};
use filemar_core::folder_colors::{PALETTE, Rgb};
use filemar_core::i18n::t;
use filemar_core::tf;
use gpui::{
    App, AppContext as _, Context, Entity, FontWeight, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, px,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub struct GroupInfo {
    pub id: String,
    pub name: String,
    pub color: Rgb,
    /// Member tabs.
    pub tabs: usize,
}

/// One window of this or another filemar process.
#[derive(Clone, Debug)]
pub struct WindowInfo {
    pub id: String,
    /// Title of the window (its active tab).
    pub title: String,
    pub tabs: usize,
    /// Groups in tab bar order (empty for windows of other processes: groups can only move there).
    pub groups: Vec<GroupInfo>,
    /// The window the settings are open in.
    pub own: bool,
}

/// A change of a group.
#[derive(Clone, Debug)]
pub enum GroupCmd {
    Rename(String, String),
    Recolor(String, Rgb),
    /// Move the group one place up (`true`) or down in its window.
    Reorder(String, bool),
    MoveToNewWindow(String),
    /// Move the group to the window with this id.
    MoveToWindow(String, String),
    /// Dissolve the group; its tabs stay open.
    Ungroup(String),
    /// Close the group with its tabs.
    Close(String),
    /// A new tab of the current folder in a new group, in the own window.
    NewGroup,
}

/// What the groups page needs from the windows. `windows` lists all windows (this one marked `own`); `apply` carries
/// out a command in window `window` (an id from `windows`).
pub trait GroupHost {
    fn windows(&self, cx: &App) -> Vec<WindowInfo>;
    fn apply(&self, window: &str, cmd: GroupCmd, cx: &mut App);
}

/// A stand-in host for the port: one window whose groups live in memory.
pub struct MockGroups {
    windows: RefCell<Vec<WindowInfo>>,
    next: RefCell<u32>,
}

impl MockGroups {
    pub fn shared(window_id: &str, tabs: usize) -> Rc<dyn GroupHost> {
        let own = WindowInfo { id: window_id.to_owned(), title: String::new(), tabs, groups: Vec::new(), own: true };
        Rc::new(MockGroups { windows: RefCell::new(vec![own]), next: RefCell::new(1) })
    }
}

impl GroupHost for MockGroups {
    fn windows(&self, _: &App) -> Vec<WindowInfo> {
        self.windows.borrow().clone()
    }

    fn apply(&self, window: &str, cmd: GroupCmd, _: &mut App) {
        let mut windows = self.windows.borrow_mut();
        let Some(w) = windows.iter_mut().find(|w| w.id == window) else { return };
        let find = |groups: &[GroupInfo], id: &str| groups.iter().position(|g| g.id == id);
        match cmd {
            GroupCmd::Rename(id, name) => {
                find(&w.groups, &id).into_iter().for_each(|i| w.groups[i].name = name.clone())
            }
            GroupCmd::Recolor(id, color) => find(&w.groups, &id).into_iter().for_each(|i| w.groups[i].color = color),
            GroupCmd::Reorder(id, up) => {
                if let Some(i) = find(&w.groups, &id) {
                    let j = if up { i.saturating_sub(1) } else { (i + 1).min(w.groups.len() - 1) };
                    w.groups.swap(i, j);
                }
            }
            GroupCmd::Ungroup(id)
            | GroupCmd::Close(id)
            | GroupCmd::MoveToNewWindow(id)
            | GroupCmd::MoveToWindow(id, _) => w.groups.retain(|g| g.id != id),
            GroupCmd::NewGroup => {
                let mut next = self.next.borrow_mut();
                let color = PALETTE[*next as usize % PALETTE.len()].1;
                w.groups.push(GroupInfo { id: format!("mock-{next}"), name: String::new(), color, tabs: 1 });
                w.tabs += 1;
                *next += 1;
            }
        }
    }
}

/// Name fields being edited, by group id (the tab bar shows each keystroke).
#[derive(Default)]
pub struct GroupsPage {
    names: HashMap<String, (Entity<TextInput>, Subscription)>,
}

impl GroupsPage {
    pub fn rows(
        &mut self,
        r: &mut Rows,
        host: Rc<dyn GroupHost>,
        window: &mut Window,
        cx: &mut Context<SettingsDialog>,
    ) {
        let p = r.p;
        r.section(t("Groups of all windows"));
        let windows = host.windows(cx);
        let several = windows.len() > 1;
        let label = |n: usize| if several { tf!("Window {}", n + 1) } else { String::new() };
        if windows.iter().all(|w| w.groups.is_empty()) && r.visible(&[t("No tab groups yet.")]) {
            r.add(div().text_color(p.text_secondary).child(t("No tab groups yet.")));
        }
        for (n, w) in windows.iter().enumerate() {
            if w.groups.is_empty() {
                continue;
            }
            if several && r.visible(&[&label(n), &w.title]) {
                let mut head = format!("{}  ·  {}", label(n), w.title);
                if w.own {
                    head.push_str(&format!("  ({})", t("this window")));
                }
                r.add(div().pt(px(4.0)).font_weight(FontWeight::SEMIBOLD).child(head));
            }
            for (k, group) in w.groups.iter().enumerate() {
                if !r.visible(&[&group.name, t("Group")]) {
                    continue;
                }
                let name = self.name_field(group, &w.id, host.clone(), window, cx);
                let cmd = |c: GroupCmd| {
                    let (host, wid) = (host.clone(), w.id.clone());
                    move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                        host.apply(&wid, c.clone(), cx);
                        cx.refresh_windows();
                    }
                };
                let mut colors = div().flex().items_center().gap(px(0.0));
                for (ci, (color_name, color)) in PALETTE.into_iter().enumerate() {
                    colors = colors.child(
                        swatch(
                            gpui::SharedString::from(format!("{}-c{ci}", group.id)),
                            rgb(color),
                            14.0,
                            group.color == color,
                            p,
                        )
                        .tooltip(Tooltip::text(t(color_name)))
                        .on_click(cmd(GroupCmd::Recolor(group.id.clone(), color))),
                    );
                }
                r.add(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().size(px(12.0)).rounded(px(6.0)).bg(rgb(group.color)))
                        .child(text_field(&name, p, window, cx).w(px(200.0)))
                        .child(colors),
                );
                let gid = group.id.clone();
                let tabs_text = if group.tabs == 1 { t("1 tab").to_owned() } else { tf!("{} tabs", group.tabs) };
                let (first, last) = (k == 0, k + 1 == w.groups.len());
                let up = small_button(gpui::SharedString::from(format!("{gid}-up")), "↑", !first, p)
                    .tooltip(Tooltip::text(t("Move up")));
                let down = small_button(gpui::SharedString::from(format!("{gid}-down")), "↓", !last, p)
                    .tooltip(Tooltip::text(t("Move down")));
                let up = if first { up } else { up.on_click(cmd(GroupCmd::Reorder(gid.clone(), true))) };
                let down = if last { down } else { down.on_click(cmd(GroupCmd::Reorder(gid.clone(), false))) };
                let move_menu = self.move_menu(r, group, w, &windows, host.clone(), cx);
                r.add(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .pl(px(20.0))
                        .pb(px(6.0))
                        .child(
                            div()
                                .text_size(px(m::FONT_SMALL))
                                .text_color(p.text_secondary)
                                .pr(px(8.0))
                                .child(tabs_text),
                        )
                        .child(up)
                        .child(down)
                        .child(move_menu)
                        .child(
                            small_button(gpui::SharedString::from(format!("{gid}-ungroup")), t("Ungroup"), true, p)
                                .tooltip(Tooltip::text(t("The tabs stay open")))
                                .on_click(cmd(GroupCmd::Ungroup(gid.clone()))),
                        )
                        .child(
                            small_button(gpui::SharedString::from(format!("{gid}-close")), t("Close group"), true, p)
                                .tooltip(Tooltip::text(t("Closes its tabs as well")))
                                .on_click(cmd(GroupCmd::Close(gid.clone()))),
                        ),
                );
            }
        }
        if r.visible(&[t("New group"), t("Tab groups")]) {
            let own = windows.iter().find(|w| w.own).map(|w| w.id.clone()).unwrap_or_default();
            let host = host.clone();
            r.add(
                div().flex().pt(px(4.0)).child(
                    button("new-group", t("New group"), p)
                        .tooltip(Tooltip::text(t("A new tab of the current folder in a new group")))
                        .on_click(move |_, _, cx| {
                            host.apply(&own, GroupCmd::NewGroup, cx);
                            cx.refresh_windows();
                        }),
                ),
            );
        }
        let known: Vec<&String> = windows.iter().flat_map(|w| w.groups.iter().map(|g| &g.id)).collect();
        self.names.retain(|id, _| known.contains(&id));
    }

    /// The name field of `group` (kept while the page is open, so typing is not interrupted).
    fn name_field(
        &mut self,
        group: &GroupInfo,
        window_id: &str,
        host: Rc<dyn GroupHost>,
        window: &mut Window,
        cx: &mut Context<SettingsDialog>,
    ) -> Entity<TextInput> {
        if let Some((field, _)) = self.names.get(&group.id) {
            return field.clone();
        }
        let field = cx.new(|cx| TextInput::new(window, cx).with_placeholder(t("Name")));
        field.update(cx, |f, cx| f.set_text(group.name.clone(), cx));
        let (gid, wid) = (group.id.clone(), window_id.to_owned());
        let sub = cx.subscribe(&field, move |_, field, e: &InputEvent, cx| match e {
            InputEvent::Changed => {
                let name = field.read(cx).text().to_owned();
                host.apply(&wid, GroupCmd::Rename(gid.clone(), name), cx);
                cx.refresh_windows();
            }
            InputEvent::Cancel => cx.emit(super::SettingsEvent::Close),
            _ => {}
        });
        self.names.insert(group.id.clone(), (field.clone(), sub));
        field
    }

    /// "Move to window": a new window (when the group is not the whole window) or one of the other windows.
    fn move_menu(
        &self,
        r: &Rows,
        group: &GroupInfo,
        w: &WindowInfo,
        windows: &[WindowInfo],
        host: Rc<dyn GroupHost>,
        cx: &mut Context<SettingsDialog>,
    ) -> gpui::AnyElement {
        let gid = group.id.clone();
        let (wid, can_new) = (w.id.clone(), group.tabs < w.tabs);
        let others: Vec<(String, String, String)> = windows
            .iter()
            .enumerate()
            .filter(|(_, o)| o.id != w.id)
            .map(|(n, o)| (o.id.clone(), tf!("Window {}", n + 1), o.title.clone()))
            .collect();
        menu_button(
            &r.menus,
            format!("move-{gid}"),
            small_button(gpui::SharedString::from(format!("{gid}-move")), t("Move to window"), true, r.p),
            24.0,
            |d: &mut SettingsDialog| &mut d.menus,
            move |_| {
                let apply = |cmd: GroupCmd| {
                    let (host, wid) = (host.clone(), wid.clone());
                    move |_: &mut Window, cx: &mut App| {
                        host.apply(&wid, cmd.clone(), cx);
                        cx.refresh_windows();
                    }
                };
                let mut entries = vec![
                    MenuEntry::item(t("New window"), apply(GroupCmd::MoveToNewWindow(gid.clone()))).enabled(can_new),
                ];
                for (id, label, title) in &others {
                    entries.push(
                        MenuEntry::item(label.clone(), apply(GroupCmd::MoveToWindow(gid.clone(), id.clone())))
                            .shortcut(Some(title.clone())),
                    );
                }
                entries
            },
            cx,
        )
    }
}
