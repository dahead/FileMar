//! Extract here, Extract to … and Compress to ZIP: run on workers; the created items become one undo step, the list
//! reloads with the first of them selected, the status bar reports the result ("Extracting …" meanwhile).

use super::Root;
use super::file_ops::OpsDialog;
use crate::widgets::InputEvent;
use filemar_core::archive;
use filemar_core::control::Control;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_core::undo::UndoEntry;
use gpui::{AppContext as _, Context, Window};
use std::path::{Path, PathBuf};

struct ArchiveDone {
    created: Vec<PathBuf>,
    message: String,
    error: bool,
}

impl ArchiveDone {
    fn new() -> Self {
        ArchiveDone { created: Vec::new(), message: String::new(), error: false }
    }
}

impl Root {
    fn selected_zip_paths(&self, cx: &gpui::App) -> Vec<PathBuf> {
        let Some(list) = self.active_list() else { return Vec::new() };
        let list = list.read(cx);
        list.selected_items()
            .into_iter()
            .filter(|(p, dir)| {
                !dir && p.file_name().and_then(|n| n.to_str()).is_some_and(crate::archive::is_archive_name)
            })
            .map(|(p, _)| p)
            .collect()
    }

    /// Runs `job` on a worker and applies its result in this window.
    fn spawn_archive_job(&mut self, cx: &mut Context<Self>, job: impl FnOnce() -> ArchiveDone + Send + 'static) {
        let (tx, rx) = futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new().name("archive".into()).spawn(move || {
            let _ = tx.send(job());
        });
        cx.spawn(async move |root, cx| {
            let Ok(done) = rx.await else { return };
            let _ = root.update(cx, |root, cx| root.archive_done(done, cx));
        })
        .detach();
    }

    pub(super) fn extract_here(&mut self, cx: &mut Context<Self>) {
        let archives = self.selected_zip_paths(cx);
        if archives.is_empty() {
            return;
        }
        self.show_message(t("Extracting …").to_owned(), false, cx);
        self.spawn_archive_job(cx, move || {
            let control = Control::new();
            let mut done = ArchiveDone::new();
            for archive in &archives {
                match archive::extract_here(archive, &control) {
                    Ok((_, result)) => {
                        done.created.extend(result.created);
                        if let Some((name, e)) = result.errors.first() {
                            done.message = tf!("Some items were not extracted – “{}”: {}", name, e);
                            done.error = true;
                        }
                    }
                    Err(e) => {
                        done.message = tf!("Cannot extract “{}”: {}", name_of(archive), e);
                        done.error = true;
                    }
                }
            }
            if !done.error {
                done.message =
                    tf!("Extracted into {}", done.created.iter().map(|p| name_of(p)).collect::<Vec<_>>().join(", "));
            }
            done
        });
    }

    /// "Extract to": asks for the target folder, prefilled next to the archive.
    pub(super) fn open_extract_to(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let archives = self.selected_zip_paths(cx);
        let Some(first) = archives.first() else { return };
        let stem = first.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let target = first.with_file_name(stem).to_string_lossy().into_owned();
        let input = cx.new(|cx| {
            let mut input = crate::widgets::TextInput::new(window, cx);
            input.set_text(target, cx);
            input.select_all(cx);
            input
        });
        // The field takes Enter and Esc itself and reports them.
        let sub = cx.subscribe_in(&input, window, |root, _, event: &InputEvent, window, cx| match event {
            InputEvent::Submit => root.ops_dialog_accept(window, cx),
            InputEvent::Cancel => root.close_ops_dialog(window, cx),
            _ => {}
        });
        self.open_ops_dialog(OpsDialog::ExtractTo(archives, input, sub), window, cx);
    }

    pub(super) fn extract_to(&mut self, archives: Vec<PathBuf>, target: PathBuf, cx: &mut Context<Self>) {
        self.show_message(t("Extracting …").to_owned(), false, cx);
        self.spawn_archive_job(cx, move || {
            let control = Control::new();
            let mut done = ArchiveDone::new();
            for archive in &archives {
                match archive::extract(archive, &[], &target, false, &control) {
                    Ok(result) => {
                        done.created.extend(result.created);
                        if !result.skipped.is_empty() {
                            done.message = tf!("{} existing items were kept (not overwritten)", result.skipped.len());
                        }
                    }
                    Err(e) => {
                        done.message = tf!("Cannot extract “{}”: {}", name_of(archive), e);
                        done.error = true;
                    }
                }
            }
            if done.message.is_empty() {
                done.message = tf!("Extracted to {}", target.display());
            }
            done
        });
    }

    pub(super) fn compress_selected(&mut self, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let list = list.read(cx);
        if list.is_read_only() {
            return;
        }
        let sources = list.selected_paths();
        let dir = list.folder().to_path_buf();
        if sources.is_empty() {
            return;
        }
        self.show_message(t("Compressing …").to_owned(), false, cx);
        self.spawn_archive_job(cx, move || {
            let target = archive::archive_name(&dir, &sources);
            match archive::compress(&sources, &target, &Control::new()) {
                Ok(()) => {
                    ArchiveDone {
                        message: tf!("Created “{}”", name_of(&target)), created: vec![target], error: false
                    }
                }
                Err(e) => {
                    ArchiveDone { created: Vec::new(), message: tf!("Cannot create the ZIP file: {}", e), error: true }
                }
            }
        });
    }

    fn archive_done(&mut self, done: ArchiveDone, cx: &mut Context<Self>) {
        if let Some(list) = self.active_list() {
            // The shown folder reloads with the created item in it (or the folder holding it) selected.
            let folder = list.read(cx).folder().to_path_buf();
            let first = done.created.first();
            let select = first.and_then(|p| p.ancestors().find(|a| a.parent() == Some(folder.as_path())));
            let select = select.and_then(Path::file_name).map(|n| n.to_os_string());
            list.update(cx, |l, cx| l.refresh_selecting(select, cx));
        }
        if !done.created.is_empty() {
            self.record_undo(UndoEntry::Created { paths: done.created.clone() }, cx);
        }
        self.show_message(done.message, done.error, cx);
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
