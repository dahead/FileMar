//! Opening and showing the window's modal dialogs (properties, batch rename) and applying their results.

use super::{App, Shared};
use crate::dialogs::{BatchRename, Dialog, Properties, RenameOutcome};
use crate::theme::Palette;
use filemar_core::undo::UndoEntry;

impl App {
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
            list.show_message("Items from several folders cannot be renamed together.".into(), true);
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
        if modal.should_close() && matches!(self.dialog, Some(Dialog::Properties(_))) {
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
                    Some((name, e)) => list.show_message(format!("{} not renamed – “{name}”: {e}", errors.len()), true),
                    None => list.show_message(format!("{done} items renamed"), false),
                }
            }
        }
    }
}
