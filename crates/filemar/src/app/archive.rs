//! Extract here, Extract to … and Compress to ZIP: jobs of the operations panel ([`JobSpec`]). Their created items
//! are one undo step and are selected in the lists showing their folder when the job ends.

use super::Root;
use super::file_ops::OpsDialog;
use crate::ops::{self, JobSpec};
use crate::widgets::InputEvent;
use filemar_core::archive::{self, ArchiveFormat};
use filemar_core::file_ops::ConflictPolicy;
use gpui::{AppContext as _, Context, Window};
use std::path::PathBuf;

impl Root {
    fn selected_zip_paths(&self, cx: &gpui::App) -> Vec<PathBuf> {
        let Some(list) = self.active_list() else { return Vec::new() };
        let list = list.read(cx);
        list.selected_items()
            .into_iter()
            .filter(|(p, dir)| {
                !dir && p.file_name().and_then(|n| n.to_str()).is_some_and(crate::archive::is_extractable)
            })
            .map(|(p, _)| p)
            .collect()
    }

    pub(super) fn extract_here(&mut self, cx: &mut Context<Self>) {
        let archives = self.selected_zip_paths(cx);
        let spec = JobSpec::Extract { archives, target: None };
        ops::start_job(spec, ConflictPolicy::Ask, &self.id, None, cx);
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
        let spec = JobSpec::Extract { archives, target: Some(target) };
        ops::start_job(spec, ConflictPolicy::Ask, &self.id, None, cx);
    }

    /// Compresses the selection into a ZIP file next to it (its free name is found on a worker).
    pub(super) fn compress_selected(&mut self, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let list = list.read(cx);
        if !list.accepts_new_items() {
            return;
        }
        let sources = list.selected_paths();
        let dir = list.folder().to_path_buf();
        if sources.is_empty() {
            return;
        }
        let (tx, rx) = futures::channel::oneshot::channel();
        crate::dialogs::spawn_worker("archive name", move || {
            let target = archive::archive_name(&dir, &sources, ArchiveFormat::Zip);
            let _ = tx.send((sources, target));
        });
        cx.spawn(async move |root, cx| {
            let Ok((sources, target)) = rx.await else { return };
            let _ = root.update(cx, |root, cx| {
                let spec = JobSpec::Compress { sources, target, format: ArchiveFormat::Zip, level: None };
                ops::start_job(spec, ConflictPolicy::Ask, &root.id, None, cx);
            });
        })
        .detach();
    }
}
