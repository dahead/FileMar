//! The second list (dual pane, Ctrl+Shift+D): a file list right of the tab's list with its own folder, history and
//! navigation bar, one per window (saved with the session). The list that was clicked last has the focus: commands
//! and keys act on it, and an accent line marks it. F5 / F6 copy / move the selection to the other list's folder.

use super::{App, Shared};
use crate::icons::Icons;
use crate::list::{Env, FileList};
use crate::nav::{NavAction, NavBar, NavEnv};
use crate::theme::Palette;
use egui::Frame;
use filemar_core::file_ops::OpKind;
use filemar_core::history::History;
use filemar_core::session::DualPane;
use std::path::PathBuf;

pub(super) struct SecondPane {
    pub list: FileList,
    history: History,
    nav: NavBar,
    pub width: f32,
}

impl App {
    pub(super) fn second_list_open(&self) -> bool {
        self.second.is_some()
    }

    /// The list commands act on: the second list while it has the focus, else the active tab's.
    pub(super) fn list(&self) -> Option<&FileList> {
        match &self.second {
            Some(s) if self.second_focused => Some(&s.list),
            _ => self.tabs.active_list(),
        }
    }

    pub(super) fn list_mut(&mut self) -> Option<&mut FileList> {
        match &mut self.second {
            Some(s) if self.second_focused => Some(&mut s.list),
            _ => self.tabs.active_list_mut(),
        }
    }

    /// The other list's folder (target of F5 / F6).
    fn other_folder(&self) -> Option<PathBuf> {
        let second = self.second.as_ref()?;
        Some(if self.second_focused { self.tabs.active_tab().path.clone() } else { second.list.folder().to_path_buf() })
    }

    /// Ctrl+Shift+D: shows the second list (in the folder it had, else the tab's) or hides it.
    pub(super) fn toggle_second_list(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        if self.second.take().is_some() {
            self.second_focused = false;
        } else {
            let folder = match &self.dual_pane.path {
                p if !p.is_empty() => PathBuf::from(p),
                _ => self.tabs.active_tab().path.clone(),
            };
            self.open_second(ctx, folder, shared);
            self.second_focused = true;
        }
        self.dual_pane.visible = self.second.is_some();
        shared.session_dirty = true;
    }

    pub(super) fn open_second(&mut self, ctx: &egui::Context, folder: PathBuf, shared: &Shared) {
        let locations = shared.locations.clone();
        let list = FileList::new(shared.platform, ctx.clone(), folder, &shared.settings, locations, None);
        let width = if self.dual_pane.width > 0.0 { self.dual_pane.width } else { 0.0 };
        self.second = Some(SecondPane { list, history: History::default(), nav: NavBar::default(), width });
    }

    /// The second list's state for the session.
    pub(super) fn dual_pane_session(&self) -> DualPane {
        let mut pane = self.dual_pane.clone();
        if let Some(s) = &self.second {
            pane.path = s.list.folder().to_string_lossy().into_owned();
            pane.width = s.width;
        }
        pane.visible = self.second.is_some();
        pane
    }

    /// F5 / F6 with the second list shown: copy or move the selection into the other list's folder.
    pub(super) fn transfer_to_other(&mut self, kind: OpKind, shared: &mut Shared) {
        let Some(target) = self.other_folder() else { return };
        let Some(list) = self.list() else { return };
        if list.is_read_only() && kind == OpKind::Move {
            return;
        }
        let paths = list.selected_paths();
        if paths.is_empty() || crate::archive::in_zip(&target) {
            return;
        }
        if list.is_read_only() {
            if let Some(list) = self.list_mut() {
                list.show_message(
                    filemar_core::i18n::t("Items in a ZIP file: copy them (Ctrl+C) or use Extract.").into(),
                    false,
                );
            }
            return;
        }
        shared.ops.start(kind, paths, Some(target), &self.id);
    }

