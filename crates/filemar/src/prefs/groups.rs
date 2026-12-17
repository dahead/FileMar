//! Tab groups (on the Windows and tabs page): a window picked from all open filemar windows (also of other filemar processes; the own one
//! first) and its groups in tab bar order – name, color, order, move to another or a new window, ungroup (delete a
//! group without tabs), close – and a new group without tabs in that window. The page works through a
//! [`GroupHost`] the window provides, so every change
//! shows in the tab bars at once.

use super::dialog::{SettingsDialog, SettingsEvent};
use super::hosts::{GroupCmd, GroupHost, GroupInfo, WindowInfo};
use super::rows::Rows;
use super::setting_id::{AppSetting, SettingsMenu};
use crate::widgets::controls::{palette_swatches, small_button};
use crate::widgets::dropdown::{dropdown, menu_button, value_entries};
use crate::widgets::modal;
use crate::widgets::{InputEvent, TextInput, Tooltip, button, text_field};
use crate::window_list::{self, OtherWindow};
use crate::window_ref::WindowRef;
use filemar_core::session::GroupId;
use filemar_core::step::Step;
use filemar_i18n::t;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::theme::metrics as m;
use gpui::{
    App, AppContext as _, Context, Entity, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};
use gpui_popup_menu::MenuItem;
use std::rc::Rc;

pub(crate) fn rows(
    d: &mut SettingsDialog,
    r: &mut Rows,
    host: Rc<dyn GroupHost>,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    let p = r.p();
    r.section(t("prefs.groups_of_window"));
    let windows = host.windows(cx);
    let shown = windows
        .iter()
        .position(|w| d.parts().groups.shown() == Some(&w.id))
        .or_else(|| windows.iter().position(|w| w.own))
        .unwrap_or(0);
    let Some(w) = windows.get(shown) else { return };
    window_picker(r, &windows, shown, cx);
    if w.groups.is_empty() && r.visible(&[t("prefs.no_tab_groups_yet")]) {
        r.add(div().text_color(p.text_secondary).child(t("prefs.no_tab_groups_yet")));
    }
    for (k, group) in w.groups.iter().enumerate() {
        if !r.visible(&[crate::tabs::GroupName::text(group.name.as_ref()), t("common.group")]) {
            continue;
        }
        let name = name_field(d, group, &w.id, host.clone(), window, cx);
        let cmd = |c: GroupCmd| {
            let (host, wid) = (host.clone(), w.id.clone());
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                host.apply(&wid, c.clone(), cx);
                cx.refresh_windows();
            }
        };
        let colors = palette_swatches(&group.id.to_string(), group.color, 14.0, p, |color| {
            cmd(GroupCmd::Recolor(group.id, color))
        })
        .flex_nowrap();
        r.add(
            div()
                .flex()
                .items_center()
                .gap(px(m::SETTINGS_SPACE_M))
                .child(div().size(px(12.0)).rounded(px(6.0)).bg(group.color.to_rgba()))
                .child(text_field(&name, p, window, cx).w(px(200.0)))
                .child(colors),
        );
        let gid = group.id;
        let tabs_text = match group.tabs {
            0 => t("prefs.no_tabs").to_owned(),
            n => filemar_i18n::tn!("common.x_tabs", n),
        };
        let (first, last) = (k == 0, k + 1 == w.groups.len());
        let up = small_button(gpui::SharedString::from(format!("{gid}-up")), "↑", !first, p)
            .tooltip(Tooltip::text(t("common.move_up")));
        let down = small_button(gpui::SharedString::from(format!("{gid}-down")), "↓", !last, p)
            .tooltip(Tooltip::text(t("common.move_down")));
        let up = if first { up } else { up.on_click(cmd(GroupCmd::Reorder(gid, Step::Previous))) };
        let down = if last { down } else { down.on_click(cmd(GroupCmd::Reorder(gid, Step::Next))) };
        // A group without tabs has nothing to move to a window or to close: it can only be deleted.
        let empty = group.tabs == 0;
        let move_menu = (!empty).then(|| move_menu(r, group, w, &windows, host.clone(), cx));
        let (ungroup, ungroup_tip) = if empty {
            (t("prefs.delete_group"), t("prefs.removes_group"))
        } else {
            (t("common.ungroup"), t("prefs.tabs_stay_open"))
        };
        let close = (!empty).then(|| {
            small_button(gpui::SharedString::from(format!("{gid}-close")), t("common.close_group"), true, p)
                .tooltip(Tooltip::text(t("prefs.closes_tabs_well")))
                .on_click(cmd(GroupCmd::Close(gid)))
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
                        .on_click(cmd(GroupCmd::Ungroup(gid))),
                )
                .children(close),
        );
    }
    if r.visible(&[t("prefs.new_group"), t("prefs.tab_groups")]) {
        let own = w.id.clone();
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
    let known: Vec<&GroupId> = windows.iter().flat_map(|w| w.groups.iter().map(|g| &g.id)).collect();
    d.parts_mut().groups.keep_only(&known);
}

