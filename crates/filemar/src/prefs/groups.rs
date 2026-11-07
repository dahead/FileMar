//! Tab groups page: the groups of all windows in tab bar order – name, color, order, move to another or a new
//! window, ungroup, close – and a new group with a tab of the current folder. Every change shows in the tab bars at
//! once: this window's groups are changed directly, other windows' groups through `Request::TabCmd`.

use super::WindowParts;
use super::rows::Rows;
use crate::app::{GroupInfo, Request, Shared};
use crate::tabs::menu::{self, TabCmd};
use crate::theme::metrics as m;
use egui::{RichText, Sense, Stroke, Ui, vec2};
use filemar_core::folder_colors::PALETTE;
use filemar_core::i18n::t;
use filemar_core::tf;
use std::collections::HashMap;

/// Names being edited, by group id (the tab bar shows each keystroke).
#[derive(Default)]
pub struct GroupsPage {
    names: HashMap<String, String>,
}

/// One window on the page.
struct Window<'a> {
    id: &'a str,
    /// "Window 2" (empty while only one window is open).
    label: String,
    title: &'a str,
    tabs: usize,
    groups: Vec<GroupInfo>,
}

/// A group command and the window it is for (`None`: this window).
type Cmds = Vec<(Option<String>, TabCmd)>;

impl GroupsPage {
    pub fn ui(&mut self, r: &mut Rows, ui: &mut Ui, shared: &mut Shared, win: &mut WindowParts) {
        r.section(ui, t("Groups of all windows"));
        let several = shared.windows.len() + shared.peers.len() > 1;
        let own_title = win.tabs.active_tab().title().into_owned();
        let windows: Vec<Window> = shared
            .windows
            .iter()
            .enumerate()
            .map(|(n, w)| {
                let own = w.id == win.id;
                Window {
                    id: &w.id,
                    label: if several { tf!("Window {}", n + 1) } else { String::new() },
                    title: if own { &own_title } else { &w.title },
                    tabs: if own { win.tabs.tabs.len() } else { w.tabs },
                    groups: if own { win.tabs.group_infos() } else { w.groups.clone() },
                }
            })
            .chain(shared.peers.iter().enumerate().map(|(n, w)| Window {
                // Windows of other filemar processes: groups can move there.
                id: &w.id,
                label: tf!("Window {}", shared.windows.len() + n + 1),
                title: &w.title,
                tabs: 0,
                groups: Vec::new(),
            }))
            .collect();
        let mut cmds: Cmds = Vec::new();
        if windows.iter().all(|w| w.groups.is_empty()) && r.visible(ui, &[t("No tab groups yet.")]) {
            ui.label(RichText::new(t("No tab groups yet.")).color(r.palette.text_secondary));
        }
        for w in &windows {
            if w.groups.is_empty() {
                continue;
            }
            if several && r.visible(ui, &[&w.label, w.title]) {
                let mut head = format!("{}  ·  {}", w.label, w.title);
                if w.id == win.id {
                    head.push_str(&format!("  ({})", t("this window")));
                }
                ui.add_space(4.0);
                ui.label(RichText::new(head).strong());
            }
            let target = (w.id != win.id).then(|| w.id.to_owned());
            for (k, group) in w.groups.iter().enumerate() {
                if !r.visible(ui, &[&group.name, t("Group")]) {
                    continue;
                }
                let mut push = |cmd: TabCmd| cmds.push((target.clone(), cmd));
                let last = k + 1 == w.groups.len();
                self.group_ui(r, ui, group, &mut push);
                ui.horizontal(|ui| {
                    ui.add_space(22.0);
                    let tabs_text = if group.tabs == 1 { t("1 tab").to_owned() } else { tf!("{} tabs", group.tabs) };
                    ui.label(RichText::new(tabs_text).small().color(r.palette.text_secondary));
                    actions_ui(ui, group, (k == 0, last), w, &windows, &mut push);
                });
                ui.add_space(6.0);
            }
        }
        if r.visible(ui, &[t("New group"), t("Tab groups")]) {
            ui.add_space(4.0);
            if ui.button(t("New group")).on_hover_text(t("A new tab of the current folder in a new group")).clicked() {
                let tabs = &mut *win.tabs;
                let path = tabs.active_tab().path.clone();
                let at = tabs.open(path, Some(tabs.tabs.len()), None, true);
                cmds.push((None, TabCmd::AddToNewGroup(at)));
            }
        }
        let known: Vec<String> = windows.iter().flat_map(|w| w.groups.iter().map(|g| g.id.clone())).collect();
        drop(windows);
        for (target, cmd) in cmds {
            match target {
                None => menu::apply(win.tabs, cmd, win.out),
                Some(window) => shared.requests.push(Request::TabCmd { window, cmd }),
            }
        }
        self.names.retain(|id, _| known.contains(id));
    }

