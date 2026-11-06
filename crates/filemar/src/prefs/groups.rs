//! Tab groups page: the groups of this window in tab bar order – name, color, order, ungroup, close – and a new
//! group with a tab of the current folder. Every change shows in the tab bar at once.

use super::rows::Rows;
use crate::tabs::Tabs;
use crate::tabs::bar::BarAction;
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

impl GroupsPage {
    pub fn ui(&mut self, r: &mut Rows, ui: &mut Ui, tabs: &mut Tabs, out: &mut Vec<BarAction>) {
        r.section(ui, t("Groups of this window"));
        // Groups in tab bar order (the order of their first tabs).
        let mut order: Vec<String> = Vec::new();
        for tab in &tabs.tabs {
            if let Some(g) = &tab.group
                && !order.contains(g)
            {
                order.push(g.clone());
            }
        }
        let mut cmds: Vec<TabCmd> = Vec::new();
        let mut moves: Vec<(usize, bool)> = Vec::new();
        if order.is_empty() && r.visible(ui, &[t("No tab groups in this window.")]) {
            ui.label(RichText::new(t("No tab groups in this window.")).color(r.palette.text_secondary));
        }
        for (k, id) in order.iter().enumerate() {
            let Some(group) = tabs.group(id) else { continue };
            if !r.visible(ui, &[&group.name, t("Group")]) {
                continue;
            }
            let count = tabs.group_span(id).len();
            let name = self.names.entry(id.clone()).or_insert_with(|| group.name.clone());
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(vec2(14.0, m::CONTROL_HEIGHT), Sense::hover());
                ui.painter().circle_filled(dot.center(), 6.0, menu::rgb(group.color));
                let edit = egui::TextEdit::singleline(name).hint_text(t("Name")).desired_width(200.0);
                if ui.add(edit).changed() {
                    cmds.push(TabCmd::Rename(id.clone(), name.clone()));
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
                        cmds.push(TabCmd::Recolor(id.clone(), color));
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                let tabs_text = if count == 1 { t("1 tab").to_owned() } else { tf!("{} tabs", count) };
                ui.label(RichText::new(tabs_text).small().color(r.palette.text_secondary));
                if ui.add_enabled(k > 0, egui::Button::new("↑").small()).on_hover_text(t("Move up")).clicked() {
                    moves.push((k, true));
                }
                let last = k + 1 == order.len();
                if ui.add_enabled(!last, egui::Button::new("↓").small()).on_hover_text(t("Move down")).clicked() {
                    moves.push((k, false));
                }
                if ui.small_button(t("Ungroup")).clicked() {
                    cmds.push(TabCmd::Ungroup(id.clone()));
                }
                if ui.small_button(t("Close group")).on_hover_text(t("Closes its tabs as well")).clicked() {
                    cmds.push(TabCmd::CloseGroup(id.clone()));
                }
            });
            ui.add_space(6.0);
        }
        if r.visible(ui, &[t("New group"), t("Tab groups")]) {
            ui.add_space(4.0);
            if ui.button(t("New group")).on_hover_text(t("A new tab of the current folder in a new group")).clicked() {
                let path = tabs.active_tab().path.clone();
                let at = tabs.open(path, Some(tabs.tabs.len()), None, true);
                cmds.push(TabCmd::AddToNewGroup(at));
            }
        }
        for cmd in cmds {
            menu::apply(tabs, cmd, out);
        }
        for (k, up) in moves {
            move_group(tabs, &order, k, up);
        }
        self.names.retain(|id, _| tabs.group(id).is_some());
    }
}

/// Moves group `order[k]` before the previous group or after the next one.
fn move_group(tabs: &mut Tabs, order: &[String], k: usize, up: bool) {
    let ids = tabs.group_tab_ids(&order[k]);
    let to = if up {
        tabs.group_span(&order[k - 1]).start
    } else {
        let next = tabs.group_span(&order[k + 1]);
        next.end - ids.len()
    };
    tabs.move_tabs(&ids, to);
    tabs.normalize();
}
