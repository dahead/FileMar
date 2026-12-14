//! What the file operation commands do (clipboard, paste, delete, undo and redo, archives, copying or moving into the
//! other half or a typed folder, folder colors from the palette or the color dialog): the transfers part ([`Transfers`]) runs them and answers Undo's and
//! Redo's state; the trash commands are in the `trash` module. Nothing runs while a dialog of the file operations is
//! open.

use super::Root;
use super::clipboard::PasteInto;
use super::dialog::{Ask, Kind};
use super::file_ops;
use super::file_ops::Transfers;
use super::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use crate::action_error::{Action, Cause};
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::ops::clip::{CutItems, CutMark, OwnClip};
use crate::ops::{self, JobSpec};
use crate::widgets::color_pick;
use filemar_core::folder_colors::PaletteColor;
use filemar_core::undo::HistoryStep;
use filemar_fs::archive::{self, CompressionLevel, FolderFormat};
use filemar_fs::path::Place;
use filemar_fs::path::{ItemLocation, LocalPath};
use filemar_fs::transfer::{ConflictPolicy, TransferMode};
use filemar_i18n::tf;
use filemar_platform::{ClipboardFiles, ClipboardIntent};
use filemar_ui_base::notice::Notice;
use filemar_view::item_targets::DeleteMode;
use gpui::{App, Context};
use gpui_color_dialog::{ColorDialog, ColorDialogEvent};
use std::path::PathBuf;

impl Transfers {
    /// Ctrl+C / Ctrl+X: the selected items (or the pane's row) go to the clipboard (Ctrl+X: marked for moving;
    /// Cut's rule keeps it from items inside a ZIP file, which can only be copied).
    fn copy_to_clipboard(&mut self, intent: ClipboardIntent, wcx: &mut WinCx<'_, '_>) {
        let Some(targets) = wcx.read.targets(wcx.cx) else { return };
        let paths = targets.paths();
        if paths.is_empty() {
            return;
        }
        let count = paths.len();
        let names = paths.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
        let folder = paths[0].parent().map(PathBuf::from).or_else(|| targets.folder.map(|f| f.to_path()));
        let cut = folder.filter(|_| intent == ClipboardIntent::Cut).map(|folder| CutItems { folder, names });
        CutMark::set(cut, wcx.cx);
        let what = filemar_i18n::tn!("common.items", count);
        let message = match (intent, crate::commands::keymap::shortcut_label(Cmd::Paste, wcx.cx)) {
            (ClipboardIntent::Cut, Some(keys)) => tf!("clipboard.cut_paste", what, keys),
            (ClipboardIntent::Copy, Some(keys)) => tf!("clipboard.copied_paste", what, keys),
            (ClipboardIntent::Cut, None) => tf!("clipboard.cut", what),
            (ClipboardIntent::Copy, None) => tf!("clipboard.copied", what),
        };
        self.show_message(Notice::info(message), wcx.cx);
        let items = crate::archive::item_locations(&targets.items);
        OwnClip::set(None, wcx.cx);
        if items.iter().any(ItemLocation::is_remote) {
            super::remote_clip::put(paths, intent, wcx.cx);
            return;
        }
        let platform = filemar_platform::current();
        let work = move || {
            let paths: Vec<PathBuf> = match crate::remote_files::materialize(&items) {
                Ok(paths) => paths.into_iter().map(PathBuf::from).collect(),
                Err(e) => return Err(Action::Extract.failed(Cause::from(e))),
            };
            match platform.clipboard().set_clipboard_files(&paths, intent) {
                Ok(()) => Ok(ClipboardFiles { paths, intent }),
                Err(e) => Err(Action::UseClipboard.failed(e.into())),
            }
        };
        filemar_ui_base::worker::run_in(wcx.window, wcx.cx, "clipboard", work, |root, result, _, cx| match result {
            Some(Ok(files)) => OwnClip::set(Some(files), cx),
            Some(Err(error)) => root.show_message(Notice::failure(error), cx),
            None => {}
        });
    }
}

fn extract_here(read: WinRead<'_>, cx: &mut Context<Root>) {
    let archives = super::archive::selected_archives(read.active_pane(), cx);
    let spec = JobSpec::Extract { archives, target: None };
    ops::start_job(spec, ConflictPolicy::Ask, read.id(), cx);
}

/// Compresses the selection into a ZIP file next to it (its free name is found on a worker).
fn compress_selected(read: WinRead<'_>, cx: &mut Context<Root>) {
    let Some(pane) = read.active_pane() else { return };
    let list = pane.read(cx).shown(cx);
    if !list.place_is(Place::takes_items) {
        return;
    }
    // Only items on this computer are compressed.
    let local = |p: &PathBuf| crate::archive::local_path(p);
    let Some(sources) = list.targets().paths().iter().map(local).collect::<Option<Vec<LocalPath>>>() else { return };
    let Some(dir) = local(&list.folder().to_path_buf()) else { return };
    if sources.is_empty() {
        return;
    }
    let work = move || {
        let paths: Vec<PathBuf> = sources.iter().map(|p| p.to_path_buf()).collect();
        let target = LocalPath::from_system(archive::archive_name(&dir, &paths, FolderFormat::Zip));
        (sources, target)
    };
    filemar_ui_base::worker::run(cx, "archive name", work, |root, result, cx| {
        let Some((sources, target)) = result else { return };
        let spec = JobSpec::Compress { sources, target, format: FolderFormat::Zip, level: CompressionLevel::default() };
        ops::start_job(spec, ConflictPolicy::Ask, &root.id, cx);
    });
}

