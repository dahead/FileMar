//! Cut, copy and paste of files through the system clipboard, in the formats Explorer, Nautilus and Dolphin use
//! (platform layer). The clipboard is read and written on workers (it may block); pasting starts a copy or move
//! operation into the shown folder (or the selected folder with "Paste into folder"). Without files on the clipboard
//! Ctrl+V saves an image or text there as a new file. Cut items stay faded in every window ([`CutMark`]) until they
//! are pasted or something else goes to the clipboard; Esc takes what filemar cut or copied off it again.

use super::file_ops;
use super::file_ops::Transfers;
use super::part::WinCx;
use crate::action_error::Action;
use crate::list::{ListPane, ShownList};
use crate::ops::{self, clip::CutMark, clip::OwnClip};
use crate::sidebar::Row;
use filemar_core::session::WindowId;
use filemar_fs::path::{LocalPath, Place};
use filemar_fs::transfer::{LinkName, NewLink, TransferMode};
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_platform::{ClipboardFiles, ClipboardIntent};
use filemar_ui_base::notice::Notice;
use gpui::{App, Entity};
use std::path::PathBuf;

impl Transfers {
    /// Esc that nothing else took: the items filemar cut or copied leave the clipboard again, as in Explorer – local
    /// files only while the clipboard still holds them (checked on a worker), and the cut items are no longer
    /// faded. False when filemar has none there.
    pub(super) fn cancel_clipboard(&mut self, wcx: &mut WinCx<'_, '_>) -> bool {
        if let Some(intent) = super::remote_clip::cancel(wcx.cx) {
            CutMark::set(None, wcx.cx);
            self.show_message(Notice::info(cancelled_text(intent)), wcx.cx);
            return true;
        }
        let Some(own) = OwnClip::take(wcx.cx) else { return false };
        let platform = filemar_platform::current();
        let work = move || {
            let clipboard = platform.clipboard();
            let still_there = clipboard.clipboard_files().ok().flatten().is_some_and(|f| f.paths == own.paths);
            let taken = still_there && clipboard.set_clipboard_files(&[], ClipboardIntent::Copy).is_ok();
            taken.then_some(own.intent)
        };
        filemar_ui_base::worker::run_in(wcx.window, wcx.cx, "clipboard", work, |root, taken, _, cx| {
            // Gone from the clipboard either way: nothing stays faded.
            CutMark::set(None, cx);
            if let Some(Some(intent)) = taken {
                root.show_message(Notice::info(cancelled_text(intent)), cx);
            }
        });
        true
    }

    /// Ctrl+V: pastes the files on the clipboard into `into` (default: the shown folder).
    fn paste(&mut self, into: Option<PathBuf>, wcx: &mut WinCx<'_, '_>) {
        if self.clip_reading() {
            return;
        }
        let Some(list) = wcx.read.active_list() else { return };
        if into.is_none() && !list.read(wcx.cx).place_is(Place::takes_items) {
            return;
        }
        let paste_into = into.is_some();
        let Some(target) = into.or_else(|| Some(list.read(wcx.cx).folder().to_path_buf())) else { return };
        if let Some(files) = super::remote_clip::current(wcx.cx) {
            if files.intent == ClipboardIntent::Cut {
                super::remote_clip::clear(wcx.cx);
            }
            paste_files(files, target, wcx);
            return;
        }
        self.set_clip_reading(true);
        let platform = filemar_platform::current();
        let work = move || platform.clipboard().clipboard_files();
        filemar_ui_base::worker::run_in(wcx.window, wcx.cx, "clipboard", work, move |root, files, window, cx| {
            let read = ClipRead::of(files);
            root.with_part(file_ops::at, window, cx, |t, wcx| t.clipboard_read(read, target, paste_into, wcx));
        });
    }

    /// The clipboard was read for a paste into `target` (`paste_into`: into a selected folder or the pane's).
    fn clipboard_read(&mut self, read: ClipRead, target: PathBuf, paste_into: bool, wcx: &mut WinCx<'_, '_>) {
        self.set_clip_reading(false);
        match read {
            ClipRead::Files(files) => paste_files(files, target, wcx),
            ClipRead::Empty if !paste_into && paste_content(wcx) => {}
            ClipRead::Empty => self.show_message(Notice::error(t("clipboard.there_no_files_clipboard")), wcx.cx),
            ClipRead::Failed(e) => self.show_message(Notice::failure(Action::ReadClipboard.failed(e)), wcx.cx),
            ClipRead::Gone => self.show_message(Notice::error(t("clipboard.read_failed")), wcx.cx),
        }
    }

    /// Paste and Paste into folder; for an item command started from the navigation pane both paste into the
    /// pane's folder.
    pub(super) fn paste_command(&mut self, into: PasteInto, wcx: &mut WinCx<'_, '_>) {
        let row = wcx.read.pane_row().and_then(Row::command_path);
        match into {
            PasteInto::ShownFolder => self.paste(row, wcx),
            PasteInto::SelectedFolder => {
                if let Some(folder) = row.or_else(|| selected_single_folder(wcx.read.active_pane(), wcx.cx)) {
                    self.paste(Some(folder), wcx);
                }
            }
        }
    }
}

/// Where a paste command puts the clipboard's items.
#[derive(Clone, Copy)]
pub(super) enum PasteInto {
    /// The folder the list shows (Paste).
    ShownFolder,
    /// The one selected folder (Paste into folder).
    SelectedFolder,
}

