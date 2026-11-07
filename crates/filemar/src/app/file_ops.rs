//! The window's side of the file operations: starting them (delete, move to trash), the "File operations" panel and
//! its status bar entry, the confirmation for permanent deletes, and undo (Ctrl+Z) with the window's undo stack.

use super::{App, Shared};
use crate::ops::{self, POLL_INTERVAL};
use crate::theme::{self, metrics as m};
use egui::{Key, RichText, Sense};
use filemar_core::file_ops::OpKind;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_core::undo::{self, UndoEntry, UndoStack};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Result of an undo run on a worker: the entry and what could not be reverted.
type UndoResult = (UndoEntry, Vec<(PathBuf, String)>);

pub(super) struct FileOpsState {
    /// The "File operations" panel is shown in this window.
    pub panel_open: bool,
    /// `Operations::finished` last seen (search results recheck their hits when it changes).
    finished_seen: u64,
    /// Paths waiting for the "Delete permanently" confirmation.
    confirm_delete: Option<Vec<PathBuf>>,
    /// Enter / Esc pressed this frame while the confirmation is open (taken away from everything else).
    confirm_keys: (bool, bool),
    pub undo: UndoStack,
    undo_running: bool,
    undo_tx: Sender<UndoResult>,
    undo_rx: Receiver<UndoResult>,
}

impl Default for FileOpsState {
    fn default() -> Self {
        let (undo_tx, undo_rx) = channel();
        Self {
            panel_open: false,
            finished_seen: 0,
            confirm_delete: None,
            confirm_keys: (false, false),
            undo: UndoStack::default(),
            undo_running: false,
            undo_tx,
            undo_rx,
        }
    }
}

