//! Opening and showing the window's modal dialogs (properties, batch rename) and applying their results.

use super::{App, Shared};
use crate::dialogs::{BatchRename, Dialog, Properties, RenameOutcome};
use crate::theme::Palette;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_core::undo::UndoEntry;

impl App {
    /// Opens the settings window on `page` (or switches the open one to it).
    pub(super) fn open_settings(&mut self, ctx: &egui::Context, page: crate::prefs::Page, shared: &Shared) {
        if let Some(Dialog::Settings(settings)) = self.dialog.as_mut() {
            settings.show_page(page);
            return;
        }
        let renderer = self.renderer.as_ref().map(|r| r.name.clone()).unwrap_or_default();
        self.dialog = Some(Dialog::Settings(Box::new(crate::prefs::SettingsDialog::open(page, ctx, shared, renderer))));
    }

    /// Properties of the selected items (or of the shown folder when nothing is selected).
    pub(super) fn open_properties(&mut self, ctx: &egui::Context, shared: &Shared) {
        let Some(list) = self.list() else { return };
        let mut paths = list.selected_paths();
        if paths.is_empty() {
            paths.push(list.folder().to_path_buf());
        }
        let mut dialog = Properties::open(shared.platform, paths, ctx);
        dialog.hash_algorithm = shared.settings.hash_algorithm;
        if let [one] = dialog.paths()
            && let Some(icons) = self.icons.as_mut()
        {
            let is_dir = one.is_dir();
            let ext = one.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            let name = icons.type_name(&ext, is_dir).map(str::to_owned).unwrap_or_else(|| {
                let mut s = String::new();
                crate::list::type_fallback(&ext, is_dir, &mut s);
                s
            });
            dialog.type_names.push(name);
        }
        self.dialog = Some(Dialog::Properties(dialog));
    }

    /// F2 with several items, or Edit → Rename multiple.
    pub(super) fn open_batch_rename(&mut self, shared: &Shared) {
        let Some(list) = self.list_mut() else { return };
        if list.is_read_only() {
            return;
        }
        let Some((folder, sources, existing)) = list.rename_sources() else {
            list.show_message(t("Items from several folders cannot be renamed together.").into(), true);
            return;
        };
        let options = self.rename_options.clone();
        self.dialog = Some(Dialog::Rename(BatchRename::new(shared.platform, folder, sources, existing, options)));
    }

    /// Open with … / Run as administrator / Open in the system file manager, for the selected file or the folder.
    pub(super) fn open_externally(&mut self, ctx: &egui::Context, cmd: crate::commands::Cmd, shared: &Shared) {
        use crate::commands::Cmd;
        let platform = shared.platform;
        let Some(list) = self.list() else { return };
        let target = match cmd {
            Cmd::OpenInSystemFileManager => list.folder().to_path_buf(),
            _ => match list.selected_paths().as_slice() {
                [one] => one.clone(),
                _ => return,
            },
        };
        if cmd == Cmd::OpenWith && !platform.capabilities().open_with_dialog {
            self.dialog = Some(Dialog::OpenWith(crate::dialogs::open_with::OpenWith::open(platform, target, ctx)));
            return;
        }
        let _ = std::thread::Builder::new().name("open-external".into()).spawn(move || {
            let parent = filemar_platform::ParentWindow(0);
            let result = match cmd {
                Cmd::OpenWith => platform.open_with(&target, None, parent),
                Cmd::RunAsAdmin => platform.run_as_admin(&target, parent),
                _ => platform.open(&target, parent),
            };
            if let Err(e) = result {
                eprintln!("cannot open {}: {e}", target.display());
            }
        });
    }

    /// Quitting while file operations run: asks whether to wait for them, cancel them or stay.
    pub fn ask_exit(&mut self, running: usize) {
        self.dialog = Some(Dialog::ConfirmExit(running));
    }

