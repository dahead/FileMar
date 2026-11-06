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

    pub(super) fn dialog_ui(&mut self, ctx: &egui::Context, shared: &mut Shared, p: &'static Palette) {
        let Some(dialog) = self.dialog.as_mut() else { return };
        let mut close = false;
        let mut renamed = None;
        let mut extract = None;
        let modal = egui::Modal::new(egui::Id::unique("app_dialog")).show(ctx, |ui| match dialog {
            Dialog::ExtractTo(d) => match super::archive::extract_to_ui(ui, d) {
                Some(super::archive::ExtractToAnswer::Cancel) => close = true,
                Some(super::archive::ExtractToAnswer::Extract(archives, target)) => {
                    extract = Some((archives, target));
                    close = true;
                }
                None => {}
            },
            Dialog::Properties(props) => close = props.ui(ui, p),
            Dialog::Settings(settings) => close = settings.ui(ui, shared, p),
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
            Some(Dialog::Properties(_)) => true,
            Some(Dialog::Settings(s)) => !s.captures_keys(),
            _ => false,
        };
        if modal.should_close() && closes_outside {
            close = true;
        }
        if close {
            self.dialog = None;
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