    /// Draws the second list in a resizable panel right of the tab's list.
    pub(super) fn second_panel(&mut self, ui: &mut egui::Ui, shared: &mut Shared, p: &'static Palette) {
        let available = ui.available_width();
        let keyboard = self.second_focused && !self.modal_open();
        let Some(second) = self.second.as_mut() else { return };
        let width = if second.width > 0.0 { second.width } else { available / 2.0 };
        let focused = self.second_focused;
        let mut clicked = false;
        let panel = egui::Panel::right("second_list")
            .resizable(true)
            .default_size(width)
            .size_range(240.0..=(available - 240.0).max(240.0))
            .frame(Frame::NONE.fill(p.content))
            .show(ui, |ui| {
                if ui.rect_contains_pointer(ui.max_rect()) && ui.input(|i| i.pointer.any_pressed()) {
                    clicked = true;
                }
                if focused {
                    let top = ui.max_rect();
                    ui.painter().hline(top.x_range(), top.top() + 1.0, egui::Stroke::new(2.0, p.accent));
                }
                let (Some(icons), cut) = (self.icons.as_mut(), shared.cut.as_ref()) else { return None };
                let settings = &mut shared.settings;
                let mut env =
                    Env { settings, icons: icons as &mut Icons, palette: p, cut, keyboard, settings_changed: false };
                let response = ui.push_id("second_list", |ui| second.list.show(ui, &mut env)).inner;
                if env.settings_changed {
                    shared.save_settings();
                }
                Some(response)
            });
        // The navigation bar row above is split here next frame (see `second_nav_bar`).
        self.second_split = Some(panel.response.rect.left());
        let new_width = panel.response.rect.width();
        if (new_width - second.width).abs() > 0.5 && !ui.input(|i| i.pointer.any_down()) {
            second.width = new_width;
            shared.session_dirty = true;
        }
        if let Some(from) = second.list.take_navigation() {
            let case = shared.platform.path_case();
            let to = second.list.folder().to_path_buf();
            second.history.navigated(&from.to_string_lossy(), &to.to_string_lossy(), case);
            shared.visited(&to);
            shared.session_dirty = true;
        }
        if clicked || panel.inner.as_ref().is_some_and(|r| r.secondary_clicked()) {
            self.second_focused = true;
        }
        if let Some(response) = panel.inner {
            let ctx = ui.ctx().clone();
            self.list_context_menu(&ctx, &response, shared);
        }
    }
}

impl App {
    /// Where the navigation bar row splits between the tab's list and the second list (x of the second list's
    /// left edge), while the second list is shown.
    pub(super) fn second_split(&self, row: egui::Rect) -> Option<f32> {
        let second = self.second.as_ref()?;
        let width = if second.width > 0.0 { second.width } else { row.width() / 2.0 };
        Some(self.second_split.unwrap_or(row.right() - width).clamp(row.left() + 240.0, row.right() - 240.0))
    }

    /// The second list's navigation bar, in the same row as the tab's (each list's bar sits above it).
    pub(super) fn second_nav_bar(&mut self, ui: &mut egui::Ui, rect: egui::Rect, shared: &Shared, p: &'static Palette) {
        let Some(second) = self.second.as_mut() else { return };
        // Own id space: the same navigation bar widgets as the tab's bar in the same row.
        let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt("second_nav_bar"));
        // A divider in line with the list's splitter below.
        ui.painter().vline(rect.left(), rect.y_range(), egui::Stroke::new(1.0, p.divider));
        if let Some(action) = second_nav(&mut bar_ui, second, shared, p) {
            self.second_focused = true;
            apply_nav(second, action, shared);
        }
    }
}

fn second_nav(ui: &mut egui::Ui, second: &mut SecondPane, shared: &Shared, p: &'static Palette) -> Option<NavAction> {
    let folder = second.list.folder().to_path_buf();
    let env = NavEnv {
        platform: shared.platform,
        palette: p,
        folder: &folder,
        can_back: !second.history.back.is_empty(),
        can_forward: !second.history.forward.is_empty(),
        can_up: filemar_core::virtual_folder::parent(&folder, true).is_some(),
        show_hidden: shared.settings.show_hidden,
        recent: Vec::new(),
    };
    second.nav.show(ui, &env)
}

impl App {
    /// Back / forward while the second list has the focus; returns false when the tab's list should handle it.
    pub(super) fn second_nav(&mut self, action: NavAction, shared: &Shared) -> bool {
        match &mut self.second {
            Some(second) if self.second_focused => {
                apply_nav(second, action, shared);
                true
            }
            _ => false,
        }
    }
}

fn apply_nav(second: &mut SecondPane, action: NavAction, shared: &Shared) {
    let current = second.list.folder().to_string_lossy().into_owned();
    match action {
        NavAction::Back => {
            if let Some(target) = second.history.go_back(&current) {
                second.list.show_folder(PathBuf::from(target), &shared.settings);
            }
        }
        NavAction::Forward => {
            if let Some(target) = second.history.go_forward(&current) {
                second.list.show_folder(PathBuf::from(target), &shared.settings);
            }
        }
        NavAction::Up => second.list.go_up(&shared.settings),
        NavAction::Refresh => second.list.refresh(),
        NavAction::Go(path) | NavAction::GoNewTab(path) => second.list.navigate(path, &shared.settings),
    }
}