/// What reading the clipboard's files on a worker gave.
enum ClipRead {
    Files(ClipboardFiles),
    /// No files on the clipboard.
    Empty,
    Failed(std::io::Error),
    /// The worker ended without an answer.
    Gone,
}

impl ClipRead {
    /// The outcome of the worker's `answer` (`None`: it ended without one).
    fn of(answer: Option<std::io::Result<Option<ClipboardFiles>>>) -> ClipRead {
        match answer {
            Some(Ok(Some(files))) if !files.paths.is_empty() => ClipRead::Files(files),
            Some(Ok(_)) => ClipRead::Empty,
            Some(Err(e)) => ClipRead::Failed(e),
            None => ClipRead::Gone,
        }
    }
}

/// Clipboard content that is not files becomes a new file in the shown folder: an image as "Pasted image.png"
/// (its format's extension), text as "Pasted text.txt"; the new file is selected for renaming. False when the
/// clipboard holds neither.
fn paste_content(wcx: &mut WinCx<'_, '_>) -> bool {
    let (Some(list), Some(item)) = (wcx.read.active_list(), wcx.cx.read_from_clipboard()) else { return false };
    let image = item.entries().iter().find_map(|e| match e {
        gpui::ClipboardEntry::Image(image) => pasted_image_name(&image.format).map(|name| (name, image)),
        _ => None,
    });
    let (name, bytes) = match (image, item.text()) {
        (Some((name, image)), _) => (name, image.bytes.clone()),
        (None, Some(text)) if !text.is_empty() => (t("clipboard.pasted_text_txt"), text.into_bytes()),
        _ => return false,
    };
    list.update(wcx.cx, |l, _| l.create_file_with(name, bytes));
    true
}

fn paste_files(files: ClipboardFiles, target: PathBuf, wcx: &mut WinCx<'_, '_>) {
    let mode = match files.intent {
        ClipboardIntent::Cut => TransferMode::Move,
        ClipboardIntent::Copy => TransferMode::Copy,
    };
    let id = *wcx.read.id();
    let Some(mut items) = ops::items_or_refuse(&[target], &id, wcx.cx) else { return };
    let Some(target) = items.pop() else { return };
    let Some(sources) = ops::items_or_refuse(&files.paths, &id, wcx.cx) else { return };
    ops::transfer(mode, sources, target, &id, wcx.cx);
    if files.intent == ClipboardIntent::Cut {
        // Cut items can be pasted once (Explorer empties the clipboard after moving them).
        CutMark::set(None, wcx.cx);
        OwnClip::set(None, wcx.cx);
        let platform = filemar_platform::current();
        filemar_ui_base::worker::spawn("clipboard", move || {
            let _ = platform.clipboard().set_clipboard_files(&[], ClipboardIntent::Copy);
        });
    }
}

/// What the status bar says when Esc took items of intent `intent` off the clipboard.
fn cancelled_text(intent: ClipboardIntent) -> &'static str {
    match intent {
        ClipboardIntent::Cut => t("clipboard.cut_cancelled"),
        ClipboardIntent::Copy => t("clipboard.copy_cancelled"),
    }
}

/// The selected folder, when exactly one item is selected and it is a folder ("Paste into folder").
pub(super) fn selected_single_folder(pane: Option<Entity<ListPane>>, cx: &App) -> Option<PathBuf> {
    single_folder_of(&pane?.read(cx).shown(cx))
}

/// The one selected item of `list` when it is a folder.
pub(super) fn single_folder_of(list: &ShownList<'_>) -> Option<PathBuf> {
    match &list.targets().items[..] {
        [one] if one.is_folder() => Some(one.path.clone()),
        _ => None,
    }
}

/// Symbolic links to `sources` in `target` (a drop with Alt or Ctrl+Shift), as a job of the operations panel; the
/// new links can be undone like a copy.
pub(super) fn make_links(sources: Vec<PathBuf>, target: LocalPath, origin: &WindowId, cx: &mut App) {
    let links = sources.into_iter().map(|source| NewLink { source, name: LinkName::SameAsSource }).collect();
    let spec = ops::JobSpec::Links { links, target };
    ops::start_job(spec, filemar_fs::transfer::ConflictPolicy::Ask, origin, cx);
}

/// "Pasted image.png" with the extension of `format` (the translations keep the extension); `None` for a format
/// without a file type of its own here, whose bytes are not pasted as an image.
fn pasted_image_name(format: &gpui::ImageFormat) -> Option<&'static str> {
    use gpui::ImageFormat as F;
    let id = [
        (F::PNG, tr_mark!("clipboard.pasted_image_png")),
        (F::JPEG, tr_mark!("clipboard.pasted_image_jpg")),
        (F::WEBP, tr_mark!("clipboard.pasted_image_webp")),
        (F::GIF, tr_mark!("clipboard.pasted_image_gif")),
        (F::SVG, tr_mark!("clipboard.pasted_image_svg")),
        (F::BMP, tr_mark!("clipboard.pasted_image_bmp")),
        (F::TIFF, tr_mark!("clipboard.pasted_image_tiff")),
        (F::ICO, tr_mark!("clipboard.pasted_image_ico")),
        (F::PNM, tr_mark!("clipboard.pasted_image_pnm")),
    ]
    .into_iter()
    .find_map(|(known, id)| (known == *format).then_some(id))?;
    Some(t(id))
}
