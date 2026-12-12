//! "Scan folder…": the window's part of a scan ahead (core's `folder_scan`) – the dialog that asks what to read of
//! the shown folder, and the job it starts.

use super::dialog::{Ask, Kind};
use super::item_actions;
use super::item_actions::ItemActions;
use super::part::{WinCx, WinRead, WindowRequest};
use crate::app_state::settings_store::SettingsStore;
use crate::ops::JobSpec;
use filemar_fs::listing::Hidden;
use filemar_fs::path::{LocalPath, Place};
use filemar_fs::transfer::{ConflictPolicy, Resolution};
use gpui::{App, AppContext as _};

/// The folder "Scan folder…" scans: the one selected folder or drive, else the shown folder; `None` when that is
/// no folder on this computer (a server, an archive, a virtual place).
pub(super) fn scan_root(read: WinRead<'_>, cx: &App) -> Option<LocalPath> {
    match super::clipboard::selected_single_folder(read.active_pane(), cx) {
        Some(folder) => crate::archive::local_path(&folder),
        None => read.active_list()?.read(cx).place().and_then(Place::local_folder).cloned(),
    }
}

impl ItemActions {
    /// "Scan folder…" (Tools and the context menus): asks what to read ahead of the folder ([`scan_root`]) and
    /// everything below it, then starts the scan as a job.
    pub(super) fn scan_folder(wcx: &mut WinCx<'_, '_>) {
        use crate::dialogs::scan_folder::{ScanFolder, ScanFolderEvent};
        use filemar_core::folder_scan::ThumbSize;
        let Some(root) = scan_root(wcx.read, wcx.cx) else { return };
        let Some(list) = wcx.read.active_list() else { return };
        let list = list.read(wcx.cx);
        // The size the list shows thumbnails at; a list that shows none gets a middle one.
        let size = list.thumbnail_px(wcx.cx).map_or(ThumbSize::Px256, ThumbSize::for_px);
        // Hidden items take part as the lists show them.
        let hidden = Hidden::from_show_hidden(SettingsStore::read(wcx.cx).list.show_hidden);
        let dialog = wcx.cx.new(|cx| ScanFolder::new(root, size, hidden, cx));
        let answer = |_: &mut ItemActions, e: &ScanFolderEvent, wcx: &mut WinCx<'_, '_>| {
            if let ScanFolderEvent::Start(scan) = e {
                let id = wcx.read.id().to_owned();
                // A scan changes no file: it has no conflicts to decide.
                let policy = ConflictPolicy::Fixed(Resolution::Skip);
                crate::ops::start_job(JobSpec::Scan(scan.clone()), policy, &id, wcx.cx);
            }
            wcx.request(WindowRequest::CloseDialog);
        };
        let ask = Ask::new(dialog, Kind::Other, false, |_| Some(ScanFolderEvent::Cancel), item_actions::at, answer);
        wcx.request(WindowRequest::Dialog(ask));
    }
}