    /// Shows the question of a list that wants to open many files at once.
    pub(super) fn poll_open_confirmation(&mut self) {
        if self.dialog.is_none()
            && let Some(count) = self.list_mut().and_then(|l| l.take_open_confirmation())
        {
            self.dialog = Some(Dialog::ConfirmOpen(count));
        }
    }

    pub(super) fn dialog_ui(&mut self, ctx: &egui::Context, shared: &mut Shared, p: &'static Palette) {
        let Some(dialog) = self.dialog.as_mut() else { return };
        let mut close = false;
        let mut renamed = None;
        let mut extract = None;
        let mut open_confirmed = false;
        let mut session_action = None;
        let mut go_to = None;
        let frame = crate::theme::dialog_frame(ctx, p);
        let modal = egui::Modal::new(egui::Id::unique("app_dialog")).frame(frame).show(ctx, |ui| match dialog {
            Dialog::ExtractTo(d) => match super::archive::extract_to_ui(ui, d) {
                Some(super::archive::ExtractToAnswer::Cancel) => close = true,
                Some(super::archive::ExtractToAnswer::Extract(archives, target)) => {
                    extract = Some((archives, target));
                    close = true;
                }
                None => {}
            },
            Dialog::Properties(props) => close = props.ui(ui, p),
            Dialog::Settings(settings) => {
                let win = crate::prefs::WindowParts { tabs: &mut self.tabs, out: &mut self.bar_actions, id: &self.id };
                close = settings.ui(ui, shared, win, p);
            }
            Dialog::OpenWith(open_with) => close = open_with.ui(ui, p),
            Dialog::DiskUsage(d) => match d.ui(ui, p) {
                Some(crate::dialogs::disk_usage::UsageAction::Close) => close = true,
                Some(crate::dialogs::disk_usage::UsageAction::Go(path)) => {
                    go_to = Some(path);
                    close = true;
                }
                None => {}
            },
            Dialog::TabSessions(d) => {
                session_action = d.ui(ui, &shared.session.tab_sessions, self.tabs.tabs.len(), p);
                if let Some(crate::dialogs::tab_sessions::SessionAction::Delete(i)) = &session_action {
                    d.deleted = shared.session.tab_sessions.get(*i).cloned();
                }
            }
            Dialog::ConfirmExit(count) => {
                if let Some(answer) = confirm_exit_ui(ui, *count) {
                    shared.requests.extend(answer);
                    close = true;
                }
            }
            Dialog::ConfirmCloseTabs(ids) => match confirm_close_ui(ui, ids.len()) {
                Some(true) => {
                    crate::tabs::menu::close_now(&mut self.tabs, ids, &mut self.bar_actions);
                    close = true;
                }
                Some(false) => close = true,
                None => {}
            },
            Dialog::ConfirmOpen(count) => match confirm_open_ui(ui, *count) {
                Some(true) => {
                    open_confirmed = true;
                    close = true;
                }
                Some(false) => close = true,
                None => {}
            },
            Dialog::GroupName(d) => match d.ui(ui, p) {
                Some(crate::dialogs::group_name::GroupNameAnswer::Done { group, name, color }) => {
                    self.tabs.rename_group(&group, &name);
                    self.tabs.recolor_group(&group, color);
                    close = true;
                }
                Some(crate::dialogs::group_name::GroupNameAnswer::Cancel) => close = true,
                None => {}
            },
            Dialog::Rename(rename) => match rename.ui(ui, p) {
                RenameOutcome::Open => {}
                RenameOutcome::Cancelled => close = true,
                RenameOutcome::Done { folder, result } => {
                    self.rename_options = rename.options.clone();
                    renamed = Some((folder, result));
                    close = true;
                }
            },
        });
        // Properties close on Esc or a click outside; batch rename only through its buttons (no lost input).
        let closes_outside = match &self.dialog {
            Some(
                Dialog::Properties(_)
                | Dialog::ConfirmOpen(_)
                | Dialog::ConfirmCloseTabs(_)
                | Dialog::ConfirmExit(_)
                | Dialog::OpenWith(_)
                | Dialog::TabSessions(_)
                | Dialog::DiskUsage(_),
            ) => true,
            Some(Dialog::Settings(s)) => !s.captures_keys(),
            _ => false,
        };
        if modal.should_close() && closes_outside {
            close = true;
        }
        if let Some(path) = go_to {
            self.go(path, shared);
        }
        if let Some(action) = session_action {
            close |= self.tab_session_action(action, shared);
        }
        if close {
            self.dialog = None;
        }
        if open_confirmed && let Some(list) = self.list_mut() {
            list.open_selected_confirmed(&shared.settings);
        }
        if let Some((archives, target)) = extract {
            self.extract_to(ctx, archives, target);
        }
        if let Some((folder, result)) = renamed {
            let done = result.done.len();
            let errors = result.errors;
            if !result.done.is_empty() {
                self.record_undo(UndoEntry::Rename { folder, pairs: result.done }, shared);
            }
            if let Some(list) = self.list_mut() {
                list.refresh();
                match errors.first() {
                    Some((name, e)) => list.show_message(tf!("{} not renamed – “{}”: {}", errors.len(), name, e), true),
                    None => list.show_message(tf!("{} items renamed", done), false),
                }
            }
        }
    }
}