/// A window as the window picker offers it.
#[derive(Clone, PartialEq)]
struct WindowChoice {
    id: WindowRef,
    label: gpui::SharedString,
}

/// The window whose groups the page shows: every open filemar window, also of other filemar processes.
fn window_picker(r: &mut Rows, windows: &[WindowInfo], shown: usize, cx: &mut Context<SettingsDialog>) {
    let choices: Vec<WindowChoice> = (windows.iter().enumerate())
        .map(|(n, w)| WindowChoice { id: w.id.clone(), label: window_choice_label(n, w).into() })
        .collect();
    let (label, help) = (t("common.window_noun"), t("prefs.all_filemar_windows"));
    let mut texts: Vec<&str> = vec![label, help];
    texts.extend(choices.iter().map(|c| c.label.as_ref()));
    if !r.visible(&texts) {
        return;
    }
    let current = choices[shown].clone();
    let this = cx.entity().downgrade();
    let control = dropdown(
        r.menus(),
        SettingsMenu::Setting(AppSetting::GroupsWindow.into()),
        current.label.clone(),
        m::SETTINGS_CHOICE_WIDTH,
        r.p(),
        SettingsDialog::menus_mut,
        move |_| {
            let this = this.clone();
            value_entries(
                choices.iter().cloned(),
                |c| c.label.clone(),
                &current,
                move |c, _, cx| {
                    let _ = this.update(cx, |d, cx| {
                        d.parts_mut().groups.show(c.id);
                        cx.notify();
                    });
                },
            )
        },
        cx,
    );
    r.setting(label, help, control);
}

/// The name field of `group` (kept while the page is open, so typing is not interrupted).
fn name_field(
    d: &mut SettingsDialog,
    group: &GroupInfo,
    window_id: &WindowRef,
    host: Rc<dyn GroupHost>,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) -> Entity<TextInput> {
    if let Some(field) = d.parts().groups.name_field(&group.id) {
        return field;
    }
    let field = cx.new(|cx| TextInput::new(window, cx).on_layer(modal::layer()).with_placeholder(t("common.name")));
    field.update(cx, |f, cx| f.set_text(crate::tabs::GroupName::text(group.name.as_ref()).to_owned(), cx));
    let (gid, wid) = (group.id, window_id.clone());
    let sub = cx.subscribe(&field, move |_, field, e: &InputEvent, cx| match e {
        InputEvent::Changed => {
            let name = crate::tabs::GroupName::new(field.read(cx).text());
            host.apply(&wid, GroupCmd::Rename(gid, name), cx);
            cx.refresh_windows();
        }
        InputEvent::Cancel => cx.emit(SettingsEvent::Close),
        _ => {}
    });
    d.parts_mut().groups.add_name_field(group.id, field.clone(), sub);
    field
}

/// "Move to window": a new window (when the group is not the whole window) or one of the other windows.
fn move_menu(
    r: &Rows,
    group: &GroupInfo,
    w: &WindowInfo,
    windows: &[WindowInfo],
    host: Rc<dyn GroupHost>,
    cx: &mut Context<SettingsDialog>,
) -> gpui::AnyElement {
    let gid = group.id;
    let (wid, can_new) = (w.id.clone(), group.tabs < w.tabs);
    let others = OtherWindow::list(windows.iter().map(|o| (o.id.clone(), o.title.clone())), &w.id);
    menu_button(
        r.menus(),
        SettingsMenu::MoveGroup(gid),
        small_button(gpui::SharedString::from(format!("{gid}-move")), t("prefs.move_to_window"), true, r.p()),
        SettingsDialog::menus_mut,
        move |_| {
            let apply = |cmd: GroupCmd| {
                let (host, wid) = (host.clone(), wid.clone());
                move |_: &mut Window, cx: &mut App| {
                    host.apply(&wid, cmd.clone(), cx);
                    cx.refresh_windows();
                }
            };
            let mut entries = vec![
                MenuItem::new(t("common.new_window"), apply(GroupCmd::MoveToNewWindow(gid))).enabled(can_new).into(),
            ];
            for other in &others {
                entries.push(
                    MenuItem::new(other.label.clone(), apply(GroupCmd::MoveToWindow(gid, other.window.clone())))
                        .detail(other.title.clone())
                        .into(),
                );
            }
            entries
        },
        cx,
    )
}

/// "Window 2 · Downloads (this window)".
fn window_choice_label(n: usize, w: &WindowInfo) -> String {
    let mut label = format!("{}  ·  {}", window_list::window_label(n), w.title);
    if w.own {
        label.push_str(&format!("  ({})", t("prefs.this_window")));
    }
    label
}
