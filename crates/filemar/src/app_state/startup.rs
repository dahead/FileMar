//! The start and the exit of the process's shared state: the stores and services every window uses are made and
//! connected here in one visible order, and finished here at the exit.

use super::discovery::Discovery;
use super::notices::StoreNotices;
use super::session_store::SessionStore;
use crate::network::NetworkMonitor;
use crate::shared::{self, Shared};
use crate::tag_index::TagIndexService;
use crate::update::Updater;
use filemar_core::session::Session;
use filemar_core::settings::Settings;
use filemar_ui_base::worker::Repaint;
use gpui::{App, BorrowAppContext as _};
use std::path::PathBuf;

/// What the start read before the event loop ran.
pub(crate) struct Start {
    pub(crate) settings: Settings,
    pub(crate) session: Session,
    pub(crate) config_dir: PathBuf,
    /// Another filemar process owns the session (single instance off).
    pub(crate) separate: bool,
    /// Wakes the UI thread from the services' threads.
    pub(crate) repaint: Repaint,
}

/// Makes the shared state and starts the services.
pub(crate) fn install(start: Start, cx: &mut App) {
    let Start { settings, session, config_dir, separate, repaint } = start;
    let platform = filemar_platform::current();
    cx.set_global(crate::commands::keymap::Keymap::new(&settings.shortcuts));
    let discovery = Discovery::start(platform, config_dir.clone());
    let shared = Shared::new(settings, config_dir.clone(), discovery.system_language(), repaint.clone());
    cx.set_global(discovery);
    cx.set_global(SessionStore::new(session, config_dir.clone(), separate));
    cx.set_global(Updater::new(shared.settings()));
    let network = NetworkMonitor::start(repaint);
    network.set_pair_folders(shared::pair_folders(shared.settings()));
    cx.set_global(network);
    cx.set_global(TagIndexService::start(config_dir, platform.path_case()));
    cx.set_global(StoreNotices::default());
    cx.set_global(shared);
    filemar_ui_base::theme::read_settings_with(|cx| cx.try_global::<Shared>().map(Shared::settings), cx);
}

/// Writes what is pending and stops the saver threads and the tag index (at exit).
pub(crate) fn finish(cx: &mut App) {
    Shared::finish(cx);
    SessionStore::finish(cx);
    cx.update_global::<TagIndexService, _>(|t, _| t.finish());
}
