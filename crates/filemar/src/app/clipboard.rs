//! Cut, copy and paste of files through the system clipboard, in the formats Explorer, Nautilus and Dolphin use
//! (platform layer). The clipboard is read and written on workers (it may block); pasting starts a copy or move
//! operation into the shown folder (or the selected folder with "Paste into folder"), or links to the items
//! ("Paste as link"). Without files on the clipboard Ctrl+V saves an image or text there as a new file. Cut items stay faded in
//! every window ([`CutMark`]) until they are pasted or something else goes to the clipboard.

use super::Root;
use crate::ops::{self, clip::CutMark};
use crate::shared::Shared;
use filemar_core::file_ops::OpKind;
use filemar_core::file_ops::links::LinkKind;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_core::undo::UndoEntry;
use filemar_platform::ClipboardFiles;
use gpui::{Context, Window};
use std::path::PathBuf;

impl Root {
    /// Ctrl+C / Ctrl+X: the selected items go to the clipboard (Ctrl+X: marked for moving).
    pub(super) fn copy_to_clipboard(&mut self, cut: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let list = list.read(cx);
        let paths = list.selected_paths();
        // Items inside a ZIP file can only be copied (they are extracted first).
        let cut = cut && !list.is_read_only();
        let shown = list.folder().to_path_buf();
        self.put_on_clipboard(paths, cut, shown, window, cx);
    }

    /// `paths` go to the clipboard (with `cut` marked for moving; `shown` is the folder when a path has no parent).
    pub(super) fn put_on_clipboard(
        &mut self,
        paths: Vec<PathBuf>,
        cut: bool,
        shown: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let count = paths.len();
        let names = paths.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
        let folder = paths[0].parent().map_or(shown, |p| p.to_path_buf());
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
                    let _ = tx.send(tf!("Cannot extract from the archive: {}", e));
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

    /// Ctrl+V: pastes the files on the clipboard into `into` (default: the shown folder); with `link` as links to
    /// them instead of copies ("Paste as link").
    pub(super) fn paste(
        &mut self,
        into: Option<PathBuf>,
        link: Option<LinkKind>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.fops.clip_reading {
            return;
        }
        let Some(list) = self.active_list() else { return };
        if into.is_none() && list.read(cx).is_read_only() {
            return;
        }
        let paste_into = into.is_some();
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
                    Ok(Some(files)) if !files.paths.is_empty() => match link {
                        Some(kind) => root.make_links(kind, files.paths, target, cx),
                        None => root.paste_files(files, target, cx),
                    },
                    Ok(_) if !paste_into && link.is_none() && root.paste_content(cx) => {}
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

    /// Clipboard content that is not files becomes a new file in the shown folder: an image as "Pasted image.png"
    /// (its format's extension), text as "Pasted text.txt"; the new file is selected for renaming. False when the
    /// clipboard holds neither.
    fn paste_content(&mut self, cx: &mut Context<Self>) -> bool {
        let (Some(list), Some(item)) = (self.active_list(), cx.read_from_clipboard()) else { return false };
        let image = item.entries().iter().find_map(|e| match e {
            gpui::ClipboardEntry::Image(image) => Some(image),
            _ => None,
        });
        let (name, bytes) = match (image, item.text()) {
            (Some(image), _) => (pasted_image_name(image.format), image.bytes.clone()),
            (None, Some(text)) if !text.is_empty() => (t("Pasted text.txt"), text.into_bytes()),
            _ => return false,
        };
        list.update(cx, |l, _| l.create_file_with(name, bytes));
        true
    }

    /// Links of `kind` to `sources` in `target` (on a worker); the new links can be undone like a copy.
    pub fn make_links(&mut self, kind: LinkKind, sources: Vec<PathBuf>, target: PathBuf, cx: &mut Context<Self>) {
        let platform = Shared::get(cx).platform;
        let (tx, rx) = futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new().name("create-links".into()).spawn(move || {
            let symlink = |source: &std::path::Path, link: &std::path::Path| platform.create_symlink(source, link);
            let _ = tx.send(filemar_core::file_ops::links::create_links(&sources, &target, kind, &symlink));
        });
        cx.spawn(async move |root, cx| {
            let Ok(outcome) = rx.await else { return };
            let _ = root.update(cx, |root, cx| {
                if !outcome.created.is_empty() {
                    root.record_undo(UndoEntry::Created { paths: outcome.created.clone() }, cx);
                }
                if let Some((name, e)) = outcome.errors.first() {
                    let text = tf!("{} links not created – “{}”: {}", outcome.errors.len(), name, e);
                    root.show_message(text, true, cx);
                }
            });
        })
        .detach();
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

/// "Pasted image.png" with the extension of `format` (the translations keep the extension).
fn pasted_image_name(format: gpui::ImageFormat) -> &'static str {
    use gpui::ImageFormat as F;
    t(match format {
        F::Png => "Pasted image.png",
        F::Jpeg => "Pasted image.jpg",
        F::Webp => "Pasted image.webp",
        F::Gif => "Pasted image.gif",
        F::Svg => "Pasted image.svg",
        F::Bmp => "Pasted image.bmp",
        F::Tiff => "Pasted image.tiff",
        F::Ico => "Pasted image.ico",
        F::Pnm => "Pasted image.pnm",
    })
}