/// Copies or moves the selection into the other half's folder. Items inside a ZIP file can only be copied.
fn transfer_to_other_half(mode: TransferMode, wcx: &mut WinCx<'_, '_>) {
    let tabs = wcx.read.tabs();
    let Some(target) = tabs.other_half().and_then(|other| tabs.strip().tabs()[other].drop_folder().cloned()) else {
        return;
    };
    let Some(pane) = wcx.read.active_pane() else { return };
    let list = pane.read(wcx.cx).shown(wcx.cx);
    // A compare view's items are real files: moved like any others.
    let (sources, access) = (crate::archive::item_locations(&list.targets().items), list.item_access());
    wcx.later(file_ops::at, move |t, wcx| t.transfer_items_to(mode, sources, access, target, wcx));
}

/// Sets (or with `None` removes) the color of the folders an item command acts on.
fn set_folder_color(read: WinRead<'_>, color: Option<PaletteColor>, cx: &mut App) {
    let Some(targets) = read.targets(cx) else { return };
    let folders = targets.folder_paths();
    let color = color.map(PaletteColor::rgb);
    SettingsStore::change(cx, |shared| {
        for path in &folders {
            shared.list.folder_colors.set(path, color);
        }
    });
}

/// Asks the color dialog for a color of `folders`, starting at the first one's color (its own or inherited, else
/// the folder icon's); OK colors them all.
pub(super) fn pick_folder_color(folders: Vec<PathBuf>, wcx: &mut WinCx<'_, '_>) {
    let Some(first) = folders.first() else { return };
    let settings = SettingsStore::read(wcx.cx);
    let current = settings.list.folder_colors.inherited(first).unwrap_or(crate::glyphs::FOLDER_RGB);
    let p = filemar_ui_base::theme::palette(settings.appearance.theme, wcx.window, wcx.cx);
    let dialog = color_pick::dialog(current, p, wcx.cx);
    let answer = move |_: &mut Transfers, e: &ColorDialogEvent, wcx: &mut WinCx<'_, '_>| {
        wcx.request(WindowRequest::CloseDialog);
        if let ColorDialogEvent::Chosen(color) = e {
            let color = color_pick::from_dialog(*color);
            SettingsStore::change(wcx.cx, |shared| {
                for path in &folders {
                    shared.list.folder_colors.set(path, Some(color));
                }
            });
        }
    };
    let cancel = |_: &ColorDialog| Some(ColorDialogEvent::Cancelled);
    let ask = Ask::new(dialog, Kind::ColorDialog, false, cancel, file_ops::at, answer);
    wcx.request(WindowRequest::Dialog(ask));
}

impl CommandTarget for Transfers {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        if super::trash::run(cmd, wcx) {
            return wcx.request(WindowRequest::Notify);
        }
        match cmd {
            Cmd::Cut => self.copy_to_clipboard(ClipboardIntent::Cut, wcx),
            Cmd::Copy => self.copy_to_clipboard(ClipboardIntent::Copy, wcx),
            Cmd::ExtractHere => extract_here(wcx.read, wcx.cx),
            Cmd::CompressToZip => compress_selected(wcx.read, wcx.cx),
            Cmd::CopyToOtherHalf => transfer_to_other_half(TransferMode::Copy, wcx),
            Cmd::MoveToOtherHalf => transfer_to_other_half(TransferMode::Move, wcx),
            Cmd::FolderColor(color) => set_folder_color(wcx.read, color, wcx.cx),
            Cmd::PickFolderColor => {
                if let Some(targets) = wcx.read.targets(wcx.cx) {
                    pick_folder_color(targets.folder_paths(), wcx);
                }
            }
            Cmd::Undo => self.undo_or_redo(HistoryStep::Undo, wcx),
            Cmd::Redo => self.undo_or_redo(HistoryStep::Redo, wcx),
            Cmd::Delete => super::delete::delete(DeleteMode::Trash, wcx),
            Cmd::DeletePermanently => super::delete::delete(DeleteMode::Permanent, wcx),
            Cmd::Paste => self.paste_command(PasteInto::ShownFolder, wcx),
            Cmd::PasteIntoFolder => self.paste_command(PasteInto::SelectedFolder, wcx),
            Cmd::ExtractTo => self.dialogs.open_extract_to(wcx),
            Cmd::CopyTo => self.dialogs.open_transfer_to(TransferMode::Copy, wcx),
            Cmd::MoveTo => self.dialogs.open_transfer_to(TransferMode::Move, wcx),
            _ => return,
        }
        wcx.request(WindowRequest::Notify);
    }

    /// Undo and redo, the trash's rules, and the rules over the active list's selection (the item rules of
    /// the `items` module follow in the window for the rest).
    fn enabled(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool> {
        match cmd {
            Cmd::Undo => return Some(self.undo.can_undo()),
            Cmd::Redo => return Some(self.undo.can_redo()),
            _ => {}
        }
        if let Some(on) = super::trash::enabled(cmd, read, cx) {
            return Some(on);
        }
        let list = read.active_list()?;
        let l = list.read(cx);
        Some(match cmd {
            Cmd::CopyToOtherHalf => l.has_selection() && read.other_half_folder().is_some(),
            Cmd::MoveToOtherHalf => l.has_selection() && l.items_removable() && read.other_half_folder().is_some(),
            Cmd::ExtractHere | Cmd::ExtractTo => l.selection_summary().can_extract(l.place()),
            // On a server: no tools that need the files on this computer.
            Cmd::CompressToZip => l.has_selection() && l.place_is(Place::items_local),
            _ => return None,
        })
    }

    fn checked(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }
}