/// "Open 42 files?" – `Some(true)` opens, `Some(false)` cancels.
fn confirm_open_ui(ui: &mut egui::Ui, count: usize) -> Option<bool> {
    ui.set_width(crate::theme::metrics::CONFIRM_WIDTH);
    ui.heading(tf!("Open {} files?", count));
    ui.add_space(6.0);
    ui.label(t("Each file opens in its default application."));
    ui.add_space(16.0);
    let mut answer = None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        if ui.button(t("Cancel")).clicked() {
            answer = Some(false);
        }
        let open = ui.add(egui::Button::new(tf!("Open {} files", count)).fill(ui.visuals().selection.bg_fill));
        if open.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            answer = Some(true);
        }
    });
    answer
}

/// "Close 5 tabs?" – `Some(true)` closes them, `Some(false)` keeps them.
fn confirm_close_ui(ui: &mut egui::Ui, count: usize) -> Option<bool> {
    ui.set_width(crate::theme::metrics::CONFIRM_WIDTH);
    ui.heading(tf!("Close {} tabs?", count));
    ui.add_space(6.0);
    let reopen = crate::commands::Command::get(crate::commands::Cmd::ReopenClosedTab).shortcut_label();
    match reopen {
        Some(keys) => ui.label(tf!("Closed tabs can be reopened with {}.", keys)),
        None => ui.label(t("Closed tabs can be reopened with “Reopen closed tab”.")),
    };
    ui.add_space(16.0);
    let mut answer = None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        if ui.button(t("Cancel")).clicked() {
            answer = Some(false);
        }
        let close = ui.add(egui::Button::new(tf!("Close {} tabs", count)).fill(ui.visuals().selection.bg_fill));
        if close.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            answer = Some(true);
        }
    });
    answer
}

/// "2 file operations are still running" – `Some(request)` to quit (when finished or now), `Some(None)` to stay.
fn confirm_exit_ui(ui: &mut egui::Ui, running: usize) -> Option<Option<super::Request>> {
    ui.set_width(crate::theme::metrics::CONFIRM_WIDTH + 80.0);
    let title = if running == 1 {
        t("A file operation is still running")
    } else {
        &tf!("{} file operations are still running", running)
    };
    ui.heading(title);
    ui.add_space(6.0);
    ui.label(t("filemar can quit when they are done, or cancel them now. Files already copied or moved stay."));
    ui.add_space(16.0);
    let mut answer = None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        if ui.button(t("Keep filemar open")).clicked() {
            answer = Some(None);
        }
        if ui.button(t("Cancel and quit")).clicked() {
            answer = Some(Some(super::Request::ExitNow));
        }
        let wait = ui.add(egui::Button::new(t("Quit when finished")).fill(ui.visuals().selection.bg_fill));
        if wait.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            answer = Some(Some(super::Request::ExitWhenDone));
        }
    });
    answer
}
