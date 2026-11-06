//! Cut, copy and paste of files through the system clipboard, in the formats Explorer, Nautilus and Dolphin use
//! (platform layer). The clipboard is read and written on workers (it may block); pasting starts a copy or move
//! operation into the shown folder (or the selected folder with "Paste into folder"). Cut items stay faded in
//! every window until they are pasted or something else goes to the clipboard.

use super::{App, Shared};
use crate::list::CutMark;
use filemar_core::file_ops::OpKind;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_platform::ClipboardFiles;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

enum ClipMsg {
    /// The clipboard was read for a paste into `target`.
    Read {
        target: PathBuf,
        files: Result<Option<ClipboardFiles>, String>,
    },
    Error(String),
}

pub(super) struct ClipState {
    tx: Sender<ClipMsg>,
    rx: Receiver<ClipMsg>,
    /// A paste is reading the clipboard (a second Ctrl+V meanwhile does nothing).
    reading: bool,
}

impl Default for ClipState {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self { tx, rx, reading: false }
    }
}

impl Shared {
    /// Marks the items of `folder` named `names` as cut (`None`: nothing is cut any more).
    pub fn set_cut(&mut self, cut: Option<(PathBuf, Vec<String>)>) {
        let version = self.cut.as_ref().map_or(0, |c| c.version) + 1;
        self.cut = cut.map(|(folder, names)| CutMark { folder, names: names.into_iter().collect(), version });
    }
}

impl App {
    /// Ctrl+C / Ctrl+X: the selected items go to the clipboard (Ctrl+X: marked for moving).
    pub(super) fn copy_to_clipboard(&mut self, ctx: &egui::Context, cut: bool, shared: &mut Shared) {
        let Some(list) = self.list_mut() else { return };
        let paths = list.selected_paths();
        if paths.is_empty() {
            return;
        }
        let count = paths.len();
        // Items inside a ZIP file can only be copied (they are extracted first).
        let cut = cut && !list.is_read_only();
        let names = paths.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
        // The folder of the items (search hits may lie in a subfolder; several subfolders mark only the first).
        let folder = paths[0].parent().map_or_else(|| list.folder().to_path_buf(), |p| p.to_path_buf());
        shared.set_cut(cut.then_some((folder, names)));
        let what = if count == 1 { t("1 item").to_owned() } else { tf!("{} items", count) };
        let message =
            if cut { tf!("Cut {} – paste with Ctrl+V", what) } else { tf!("Copied {} – paste with Ctrl+V", what) };
        list.show_message(message, false);
        let (platform, tx, ctx) = (shared.platform, self.clip.tx.clone(), ctx.clone());
        let _ = std::thread::Builder::new().name("clipboard".into()).spawn(move || {
            let paths = match crate::archive::materialize(&paths) {
                Ok(paths) => paths,
                Err(e) => {
                    let _ = tx.send(ClipMsg::Error(tf!("Cannot extract from the ZIP file: {}", e)));
                    ctx.request_repaint();
                    return;
                }
            };
            if let Err(e) = platform.set_clipboard_files(&paths, cut) {
                let _ = tx.send(ClipMsg::Error(tf!("Could not use the clipboard: {}", e)));
                ctx.request_repaint();
            }
        });
    }

    /// Ctrl+V: pastes the files on the clipboard into `into` (default: the shown folder).
    pub(super) fn paste(&mut self, ctx: &egui::Context, into: Option<PathBuf>, shared: &Shared) {
        if self.clip.reading {
            return;
        }
        let Some(target) = into.or_else(|| self.list().map(|l| l.folder().to_path_buf())) else {
            return;
        };
        self.clip.reading = true;
        let (platform, tx, ctx) = (shared.platform, self.clip.tx.clone(), ctx.clone());
        let _ = std::thread::Builder::new().name("clipboard".into()).spawn(move || {
            let files = platform.clipboard_files().map_err(|e| e.to_string());
            let _ = tx.send(ClipMsg::Read { target, files });
            ctx.request_repaint();
        });
    }

    /// The selected folder, when exactly one item is selected and it is a folder ("Paste into folder").
    pub(super) fn selected_single_folder(&self) -> Option<PathBuf> {
        let list = self.list()?;
        let paths = list.selected_paths();
        match &paths[..] {
            [one] if list.selected_folders() == 1 => Some(one.clone()),
            _ => None,
        }
    }

    /// Results of the clipboard workers (start of the frame).
    pub(super) fn clipboard_poll(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        while let Ok(msg) = self.clip.rx.try_recv() {
            let message = match msg {
                ClipMsg::Error(e) => Some(e),
                ClipMsg::Read { target, files } => {
                    self.clip.reading = false;
                    match files {
                        Ok(Some(files)) if !files.paths.is_empty() => {
                            self.paste_files(ctx, files, target, shared);
                            None
                        }
                        Ok(_) => Some(t("There are no files on the clipboard").to_owned()),
                        Err(e) => Some(tf!("Could not read the clipboard: {}", e)),
                    }
                }
            };
            if let Some(text) = message
                && let Some(list) = self.list_mut()
            {
                list.show_message(text, true);
            }
        }
    }

    fn paste_files(&mut self, ctx: &egui::Context, files: ClipboardFiles, target: PathBuf, shared: &mut Shared) {
        let kind = if files.cut { OpKind::Move } else { OpKind::Copy };
        shared.ops.start(kind, files.paths, Some(target), &self.id);
        if files.cut {
            // Cut items can be pasted once (Explorer empties the clipboard after moving them).
            shared.set_cut(None);
            let (platform, ctx) = (shared.platform, ctx.clone());
            let _ = std::thread::Builder::new().name("clipboard".into()).spawn(move || {
                let _ = platform.set_clipboard_files(&[], false);
                ctx.request_repaint();
            });
        }
    }
}
