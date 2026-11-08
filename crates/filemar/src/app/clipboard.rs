//! Cut, copy and paste of files through the system clipboard, in the formats Explorer, Nautilus and Dolphin use
//! (platform layer). The clipboard is read and written on workers (it may block); pasting starts a copy or move
//! operation into the shown folder (or the selected folder with "Paste into folder"). Cut items stay faded in
//! every window ([`CutMark`]) until they are pasted or something else goes to the clipboard.

use super::Root;
use crate::ops::{self, clip::CutMark};
use crate::shared::Shared;
use filemar_core::file_ops::OpKind;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_platform::ClipboardFiles;
use gpui::{Context, Window};
use std::path::PathBuf;

impl Root {
    /// Ctrl+C / Ctrl+X: the selected items go to the clipboard (Ctrl+X: marked for moving).
    pub(super) fn copy_to_clipboard(&mut self, cut: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let list = list.read(cx);
        let paths = list.selected_paths();
        if paths.is_empty() {
            return;
        }
        let count = paths.len();
        // Items inside a ZIP file can only be copied (they are extracted first).
        let cut = cut && !list.is_read_only();
        let names = paths.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
        let folder = paths[0].parent().map_or_else(|| list.folder().to_path_buf(), |p| p.to_path_buf());
        CutMark::set(cut.then_some((folder, names)), cx);
        let what = if count == 1 { t("1 item").to_owned() } else { tf!("{} items", count) };
        let message =
            if cut { tf!("Cut {} – paste with Ctrl+V", what) } else { tf!("Copied {} – paste with Ctrl+V", what) };
        self.show_message(message, false, cx);
        let platform = Shared::get(cx).platform;
        let (tx, rx) = futures::channel::oneshot::channel::<String>();
        let _ = std::thread::Builder::new().name("clipboard".into()).spawn(move || {
            let paths = match crate::archive::materialize(&paths) {
                Ok(paths) => paths,
                Err(e) => {
                    let _ = tx.send(tf!("Cannot extract from the ZIP file: {}", e));
                    return;
                }
            };
            if let Err(e) = platform.set_clipboard_files(&paths, cut) {
                let _ = tx.send(tf!("Could not use the clipboard: {}", e));
            }
        });
        cx.spawn_in(window, async move |root, cx| {
            // Nothing is sent when it worked (the sender is dropped).
            if let Ok(error) = rx.await {
                let _ = root.update(cx, |root, cx| root.show_message(error, true, cx));
            }
        })
        .detach();
    }

    /// Ctrl+V: pastes the files on the clipboard into `into` (default: the shown folder).
    pub(super) fn paste(&mut self, into: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if self.fops.clip_reading {
            return;
        }
        let Some(list) = self.active_list() else { return };
        if into.is_none() && list.read(cx).is_read_only() {
            return;
        }
        let Some(target) = into.or_else(|| Some(list.read(cx).folder().to_path_buf())) else { return };
        self.fops.clip_reading = true;
        let platform = Shared::get(cx).platform;
        let (tx, rx) = futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new().name("clipboard".into()).spawn(move || {
            let _ = tx.send(platform.clipboard_files().map_err(|e| e.to_string()));
        });
        cx.spawn_in(window, async move |root, cx| {
            let files = rx.await.unwrap_or_else(|_| Err(t("The clipboard could not be read").to_owned()));
            let _ = root.update(cx, |root, cx| {
                root.fops.clip_reading = false;
                match files {
                    Ok(Some(files)) if !files.paths.is_empty() => root.paste_files(files, target, cx),
                    Ok(_) => root.show_message(t("There are no files on the clipboard").to_owned(), true, cx),
                    Err(e) => root.show_message(tf!("Could not read the clipboard: {}", e), true, cx),
                }
            });
        })
        .detach();
    }

    /// The selected folder, when exactly one item is selected and it is a folder ("Paste into folder").
    pub(super) fn selected_single_folder(&self, cx: &gpui::App) -> Option<PathBuf> {
        let list = self.active_list()?;
        let list = list.read(cx);
        match &list.selected_items()[..] {
            [(path, true)] => Some(path.clone()),
            _ => None,
        }
    }

    fn paste_files(&mut self, files: ClipboardFiles, target: PathBuf, cx: &mut Context<Self>) {
        let kind = if files.cut { OpKind::Move } else { OpKind::Copy };
        ops::start(kind, files.paths, Some(target), &self.id, cx);
        if files.cut {
            // Cut items can be pasted once (Explorer empties the clipboard after moving them).
            CutMark::set(None, cx);
            let platform = Shared::get(cx).platform;
            let _ = std::thread::Builder::new().name("clipboard".into()).spawn(move || {
                let _ = platform.set_clipboard_files(&[], false);
            });
        }
    }
}
