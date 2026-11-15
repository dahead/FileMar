//! Tab groups page: the groups of all windows in tab bar order – name, color, order, move to another or a new
//! window, ungroup (delete a group without tabs), close – and a new group without tabs. The page works through a
//! [`GroupHost`] the window provides (`app/group_host.rs`), so every change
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
    /// A new group without tabs, in the own window.
    NewGroup,
}

/// What the groups page needs from the windows. `windows` lists all windows (this one marked `own`); `apply` carries
/// out a command in window `window` (an id from `windows`).
pub trait GroupHost {
    fn windows(&self, cx: &App) -> Vec<WindowInfo>;
    fn apply(&self, window: &str, cmd: GroupCmd, cx: &mut App);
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
        r.section(t("prefs.groups_all_windows"));
        let windows = host.windows(cx);
        let several = windows.len() > 1;
        let label = |n: usize| if several { tf!("common.window", n + 1) } else { String::new() };
        if windows.iter().all(|w| w.groups.is_empty()) && r.visible(&[t("prefs.no_tab_groups_yet")]) {
            r.add(div().text_color(p.text_secondary).child(t("prefs.no_tab_groups_yet")));
        }
        for (n, w) in windows.iter().enumerate() {
            if w.groups.is_empty() {
                continue;
            }
            if several && r.visible(&[&label(n), &w.title]) {
                let mut head = format!("{}  ·  {}", label(n), w.title);
                if w.own {
                    head.push_str(&format!("  ({})", t("prefs.this_window")));
                }
                r.add(div().pt(px(m::SETTINGS_SPACE_S)).font_weight(FontWeight::SEMIBOLD).child(head));
            }
            for (k, group) in w.groups.iter().enumerate() {
                if !r.visible(&[&group.name, t("common.group")]) {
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
                        .gap(px(m::SETTINGS_SPACE_M))
                        .child(div().size(px(12.0)).rounded(px(6.0)).bg(rgb(group.color)))
                        .child(text_field(&name, p, window, cx).w(px(200.0)))
                        .child(colors),
                );
                let gid = group.id.clone();
                let tabs_text = match group.tabs {
                    0 => t("prefs.no_tabs").to_owned(),
                    n => filemar_core::tn!("common.x_tabs", n),
                };
                let (first, last) = (k == 0, k + 1 == w.groups.len());
                let up = small_button(gpui::SharedString::from(format!("{gid}-up")), "↑", !first, p)
                    .tooltip(Tooltip::text(t("common.move_up")));
                let down = small_button(gpui::SharedString::from(format!("{gid}-down")), "↓", !last, p)
                    .tooltip(Tooltip::text(t("common.move_down")));
                let up = if first { up } else { up.on_click(cmd(GroupCmd::Reorder(gid.clone(), true))) };
                let down = if last { down } else { down.on_click(cmd(GroupCmd::Reorder(gid.clone(), false))) };
                // A group without tabs has nothing to move to a window or to close: it can only be deleted.
                let empty = group.tabs == 0;
                let move_menu = (!empty).then(|| self.move_menu(r, group, w, &windows, host.clone(), cx));
                let (ungroup, ungroup_tip) = if empty {
                    (t("prefs.delete_group"), t("prefs.removes_group"))
                } else {
                    (t("common.ungroup"), t("prefs.tabs_stay_open"))
                };
                let close = (!empty).then(|| {
                    small_button(gpui::SharedString::from(format!("{gid}-close")), t("common.close_group"), true, p)
                        .tooltip(Tooltip::text(t("prefs.closes_tabs_well")))
                        .on_click(cmd(GroupCmd::Close(gid.clone())))
                });
                r.add(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(m::SETTINGS_SPACE_S))
                        .pl(px(m::SETTINGS_SPACE_L + m::SETTINGS_SPACE_S))
                        .pb(px(m::SETTINGS_SPACE_M))
                        .child(
                            div()
                                .text_size(px(m::FONT_SMALL))
                                .text_color(p.text_secondary)
                                .pr(px(m::SETTINGS_SPACE_M))
                                .child(tabs_text),
                        )
                        .child(up)
                        .child(down)
                        .children(move_menu)
                        .child(
                            small_button(gpui::SharedString::from(format!("{gid}-ungroup")), ungroup, true, p)
                                .tooltip(Tooltip::text(ungroup_tip))
                                .on_click(cmd(GroupCmd::Ungroup(gid.clone()))),
                        )
                        .children(close),
                );
            }
        }
        if r.visible(&[t("prefs.new_group"), t("prefs.tab_groups")]) {
            let own = windows.iter().find(|w| w.own).map(|w| w.id.clone()).unwrap_or_default();
            let host = host.clone();
            r.add(
                div().flex().pt(px(m::SETTINGS_SPACE_S)).child(
                    button("new-group", t("prefs.new_group"), p)
                        .tooltip(Tooltip::text(t("prefs.new_group_without_tabs")))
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
        let field = cx.new(|cx| TextInput::new(window, cx).with_placeholder(t("common.name")));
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
            .map(|(n, o)| (o.id.clone(), tf!("common.window", n + 1), o.title.clone()))
            .collect();
        menu_button(
            &r.menus,
            format!("move-{gid}"),
            small_button(gpui::SharedString::from(format!("{gid}-move")), t("prefs.move_to_window"), true, r.p),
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
                    MenuEntry::item(t("common.new_window"), apply(GroupCmd::MoveToNewWindow(gid.clone())))
                        .enabled(can_new),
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
