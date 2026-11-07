//! Breadcrumbs of the address bar: one button per folder of the path and a chevron behind each that opens the
//! picker with its subfolders. When the path does not fit, the leading folders move into a "…" menu.

use super::picker::{Picker, Subfolders};
use super::{NavAction, NavEnv};
use crate::theme::{self, metrics as m};
use egui::{Color32, Rect, Sense, Stroke, TextStyle, Ui, pos2, vec2};
use filemar_core::virtual_folder;
use filemar_platform::dnd::DropEffect;
use std::path::{Component, Path, PathBuf};

const CRUMB_PAD: f32 = 6.0;
const OVERFLOW_WIDTH: f32 = 26.0;

struct Crumb {
    path: PathBuf,
    label: String,
    /// Label width (points).
    width: f32,
}

#[derive(Default)]
pub(super) struct Crumbs {
    of: PathBuf,
    list: Vec<Crumb>,
}

impl Crumbs {
    fn rebuild(&mut self, folder: &Path, ui: &Ui) {
        if self.of == folder && !self.list.is_empty() {
            return;
        }
        self.of = folder.to_path_buf();
        self.list.clear();
        let font = TextStyle::Body.resolve(ui.style());
        // Like Explorer, every path starts at "This PC" (its chevron lists the drives).
        let this_pc = filemar_core::i18n::t("This PC").to_owned();
        let width = ui.ctx().fonts_mut(|f| f.layout_no_wrap(this_pc.clone(), font.clone(), Color32::WHITE).size().x);
        self.list.push(Crumb { path: PathBuf::from(virtual_folder::THIS_PC), label: this_pc, width });
        if virtual_folder::is_this_pc(folder) {
            return;
        }
        let mut acc = PathBuf::new();
        let mut prefix: Option<String> = None;
        for comp in folder.components() {
            acc.push(comp);
            let label = match comp {
                Component::Prefix(p) => {
                    prefix = Some(p.as_os_str().to_string_lossy().into_owned());
                    continue;
                }
                Component::RootDir => prefix.take().unwrap_or_else(|| "/".to_owned()),
                Component::Normal(name) => name.to_string_lossy().into_owned(),
                Component::CurDir | Component::ParentDir => continue,
            };
            let width = ui.ctx().fonts_mut(|f| f.layout_no_wrap(label.clone(), font.clone(), Color32::WHITE).size().x);
            self.list.push(Crumb { path: acc.clone(), label, width });
        }
    }

    pub fn show(&mut self, ui: &mut Ui, area: Rect, env: &NavEnv, picker: &mut Picker) -> Option<NavAction> {
        self.rebuild(env.folder, ui);
        let full = |c: &Crumb| c.width + 2.0 * CRUMB_PAD + m::CRUMB_CHEVRON;
        // Leading crumbs that do not fit go into the overflow menu; the last one is always shown.
        let mut used = 0.0;
        let mut first = self.list.len();
        while first > 0 {
            let w = full(&self.list[first - 1]);
            let room = area.width() - if first > 1 { OVERFLOW_WIDTH } else { 0.0 };
            if used + w > room && first < self.list.len() {
                break;
            }
            used += w;
            first -= 1;
        }
        let mut action = None;
        let mut x = area.left();
        let p = env.palette;
        if first > 0 {
            let r = Rect::from_min_size(pos2(x, area.top()), vec2(OVERFLOW_WIDTH, area.height()));
            let resp = ui.interact(r, ui.scope_id().with("crumb_overflow"), Sense::click());
            hover(ui, r, &resp, p);
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                "…",
                TextStyle::Body.resolve(ui.style()),
                p.text,
            );
            egui::Popup::menu(&resp).show(|ui| {
                for crumb in self.list[..first].iter().rev() {
                    if ui.button(&crumb.label).clicked() {
                        action = Some(NavAction::Go(crumb.path.clone()));
                        ui.close();
                    }
                }
            });
            x += OVERFLOW_WIDTH;
        }
        let font = TextStyle::Body.resolve(ui.style());
        let last = self.list.len().saturating_sub(1);
        for (i, crumb) in self.list.iter().enumerate().skip(first) {
            let w = (crumb.width + 2.0 * CRUMB_PAD).min(area.right() - x - m::CRUMB_CHEVRON).max(0.0);
            let r = Rect::from_min_size(pos2(x, area.top() + 2.0), vec2(w, area.height() - 4.0));
            let resp = ui.interact(r, ui.scope_id().with(("crumb", i)), Sense::click());
            // A file drag over a crumb drops into that folder.
            if crate::drop::offer(ui.ctx(), r, &crumb.path).is_some_and(|e| e != DropEffect::None) {
                ui.painter().rect_filled(r, m::RADIUS_CONTROL, theme::mix(p.content, p.accent, 0.25));
            }
            hover(ui, r, &resp, p);
            let painter = ui.painter().with_clip_rect(r);
            let color = if i == last { p.text } else { p.text_secondary };
            painter.text(
                r.left_center() + vec2(CRUMB_PAD, 0.0),
                egui::Align2::LEFT_CENTER,
                &crumb.label,
                font.clone(),
                color,
            );
            if resp.clicked() && i != last {
                action = Some(NavAction::Go(crumb.path.clone()));
            } else if resp.middle_clicked() {
                action = Some(NavAction::GoNewTab(crumb.path.clone()));
            }
            if crumb.width + 2.0 * CRUMB_PAD > w {
                resp.on_hover_text(&crumb.label);
            }
            x += w;
            let c = Rect::from_min_size(pos2(x, area.top() + 2.0), vec2(m::CRUMB_CHEVRON, area.height() - 4.0));
            let chevron = ui.interact(c, ui.scope_id().with(("crumb_chevron", i)), Sense::click());
            hover(ui, c, &chevron, p);
            let popup_id = egui::Popup::default_response_id(&chevron);
            let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
            paint_chevron(ui, c, open, p.text_secondary);
            let next = self.list.get(i + 1).map(|n| n.label.as_str());
            egui::Popup::menu(&chevron).width(240.0).show(|ui| {
                if let Some(a) = picker_rows(ui, &crumb.path, next, env, picker) {
                    action = Some(a);
                    ui.close();
                }
            });
            x += m::CRUMB_CHEVRON;
        }
        action
    }
}

