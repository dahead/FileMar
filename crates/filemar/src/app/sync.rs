//! rsync sync pairs in the window, functions over the window's context (the item actions part owns the commands): "New
//! sync pair …" (from the menu, the Cloud section's header, a folder's context menu with the folder filled in), editing
//! and removing a pair (removing asks first; nothing on the disk is touched), and "Sync now" for a pair or for the pair
//! whose folder the list shows. Each dialog answers the part (`dialog::Ask`).

use super::Root;
use super::dialog;
use super::dialog::{Ask, Kind};
use super::item_actions;
use super::item_actions::ItemActions;
use super::part::{WinCx, WinRead, WindowRequest};
use crate::app_state::session_store::SessionStore;
use crate::app_state::settings_store::SettingsStore;
use crate::dialogs::DialogMode;
use crate::dialogs::confirm::{Confirm, Proceed};
use crate::dialogs::sync_pair::{SyncPairDialog, SyncPairEvent};
use crate::network::NetworkMonitor;
use crate::prefs::Page;
use filemar_core::cloud::{SyncPair, SyncPairId};
use filemar_i18n::t;
use filemar_ui_base::notice::Notice;
use gpui::{App, AppContext as _, Window};
use std::path::{Path, PathBuf};

/// New sync pair …: the folder selected alone (or the shown one) is the pair's local side, when it is on this
/// computer (no virtual, server or archive folder).
pub(super) fn new_pair(wcx: &mut WinCx<'_, '_>) {
    let pane = wcx.read.active_pane();
    let local = pane.and_then(|p| {
        let l = p.read(wcx.cx).shown(wcx.cx);
        let place = match &l.targets().items[..] {
            [one] if one.is_folder() => crate::archive::place_of(&one.path),
            _ => l.place().cloned(),
        };
        place?.local_folder().map(|f| f.to_path_buf())
    });
    edit_pair(None, local, OpenedFrom::Window, wcx);
}

/// Where a sync pair dialog was opened: from the settings, Settings → Cloud opens again when it closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OpenedFrom {
    Window,
    Settings,
}

/// The pair dialog: a new pair (with `local` filled in) or the stored pair `id`, opened `from` a window or the
/// settings.
pub(super) fn edit_pair(id: Option<SyncPairId>, local: Option<PathBuf>, from: OpenedFrom, wcx: &mut WinCx<'_, '_>) {
    let stored = id.and_then(|id| SettingsStore::read(wcx.cx).tools.cloud.pair(id).cloned());
    let mode = if stored.is_some() { DialogMode::Edit } else { DialogMode::New };
    let pair = stored.unwrap_or_else(|| SyncPair {
        local: local.as_deref().and_then(crate::archive::local_path),
        ..Default::default()
    });
    let window = &mut *wcx.window;
    let dialog = wcx.cx.new(|cx| SyncPairDialog::new(pair, mode, window, cx));
    let answer = move |_: &mut ItemActions, e: &SyncPairEvent, wcx: &mut WinCx<'_, '_>| {
        if let SyncPairEvent::Save(pair) = e {
            SettingsStore::change(wcx.cx, |s| {
                s.tools.cloud.put_pair(pair.clone());
            });
            NetworkMonitor::get(wcx.cx).check_now();
        }
        wcx.request(WindowRequest::CloseDialog);
        if from == OpenedFrom::Settings {
            wcx.later(dialog::at, move |d, wcx| d.open_settings(Page::Cloud, wcx));
        }
    };
    let ask = Ask::new(dialog, Kind::Other, false, |_| Some(SyncPairEvent::Cancel), item_actions::at, answer);
    wcx.request(WindowRequest::Dialog(ask));
}

