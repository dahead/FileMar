//! Tabs → Tab sessions: save the window's tabs under a name (groups, views, history and shells included) and open
//! a saved session in a new window, add it to this window or replace this window's tabs with it; update, rename and
//! delete sessions (deleting can be undone while the dialog is open).

use crate::theme::{Palette, metrics as m};
use egui::{Align, Layout, RichText, Ui};
use filemar_core::i18n::t;
use filemar_core::session::SavedTabSession;
use filemar_core::tf;

/// How a saved session is opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenMode {
    NewWindow,
    /// Its tabs are added at the end of this window.
    Add,
    /// This window's tabs are closed (they can be reopened) and the session's tabs take their place.
    Replace,
}

/// What the dialog asks the window to do.
pub enum SessionAction {
    /// Save the window's tabs under this name (a session with the same name is replaced).
    Save(String),
    Open(usize, OpenMode),
    /// Save the window's tabs into session `usize`.
    Update(usize),
    Rename(usize, String),
    Delete(usize),
    /// Put a deleted session back.
    Restore(SavedTabSession),
    Close,
}

#[derive(Default)]
pub struct TabSessions {
    name: String,
    focused: bool,
    renaming: Option<(usize, String)>,
    /// The last deleted session (offered for undo).
    pub deleted: Option<SavedTabSession>,
}

impl TabSessions {
    /// Draws the dialog over `sessions`; returns what to do.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        sessions: &[SavedTabSession],
        tab_count: usize,
        p: &Palette,
    ) -> Option<SessionAction> {
        ui.set_width(m::DIALOG_WIDTH + 160.0);
        let mut action = None;
        ui.label(RichText::new(t("Tab sessions")).size(m::FONT_HEADING).strong());
        ui.add_space(8.0);
        ui.label(tf!("Save the {} tabs of this window as", tab_count));
        ui.horizontal(|ui| {
            let edit = egui::TextEdit::singleline(&mut self.name)
                .hint_text(t("e.g. Project X"))
                .desired_width(ui.available_width() - 90.0);
            let resp = ui.add(edit);
            if !self.focused && self.renaming.is_none() {
                resp.request_focus();
                self.focused = true;
            }
            let name = self.name.trim();
            let ok =
                ui.add_enabled(!name.is_empty(), egui::Button::new(t("Save")).fill(ui.visuals().selection.bg_fill));
            let enter = (resp.lost_focus() || resp.has_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if !name.is_empty() && (ok.clicked() || enter) {
                action = Some(SessionAction::Save(name.to_owned()));
                self.name.clear();
                // Keep typing: the field takes the focus again (in the next frame, which must come at once).
                self.focused = false;
                ui.ctx().request_repaint();
            }
        });
        let key = self.name.trim().to_lowercase();
        if !key.is_empty() && sessions.iter().any(|s| s.name.to_lowercase() == key) {
            ui.label(
                RichText::new(t("A session with this name exists and will be replaced."))
                    .small()
                    .color(ui.visuals().warn_fg_color),
            );
        }
        ui.add_space(12.0);
        if sessions.is_empty() {
            ui.label(RichText::new(t("No saved tab sessions yet.")).color(p.text_secondary));
        }
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            for (i, session) in sessions.iter().enumerate() {
                if let Some(a) = self.row(ui, i, session, p) {
                    action = Some(a);
                }
                ui.separator();
            }
        });
        if let Some(deleted) = &self.deleted {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tf!("“{}” deleted.", deleted.name)).color(p.text_secondary));
                if ui.link(t("Undo")).clicked() {
                    action = Some(SessionAction::Restore(deleted.clone()));
                }
            });
        }
        ui.add_space(8.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(t("Close")).clicked() {
                action = Some(SessionAction::Close);
            }
        });
        if matches!(action, Some(SessionAction::Restore(_))) {
            self.deleted = None;
        }
        action
    }

    fn row(&mut self, ui: &mut Ui, i: usize, session: &SavedTabSession, p: &Palette) -> Option<SessionAction> {
        let mut action = None;
        if let Some((index, text)) = self.renaming.as_mut().filter(|(index, _)| *index == i) {
            let resp = ui.add(egui::TextEdit::singleline(text).desired_width(240.0));
            if !resp.has_focus() && !resp.lost_focus() {
                resp.request_focus();
            }
            if ui.input(|inp| inp.key_pressed(egui::Key::Escape)) {
                self.renaming = None;
            } else if resp.lost_focus() {
                let name = text.trim().to_owned();
                if !name.is_empty() {
                    action = Some(SessionAction::Rename(*index, name));
                }
                self.renaming = None;
            }
            return action;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(&session.name).strong());
            let mut date = String::new();
            crate::list::format::date(session.saved, &mut date);
            let n = session.tabs.len();
            let tabs = if n == 1 { t("1 tab").to_owned() } else { tf!("{} tabs", n) };
            ui.label(RichText::new(tf!("{} · saved {}", tabs, date)).small().color(p.text_secondary));
        });
        ui.horizontal(|ui| {
            let open = egui::Button::new(t("Open in new window")).fill(ui.visuals().selection.bg_fill);
            if ui.add(open).clicked() {
                action = Some(SessionAction::Open(i, OpenMode::NewWindow));
            }
            if ui.button(t("Add to window")).clicked() {
                action = Some(SessionAction::Open(i, OpenMode::Add));
            }
            let replace =
                ui.button(t("Replace tabs")).on_hover_text(t("Closes this window's tabs; they can be reopened"));
            if replace.clicked() {
                action = Some(SessionAction::Open(i, OpenMode::Replace));
            }
            ui.menu_button("…", |ui| {
                if ui.button(t("Save current tabs here")).clicked() {
                    action = Some(SessionAction::Update(i));
                }
                if ui.button(t("Rename")).clicked() {
                    self.renaming = Some((i, session.name.clone()));
                }
                if ui.button(t("Delete")).clicked() {
                    action = Some(SessionAction::Delete(i));
                }
            });
        });
        action
    }
}