/// The subfolder list of a chevron's picker.
fn picker_rows(ui: &mut Ui, folder: &Path, next: Option<&str>, env: &NavEnv, picker: &mut Picker) -> Option<NavAction> {
    match picker.get(folder, env.show_hidden, env.platform, ui.ctx()) {
        Subfolders::Loading => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(filemar_core::i18n::t("Reading subfolders …"));
            });
            None
        }
        Subfolders::Failed(e) => {
            ui.label(egui::RichText::new(e.as_str()).color(ui.visuals().error_fg_color));
            None
        }
        Subfolders::Ready(names) if names.is_empty() => {
            ui.label(egui::RichText::new(filemar_core::i18n::t("No subfolders")).weak());
            None
        }
        Subfolders::Ready(names) => {
            let mut action = None;
            let row = m::MENU_ITEM_HEIGHT;
            egui::ScrollArea::vertical().max_height(m::PICKER_MAX_HEIGHT).show_rows(
                ui,
                row,
                names.len(),
                |ui, rows| {
                    for name in &names[rows] {
                        let selected = next == Some(name.as_str());
                        let r = ui.add(egui::Button::selectable(selected, name.as_str()));
                        if r.clicked() {
                            action = Some(NavAction::Go(folder.join(name)));
                        } else if r.middle_clicked() {
                            action = Some(NavAction::GoNewTab(folder.join(name)));
                        }
                    }
                },
            );
            action
        }
    }
}

fn hover(ui: &Ui, rect: Rect, resp: &egui::Response, p: &theme::Palette) {
    let fill = match (resp.is_pointer_button_down_on(), resp.hovered()) {
        (true, _) => theme::mix(p.content, p.text, 0.05),
        (false, true) => theme::mix(p.content, p.text, 0.09),
        _ => return,
    };
    ui.painter().rect_filled(rect, m::RADIUS_CONTROL, fill);
}

/// "›", or "⌄" while its picker is open.
fn paint_chevron(ui: &Ui, rect: Rect, open: bool, color: Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.2, color);
    let painter = ui.painter();
    if open {
        painter.line_segment([c + vec2(-3.5, -1.5), c + vec2(0.0, 2.0)], stroke);
        painter.line_segment([c + vec2(0.0, 2.0), c + vec2(3.5, -1.5)], stroke);
    } else {
        painter.line_segment([c + vec2(-1.5, -3.5), c + vec2(2.0, 0.0)], stroke);
        painter.line_segment([c + vec2(2.0, 0.0), c + vec2(-1.5, 3.5)], stroke);
    }
}
