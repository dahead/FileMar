//! Extract here, Extract to … and Compress to ZIP: run on workers; the created items become one undo step, the list
//! refreshes and selects them, the status bar reports the result.

use super::{App, Shared};
use crate::dialogs::Dialog;
use filemar_core::control::Control;
use filemar_core::undo::UndoEntry;
use filemar_core::zip_archive;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

pub(super) struct ArchiveDone {
    created: Vec<PathBuf>,
    message: String,
    error: bool,
}

pub(super) struct ArchiveState {
    tx: Sender<ArchiveDone>,
    rx: Receiver<ArchiveDone>,
}

impl Default for ArchiveState {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self { tx, rx }
    }
}

/// The "Extract to" dialog: the target folder, prefilled next to the archive.
pub struct ExtractTo {
    pub archives: Vec<PathBuf>,
    pub target: String,
    focused: bool,
}

impl App {
    fn selected_zip_paths(&self) -> Vec<PathBuf> {
        let Some(list) = self.list() else { return Vec::new() };
        list.selected_paths()
            .into_iter()
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(crate::archive::is_zip_name))
            .collect()
    }

    fn spawn_archive_job(&self, ctx: &egui::Context, job: impl FnOnce() -> ArchiveDone + Send + 'static) {
        let (tx, ctx) = (self.archive.tx.clone(), ctx.clone());
        let _ = std::thread::Builder::new().name("archive".into()).spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }

    pub(super) fn extract_here(&mut self, ctx: &egui::Context) {
        let archives = self.selected_zip_paths();
        self.message("Extracting …", false);
        self.spawn_archive_job(ctx, move || {
            let control = Control::new();
            let mut done = ArchiveDone { created: Vec::new(), message: String::new(), error: false };
            for archive in &archives {
                match zip_archive::extract_here(archive, &control) {
                    Ok((_, result)) => {
                        done.created.extend(result.created);
                        if let Some((name, e)) = result.errors.first() {
                            done.message = format!("Some items were not extracted – “{name}”: {e}");
                            done.error = true;
                        }
                    }
                    Err(e) => {
                        done.message = format!("Cannot extract “{}”: {e}", name_of(archive));
                        done.error = true;
                    }
                }
            }
            if !done.error {
                done.message = format!(
                    "Extracted into {}",
                    done.created.iter().map(|p| name_of(p)).collect::<Vec<_>>().join(", ")
                );
            }
            done
        });
    }

    pub(super) fn open_extract_to(&mut self) {
        let archives = self.selected_zip_paths();
        let Some(first) = archives.first() else { return };
        let stem = first.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let target = first.with_file_name(stem).to_string_lossy().into_owned();
        self.dialog = Some(Dialog::ExtractTo(ExtractTo { archives, target, focused: false }));
    }

    pub(super) fn extract_to(&mut self, ctx: &egui::Context, archives: Vec<PathBuf>, target: PathBuf) {
        self.message("Extracting …", false);
        self.spawn_archive_job(ctx, move || {
            let control = Control::new();
            let mut done = ArchiveDone { created: Vec::new(), message: String::new(), error: false };
            for archive in &archives {
                match zip_archive::extract(archive, &[], &target, false, &control) {
                    Ok(result) => {
                        done.created.extend(result.created);
                        if !result.skipped.is_empty() {
                            done.message =
                                format!("{} existing items were kept (not overwritten)", result.skipped.len());
                        }
                    }
                    Err(e) => {
                        done.message = format!("Cannot extract “{}”: {e}", name_of(archive));
                        done.error = true;
                    }
                }
            }
            if done.message.is_empty() {
                done.message = format!("Extracted to {}", target.display());
            }
            done
        });
    }

    pub(super) fn compress_selected(&mut self, ctx: &egui::Context) {
        let Some(list) = self.list() else { return };
        let sources = list.selected_paths();
        let dir = list.folder().to_path_buf();
        if sources.is_empty() {
            return;
        }
        self.message("Compressing …", false);
        self.spawn_archive_job(ctx, move || {
            let target = zip_archive::archive_name(&dir, &sources);
            match zip_archive::compress(&sources, &target, &Control::new()) {
                Ok(()) => ArchiveDone {
                    message: format!("Created “{}”", name_of(&target)),
                    created: vec![target],
                    error: false,
                },
                Err(e) => ArchiveDone {
                    created: Vec::new(),
                    message: format!("Cannot create the ZIP file: {e}"),
                    error: true,
                },
            }
        });
    }

    fn message(&mut self, text: &str, error: bool) {
        if let Some(list) = self.list_mut() {
            list.show_message(text.to_owned(), error);
        }
    }

    /// Results of finished archive jobs.
    pub(super) fn archive_poll(&mut self, shared: &mut Shared) {
        while let Ok(done) = self.archive.rx.try_recv() {
            if !done.created.is_empty() {
                self.record_undo(UndoEntry::Created { paths: done.created.clone() }, shared);
            }
            if let Some(list) = self.list_mut() {
                list.refresh();
                let names = done.created.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
                list.reselect_names(names.collect());
                list.show_message(done.message, done.error);
            }
        }
    }
}

/// What the "Extract to" dialog asks for.
pub(super) enum ExtractToAnswer {
    Cancel,
    Extract(Vec<PathBuf>, PathBuf),
}

/// The "Extract to" dialog contents.
pub(super) fn extract_to_ui(ui: &mut egui::Ui, dialog: &mut ExtractTo) -> Option<ExtractToAnswer> {
    use crate::theme::metrics as m;
    ui.set_width(m::DIALOG_WIDTH + 120.0);
    ui.label(egui::RichText::new("Extract to").size(m::FONT_HEADING).strong());
    ui.add_space(8.0);
    ui.label("Target folder (created if needed; existing files are kept):");
    let field = ui.add(egui::TextEdit::singleline(&mut dialog.target).desired_width(f32::INFINITY));
    if !dialog.focused {
        dialog.focused = true;
        field.request_focus();
    }
    ui.add_space(12.0);
    let (enter, escape) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
    let mut answer = escape.then_some(ExtractToAnswer::Cancel);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button("Cancel").clicked() {
            answer = Some(ExtractToAnswer::Cancel);
        }
        let valid = !dialog.target.trim().is_empty();
        let extract = ui.add_enabled(valid, egui::Button::new(egui::RichText::new("Extract").strong()));
        if valid && (extract.clicked() || enter) {
            answer = Some(ExtractToAnswer::Extract(dialog.archives.clone(), PathBuf::from(dialog.target.trim())));
        }
    });
    answer
}

fn name_of(path: &std::path::Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
