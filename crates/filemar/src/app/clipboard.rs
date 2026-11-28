//! Cut, copy and paste of files through the system clipboard, in the formats Explorer, Nautilus and Dolphin use
//! (platform layer). The clipboard is read and written on workers (it may block); pasting starts a copy or move
//! operation into the shown folder (or the selected folder with "Paste into folder"). Without files on the clipboard
//! Ctrl+V saves an image or text there as a new file. Cut items stay faded in every window ([`CutMark`]) until they are pasted or something else goes to the clipboard.

use super::Root;
use crate::commands::Cmd;
use crate::ops::{self, clip::CutMark};
use filemar_fs::transfer::OpKind;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_i18n::tr_mark;
use filemar_platform::ClipboardFiles;
use gpui::{Context, Window};
use std::path::PathBuf;

impl Root {
    /// Ctrl+C / Ctrl+X: the selected items (or the pane's row) go to the clipboard (Ctrl+X: marked for moving;
    /// Cut's rule keeps it from items inside a ZIP file, which can only be copied).
    pub(super) fn copy_to_clipboard(&mut self, cut: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picked) = self.picked(cx) else { return };
        let paths = picked.items.into_iter().map(|(path, _)| path).collect();
        self.put_on_clipboard(paths, cut, picked.folder, window, cx);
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
        let what = filemar_i18n::tn!("common.items", count);
        let message = match (cut, crate::commands::keymap::shortcut_label(Cmd::Paste, cx)) {
            (true, Some(keys)) => tf!("clipboard.cut_paste", what, keys),
            (false, Some(keys)) => tf!("clipboard.copied_paste", what, keys),
            (true, None) => tf!("clipboard.cut", what),
            (false, None) => tf!("clipboard.copied", what),
        };
        self.show_message(message, false, cx);
        if paths.iter().any(|p| filemar_fs::server::is_remote(p)) {
            super::remote_clip::put(paths, cut, cx);
            return;
        }
        let platform = filemar_platform::current();
        let work = move || {
            let paths: Vec<PathBuf> = match crate::remote_files::materialize(&paths) {
                Ok(paths) => paths.into_iter().map(PathBuf::from).collect(),
                Err(e) => return Some(tf!("common.cannot_extract_archive", e)),
            };
            platform
                .clipboard()
                .set_clipboard_files(&paths, cut)
                .err()
                .map(|e| tf!("clipboard.could_not_use_clipboard", e))
        };
        crate::worker::run_in(window, cx, "clipboard", work, |root, error, _, cx| {
            // `None` when it worked.
            if let Some(error) = error.flatten() {
                root.show_message(error, true, cx);
            }
        });
    }

    /// Ctrl+V: pastes the files on the clipboard into `into` (default: the shown folder).
    pub(super) fn paste(&mut self, into: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if self.fops.clip_reading() {
            return;
        }
        let Some(list) = self.active_list() else { return };
        if into.is_none() && list.read(cx).is_read_only() {
            return;
        }
        let paste_into = into.is_some();
        let Some(target) = into.or_else(|| Some(list.read(cx).folder().to_path_buf())) else { return };
        if let Some((paths, cut)) = super::remote_clip::current(cx) {
            if cut {
                super::remote_clip::clear(cx);
            }
            self.paste_files(ClipboardFiles { paths, cut }, target, cx);
            return;
        }
        self.fops.set_clip_reading(true);
        let platform = filemar_platform::current();
        let work = move || platform.clipboard().clipboard_files().map_err(|e| e.to_string());
        crate::worker::run_in(window, cx, "clipboard", work, move |root, files, _, cx| {
            let files = files.unwrap_or_else(|| Err(t("clipboard.read_failed").to_owned()));
            root.fops.set_clip_reading(false);
            match files {
                Ok(Some(files)) if !files.paths.is_empty() => root.paste_files(files, target, cx),
                Ok(_) if !paste_into && root.paste_content(cx) => {}
                Ok(_) => root.show_message(t("clipboard.there_no_files_clipboard").to_owned(), true, cx),
                Err(e) => root.show_message(tf!("clipboard.read_failed_error", e), true, cx),
            }
        });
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
            (None, Some(text)) if !text.is_empty() => (t("clipboard.pasted_text_txt"), text.into_bytes()),
            _ => return false,
        };
        list.update(cx, |l, _| l.create_file_with(name, bytes));
        true
    }

    /// Symbolic links to `sources` in `target` (a drop with Alt or Ctrl+Shift), as a job of the operations panel; the new links can be undone like
    /// a copy.
    pub(crate) fn make_links(&mut self, sources: Vec<PathBuf>, target: PathBuf, cx: &mut Context<Self>) {
        let spec = ops::JobSpec::Links { sources, target, names: Vec::new() };
        ops::start_job(spec, filemar_fs::transfer::ConflictPolicy::Ask, &self.id, cx);
    }

    fn paste_files(&mut self, files: ClipboardFiles, target: PathBuf, cx: &mut Context<Self>) {
        let kind = if files.cut { OpKind::Move } else { OpKind::Copy };
        ops::start(kind, files.paths, Some(target), &self.id, cx);
        if files.cut {
            // Cut items can be pasted once (Explorer empties the clipboard after moving them).
            CutMark::set(None, cx);
            let platform = filemar_platform::current();
            let _ = std::thread::Builder::new().name("clipboard".into()).spawn(move || {
                let _ = platform.clipboard().set_clipboard_files(&[], false);
            });
        }
    }
}

/// "Pasted image.png" with the extension of `format` (the translations keep the extension).
fn pasted_image_name(format: gpui::ImageFormat) -> &'static str {
    use gpui::ImageFormat as F;
    t(match format {
        F::Png => tr_mark!("clipboard.pasted_image_png"),
        F::Jpeg => tr_mark!("clipboard.pasted_image_jpg"),
        F::Webp => tr_mark!("clipboard.pasted_image_webp"),
        F::Gif => tr_mark!("clipboard.pasted_image_gif"),
        F::Svg => tr_mark!("clipboard.pasted_image_svg"),
        F::Bmp => tr_mark!("clipboard.pasted_image_bmp"),
        F::Tiff => tr_mark!("clipboard.pasted_image_tiff"),
        F::Ico => tr_mark!("clipboard.pasted_image_ico"),
        F::Pnm => tr_mark!("clipboard.pasted_image_pnm"),
    })
}
