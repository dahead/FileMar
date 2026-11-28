//! rsync sync pairs in the window: "New sync pair …" (from the menu, the Cloud section's header, a folder's context
//! menu with the folder filled in), editing and removing a pair (removing asks first; nothing on the disk is
//! touched), and "Sync now" for a pair or for the pair whose folder the list shows.

use super::Root;
use crate::dialogs::confirm::Confirm;
use crate::dialogs::sync_pair::{SyncPairDialog, SyncPairEvent};
use crate::shared::Shared;
use filemar_core::cloud::SyncPair;
use filemar_core::i18n::t;
use gpui::{AppContext as _, BorrowAppContext as _, Context, Window};
use std::path::{Path, PathBuf};

impl Root {
    /// The pair dialog: a new pair (with `local` filled in) or the stored pair `id`.
    pub(super) fn open_sync_pair(
        &mut self,
        id: Option<&str>,
        local: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_sync_pair_from(id, local, false, window, cx);
    }

    /// [`Root::open_sync_pair`]; `from_settings`: Settings → Cloud opens again when the dialog closes.
    fn open_sync_pair_from(
        &mut self,
        id: Option<&str>,
        local: Option<PathBuf>,
        from_settings: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stored = id.and_then(|id| Shared::get(cx).settings.cloud.pair(id).cloned());
        let editing = stored.is_some();
        let pair = stored.unwrap_or_else(|| SyncPair {
            local: local.map(|l| l.to_string_lossy().into_owned()).unwrap_or_default(),
            ..Default::default()
        });
        let dialog = cx.new(|cx| SyncPairDialog::new(pair, editing, window, cx));
        self.show_dialog(
            dialog,
            super::dialog::Kind::Other,
            false,
            |_| Some(SyncPairEvent::Cancel),
            move |root, e: &SyncPairEvent, window, cx| {
                if let SyncPairEvent::Save(pair) = e {
                    cx.update_global::<Shared, _>(|s, cx| {
                        s.settings.cloud.put_pair(pair.clone());
                        s.save_settings(cx);
                    });
                    Shared::get(cx).network.check_now();
                }
                root.close_dialog(window, cx);
                if from_settings {
                    root.open_settings(crate::prefs::Page::Cloud, window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// "Remove sync pair …": asks, then forgets the pair (its folders stay as they are).
    pub(super) fn confirm_remove_pair(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_remove_pair_from(id, false, window, cx);
    }

    fn confirm_remove_pair_from(&mut self, id: &str, from_settings: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pair) = Shared::get(cx).settings.cloud.pair(id).cloned() else { return };
        let question = filemar_core::tf!("cloud.remove_pair_question", pair.title());
        let buttons = vec![t("cloud.remove_pair_button").into(), t("common.cancel").into()];
        let confirm = cx.new(|cx| Confirm::new(question, t("cloud.remove_pair_text"), buttons, cx));
        let id = id.to_owned();
        let answer = move |root: &mut Root, answer, window: &mut Window, cx: &mut Context<Root>| {
            if from_settings {
                root.open_settings(crate::prefs::Page::Cloud, window, cx);
            }
            if answer == 0 {
                cx.update_global::<Shared, _>(|s, cx| {
                    s.settings.cloud.remove_pair(&id);
                    s.session.sync_runs.remove(&id);
                    s.session_dirty = true;
                    s.save_settings(cx);
                });
                cx.refresh_windows();
            }
        };
        self.open_confirm(confirm, answer, window, cx);
    }

    /// Runs the pair `id`; an error (rsync missing, the pair incomplete) goes to the status bar.
    pub(super) fn sync_pair_now(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(pair) = Shared::get(cx).settings.cloud.pair(id).cloned() else { return };
        let origin = self.id.clone();
        if let Err(e) = crate::sync::start(&pair, &origin, cx) {
            self.show_message(e, true, cx);
        }
    }

    /// The pair whose local folder holds the shown folder.
    pub(super) fn shown_sync_pair(&self, cx: &gpui::App) -> Option<String> {
        let list = self.active_list()?;
        let shared = Shared::get(cx);
        let folder: &Path = list.read(cx).folder();
        shared.settings.cloud.pair_of(folder, shared.platform.path_case()).map(|p| p.id.clone())
    }

    /// rsync was found (the sync commands are unavailable until then, and when it is missing).
    pub(super) fn rsync_found(&self, cx: &gpui::App) -> bool {
        let shared = Shared::get(cx);
        let repaint = shared.network.repaint();
        crate::sync::rsync(shared.platform, &shared.settings.cloud.rsync.program, &repaint)
            .is_some_and(|r| r.program.is_some())
    }
}

/// The window's [`SyncHost`] for Settings → Cloud: the settings close for the pair dialog or the question and
/// open again afterwards.
pub(super) fn window_sync(root: gpui::WeakEntity<Root>) -> std::rc::Rc<dyn crate::prefs::cloud_rsync::SyncHost> {
    std::rc::Rc::new(WindowSync(root))
}

struct WindowSync(gpui::WeakEntity<Root>);

impl crate::prefs::cloud_rsync::SyncHost for WindowSync {
    fn edit(&self, id: Option<String>, window: &mut Window, cx: &mut gpui::App) {
        let _ = self.0.update(cx, |root, cx| {
            root.close_dialog(window, cx);
            root.open_sync_pair_from(id.as_deref(), None, true, window, cx);
        });
    }

    fn remove(&self, id: String, window: &mut Window, cx: &mut gpui::App) {
        let _ = self.0.update(cx, |root, cx| {
            root.close_dialog(window, cx);
            root.confirm_remove_pair_from(&id, true, window, cx);
        });
    }
}