impl App {
    /// A modal dialog is open: commands and the file list get no keys.
    /// Selects what a finished copy or move (paste, drop) created, in the lists showing the target folder.
    fn select_results(&mut self, entry: &filemar_core::undo::UndoEntry) {
        use filemar_core::undo::UndoEntry;
        let targets: Vec<&std::path::Path> = match entry {
            UndoEntry::Created { paths } => paths.iter().map(|p| p.as_path()).collect(),
            UndoEntry::Move { pairs } => pairs.iter().map(|(_, to)| to.as_path()).collect(),
            UndoEntry::Rename { .. } | UndoEntry::Trashed { .. } => return,
        };
        let Some(folder) = targets.first().and_then(|p| p.parent()) else { return };
        let names: Vec<String> = targets
            .iter()
            .filter(|p| p.parent() == Some(folder))
            .filter_map(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .collect();
        let lists = [self.tabs.active_list_mut(), self.second.as_mut().map(|s| &mut s.list)];
        for list in lists.into_iter().flatten().filter(|l| l.folder() == folder) {
            // Reload now: the new items may not be listed yet; the selection applies when the reload is done.
            list.refresh();
            list.reselect_names(names.clone());
        }
    }

    pub(super) fn modal_open(&self) -> bool {
        self.ops.confirm_delete.is_some() || self.dialog.is_some()
    }

    /// Start of the frame: progress and results of the operations and of undo; while the confirmation is open
    /// its keys are taken out of the input so the list and the shortcuts do not see them.
    pub(super) fn file_ops_begin(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        if self.ops.confirm_delete.is_some() {
            self.ops.confirm_keys = ctx.input_mut(|i| {
                let keys = (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape));
                i.events.retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_)));
                keys
            });
        }
        shared.ops.poll();
        if shared.ops.finished != self.ops.finished_seen {
            self.ops.finished_seen = shared.ops.finished;
            for list in self.tabs.tabs.iter_mut().filter_map(|t| t.list.as_mut()) {
                list.recheck_results();
            }
        }
        for entry in shared.ops.take_undo(&self.id) {
            self.select_results(&entry);
            self.ops.undo.push(entry);
        }
        if !shared.ops.moved.is_empty() {
            let moved = std::mem::take(&mut shared.ops.moved);
            if !shared.settings.folder_colors.is_empty() {
                for (from, to) in &moved {
                    shared.settings.folder_colors.move_path(from, to);
                }
                shared.save_settings();
            }
        }
        if shared.ops.claim_panel(&self.id) {
            if !self.ops.panel_open && shared.ops.any_conflict() && !ctx.input(|i| i.focused) {
                let attention = egui::UserAttentionType::Informational;
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(attention));
            }
            self.ops.panel_open = true;
        }
        if shared.ops.active_count() > 0 {
            ctx.request_repaint_after(POLL_INTERVAL);
        }
        while let Ok((entry, errors)) = self.ops.undo_rx.try_recv() {
            self.ops.undo_running = false;
            self.undo_finished(entry, errors, shared);
        }
    }

    /// End of the frame: the panel and the confirmation dialog (both float above the window's content).
    pub(super) fn file_ops_show(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let palette = theme::palette_ctx(shared.settings.theme, ctx);
        ops::show_panel(ctx, &mut self.ops.panel_open, &mut shared.ops, palette, self.reduced_motion);
        self.confirm_delete_dialog(ctx, shared);
    }

    /// Delete: to the trash (undoable). Permanently (Shift+Del): after a confirmation.
    pub(super) fn delete_selected(&mut self, permanent: bool, shared: &mut Shared) {
        let Some(list) = self.list() else { return };
        let paths = list.selected_paths();
        if paths.is_empty() {
            return;
        }
        if permanent {
            self.ops.confirm_delete = Some(paths);
        } else {
            shared.ops.start(OpKind::Trash, paths, None, &self.id);
        }
    }

    fn confirm_delete_dialog(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let Some(paths) = &self.ops.confirm_delete else { return };
        let question = match &paths[..] {
            [one] => {
                let name = one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                tf!("Permanently delete “{}”?", name)
            }
            _ => tf!("Permanently delete {} items?", paths.len()),
        };
        let mut answer = None;
        let palette = crate::theme::palette_ctx(shared.settings.theme, ctx);
        let frame = crate::theme::dialog_frame(ctx, palette);
        let modal = egui::Modal::new(egui::Id::unique("confirm_delete")).frame(frame).show(ctx, |ui| {
            ui.set_width(m::DIALOG_WIDTH);
            ui.label(RichText::new(t("Delete permanently")).size(m::FONT_HEADING).strong());
            ui.add_space(8.0);
            ui.label(&question);
            ui.label(RichText::new(t("This cannot be undone.")).weak());
            ui.add_space(16.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(t("Cancel")).clicked() {
                    answer = Some(false);
                }
                let delete = ui.add(egui::Button::new(RichText::new(t("Delete")).strong()));
                if delete.clicked() {
                    answer = Some(true);
                }
            });
        });
        let (enter, escape) = std::mem::take(&mut self.ops.confirm_keys);
        if enter {
            answer.get_or_insert(true);
        }
        if escape || modal.backdrop_response.clicked() {
            answer.get_or_insert(false);
        }
        match answer {
            Some(true) => {
                let paths = self.ops.confirm_delete.take().unwrap_or_default();
                shared.ops.start(OpKind::Delete, paths, None, &self.id);
            }
            Some(false) => self.ops.confirm_delete = None,
            None => {}
        }
    }

    /// An undoable change made by this window (rename, new folder). Folder colors follow renamed folders.
    pub(super) fn record_undo(&mut self, entry: UndoEntry, shared: &mut Shared) {
        if let UndoEntry::Rename { folder, pairs } = &entry
            && !shared.settings.folder_colors.is_empty()
        {
            for (old, new) in pairs {
                shared.settings.folder_colors.move_path(&folder.join(old), &folder.join(new));
            }
            shared.save_settings();
        }
        self.ops.undo.push(entry);
    }

    pub(super) fn can_undo(&self) -> bool {
        !self.ops.undo_running && !self.ops.undo.is_empty()
    }

    /// Ctrl+Z: reverts the newest entry on a worker.
    pub(super) fn undo(&mut self, ctx: &egui::Context, shared: &Shared) {
        if self.ops.undo_running {
            return;
        }
        let Some(entry) = self.ops.undo.pop() else { return };
        self.ops.undo_running = true;
        let (case, trash, tx, ctx) =
            (shared.platform.path_case(), shared.platform.trash(), self.ops.undo_tx.clone(), ctx.clone());
        let _ = std::thread::Builder::new().name("undo".into()).spawn(move || {
            let errors = undo::undo(&entry, case, &trash, None);
            let _ = tx.send((entry, errors));
            ctx.request_repaint();
        });
    }

    fn undo_finished(&mut self, entry: UndoEntry, errors: Vec<(PathBuf, String)>, shared: &mut Shared) {
        // Folder colors go back with the renamed or moved folders that were reverted.
        let failed = |p: &std::path::Path| errors.iter().any(|(e, _)| e == p);
        let mut colors_moved = false;
        if !shared.settings.folder_colors.is_empty() {
            match &entry {
                UndoEntry::Rename { folder, pairs } => {
                    for (old, new) in pairs.iter().filter(|(_, new)| !failed(&folder.join(new))) {
                        shared.settings.folder_colors.move_path(&folder.join(new), &folder.join(old));
                        colors_moved = true;
                    }
                }
                UndoEntry::Move { pairs } => {
                    for (from, to) in pairs.iter().filter(|(_, to)| !failed(to)) {
                        shared.settings.folder_colors.move_path(to, from);
                        colors_moved = true;
                    }
                }
                UndoEntry::Created { .. } | UndoEntry::Trashed { .. } => {}
            }
        }
        if colors_moved {
            shared.save_settings();
        }
        let what = match entry {
            UndoEntry::Rename { .. } => t("rename"),
            UndoEntry::Move { .. } => t("move"),
            UndoEntry::Created { .. } => t("copy"),
            UndoEntry::Trashed { .. } => t("delete"),
        };
        let message = match &errors[..] {
            [] => (tf!("Undone: {}", what), false),
            [(path, e)] => (tf!("Could not undo {} for “{}”: {}", what, path.display(), e), true),
            [(_, e), ..] => (tf!("Could not undo {} for {} items: {}", what, errors.len(), e), true),
        };
        if let Some(list) = self.list_mut() {
            list.show_message(message.0, message.1);
        }
    }

    /// Status bar entry: overall progress and summary while operations run (or finished with errors); a click
    /// opens the panel.
    pub(super) fn ops_status(&mut self, ui: &mut egui::Ui, shared: &Shared) {
        let ops = &shared.ops;
        let active = ops.active_count();
        if active == 0 && ops.error_count() == 0 {
            return;
        }
        let palette = theme::palette(shared.settings.theme, ui);
        let color = if ops.any_conflict() {
            ui.visuals().warn_fg_color
        } else if active == 0 {
            ui.visuals().error_fg_color
        } else {
            palette.text_secondary
        };
        let font = egui::TextStyle::Small.resolve(ui.style());
        let inner = ui.scope(|ui| {
            ui.set_max_width(m::OPS_STATUS_MAX_WIDTH);
            ui.add(
                egui::Label::new(RichText::new(ops.summary()).font(font).color(color)).truncate().sense(Sense::click()),
            )
        });
        if active > 0 {
            ui.scope(|ui| {
                ui.set_width(m::OPS_STATUS_BAR_WIDTH);
                let id = egui::Id::unique("ops_status_bar");
                let indeterminate = ops.is_indeterminate();
                ops::progress_bar(ui, id, ops.fraction(), indeterminate, 4.0, palette, self.reduced_motion);
            });
        }
        let resp = inner.inner.on_hover_text(t("Show file operations"));
        if resp.clicked() {
            self.ops.panel_open = true;
        }
    }
}