/// "Remove sync pair …": asks, then forgets the pair (its folders stay as they are); asked `from` the settings,
/// Settings → Cloud opens again afterwards.
pub(super) fn remove_pair(id: SyncPairId, from: OpenedFrom, wcx: &mut WinCx<'_, '_>) {
    let Some(pair) = SettingsStore::read(wcx.cx).tools.cloud.pair(id).cloned() else { return };
    let question = filemar_i18n::tf!("cloud.remove_pair_question", pair.title());
    let (text, go) = (t("cloud.remove_pair_text"), t("cloud.remove_pair_button"));
    let confirm = wcx.cx.new(|cx| Confirm::proceed(question, text, go, cx));
    let answer = move |_: &mut ItemActions, answer, wcx: &mut WinCx<'_, '_>| {
        if from == OpenedFrom::Settings {
            wcx.later(dialog::at, move |d, wcx| d.open_settings(Page::Cloud, wcx));
        }
        if answer == Proceed::Go {
            SettingsStore::change(wcx.cx, |s| s.tools.cloud.remove_pair(id));
            SessionStore::change(wcx.cx, |s| s.sync_runs.remove(&id));
            wcx.cx.refresh_windows();
        }
    };
    wcx.request(WindowRequest::Dialog(Ask::confirm(confirm, item_actions::at, answer)));
}

/// Runs the pair `id`; an error (rsync missing, the pair incomplete) goes to the status bar.
pub(super) fn sync_now(id: SyncPairId, wcx: &mut WinCx<'_, '_>) {
    let Some(pair) = SettingsStore::read(wcx.cx).tools.cloud.pair(id).cloned() else { return };
    if let Err(e) = crate::sync::start(&pair, wcx.read.id(), wcx.cx) {
        wcx.request(WindowRequest::Message(Notice::failure(e)));
    }
}

/// Sync now: the pair whose folder the list shows.
pub(super) fn sync_shown(wcx: &mut WinCx<'_, '_>) {
    if let Some(id) = shown_pair(wcx.read, wcx.cx) {
        sync_now(id, wcx);
    }
}

/// Whether the sync commands can run now (rsync found; Sync now: the shown folder is a pair's and it is not
/// running); `None` for the other commands.
pub(super) fn sync_enabled(cmd: crate::commands::Cmd, read: WinRead<'_>, cx: &App) -> Option<bool> {
    use crate::commands::Cmd;
    match cmd {
        Cmd::NewSyncPair => Some(rsync_found(cx)),
        Cmd::SyncNow => {
            Some(rsync_found(cx) && shown_pair(read, cx).is_some_and(|id| !crate::sync::is_running(id, cx)))
        }
        _ => None,
    }
}

/// The pair whose local folder holds the shown folder.
pub(super) fn shown_pair(read: WinRead<'_>, cx: &App) -> Option<SyncPairId> {
    let list = read.active_list()?;
    let settings = SettingsStore::read(cx);
    let folder: &Path = list.read(cx).folder();
    settings.tools.cloud.pair_of(folder, filemar_platform::current().path_case()).map(|p| p.id)
}

/// rsync was found (the sync commands are unavailable until then, and when it is missing).
pub(super) fn rsync_found(cx: &App) -> bool {
    let settings = SettingsStore::read(cx);
    let repaint = NetworkMonitor::get(cx).repaint();
    crate::sync::rsync(&settings.tools.cloud.rsync.program, &repaint, cx).is_some_and(|r| r.program.is_some())
}

/// The window's [`SyncHost`](crate::prefs::SyncHost) for Settings → Cloud: the settings close for the pair dialog
/// or the question and open again afterwards.
pub(super) fn window_sync(root: gpui::WeakEntity<Root>) -> std::rc::Rc<dyn crate::prefs::SyncHost> {
    std::rc::Rc::new(WindowSync(root))
}

struct WindowSync(gpui::WeakEntity<Root>);

impl crate::prefs::SyncHost for WindowSync {
    fn edit(&self, id: Option<SyncPairId>, window: &mut Window, cx: &mut App) {
        let _ = self.0.update(cx, |root, cx| {
            root.ask(WindowRequest::CloseDialog, window, cx);
            root.with_part(item_actions::at, window, cx, |_, wcx| edit_pair(id, None, OpenedFrom::Settings, wcx));
        });
    }

    fn remove(&self, id: SyncPairId, window: &mut Window, cx: &mut App) {
        let _ = self.0.update(cx, |root, cx| {
            root.ask(WindowRequest::CloseDialog, window, cx);
            root.with_part(item_actions::at, window, cx, |_, wcx| remove_pair(id, OpenedFrom::Settings, wcx));
        });
    }
}