    /// Color dot, name field and color swatches of `group`.
    fn group_ui(&mut self, r: &Rows, ui: &mut Ui, group: &GroupInfo, push: &mut impl FnMut(TabCmd)) {
        let name = self.names.entry(group.id.clone()).or_insert_with(|| group.name.clone());
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(vec2(14.0, m::CONTROL_HEIGHT), Sense::hover());
            ui.painter().circle_filled(dot.center(), 6.0, menu::rgb(group.color));
            let edit = egui::TextEdit::singleline(name).hint_text(t("Name")).desired_width(200.0);
            if ui.add(edit).changed() {
                push(TabCmd::Rename(group.id.clone(), name.clone()));
            }
            for (color_name, color) in PALETTE {
                let (rect, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
                ui.painter().circle_filled(rect.center(), 7.0, menu::rgb(color));
                if group.color == color {
                    ui.painter().circle_stroke(rect.center(), 9.0, Stroke::new(1.5, r.palette.text));
                } else if resp.hovered() {
                    ui.painter().circle_stroke(rect.center(), 9.0, Stroke::new(1.0, r.palette.text_tertiary));
                }
                if resp.on_hover_text(t(color_name)).clicked() {
                    push(TabCmd::Recolor(group.id.clone(), color));
                }
            }
        });
    }
}

/// Order, move to window, ungroup and close for `group` of window `w`; `ends`: first / last group of the window.
fn actions_ui(
    ui: &mut Ui,
    group: &GroupInfo,
    (first, last): (bool, bool),
    w: &Window,
    windows: &[Window],
    push: &mut impl FnMut(TabCmd),
) {
    let gid = || group.id.clone();
    if ui.add_enabled(!first, egui::Button::new("↑").small()).on_hover_text(t("Move up")).clicked() {
        push(TabCmd::ReorderGroup(gid(), true));
    }
    if ui.add_enabled(!last, egui::Button::new("↓").small()).on_hover_text(t("Move down")).clicked() {
        push(TabCmd::ReorderGroup(gid(), false));
    }
    ui.menu_button(RichText::new(t("Move to window")).small(), |ui| {
        let can_new = group.tabs < w.tabs;
        if ui.add_enabled(can_new, egui::Button::new(t("New window"))).clicked() {
            push(TabCmd::MoveGroupToNewWindow(gid()));
            ui.close();
        }
        for other in windows.iter().filter(|o| o.id != w.id) {
            let button = egui::Button::new(other.label.as_str()).shortcut_text(other.title);
            if ui.add(button).clicked() {
                push(TabCmd::MoveGroupToWindow(gid(), other.id.to_owned()));
                ui.close();
            }
        }
    });
    if ui.small_button(t("Ungroup")).on_hover_text(t("The tabs stay open")).clicked() {
        push(TabCmd::Ungroup(gid()));
    }
    if ui.small_button(t("Close group")).on_hover_text(t("Closes its tabs as well")).clicked() {
        push(TabCmd::CloseGroup(gid()));
    }
}
