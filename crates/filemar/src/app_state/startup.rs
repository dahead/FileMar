//! The start and the exit of the process's shared state: the stores and services every window uses are made and
//! connected here in one visible order, and finished here at the exit.

use super::discovery::Discovery;
use super::notices::StoreNotices;
use super::session_store::SessionStore;
use super::settings_store::SettingsStore;
use crate::commands::keymap;
use crate::network::NetworkMonitor;
use crate::shared;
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
    let Start { mut settings, session, config_dir, separate, repaint } = start;
    let platform = filemar_platform::current();
    cx.set_global(keymap::Keymap::new(&settings.shortcuts));
    let discovery = Discovery::start(platform, config_dir.clone());
    shared::prepare(&mut settings, discovery.system_language(), repaint.clone());
    cx.set_global(discovery);
    cx.set_global(Updater::new(&settings));
    let network = NetworkMonitor::start(repaint);
    network.set_pair_folders(shared::pair_folders(&settings));
    cx.set_global(network);
    cx.set_global(SettingsStore::new(settings, config_dir.clone()));
    cx.set_global(SessionStore::new(session, config_dir.clone(), separate));
    cx.set_global(TagIndexService::start(config_dir, platform.path_case()));
    cx.set_global(StoreNotices::default());
    // In the order the settings' consequences were applied before they were followers.
    SettingsStore::follow(cx, |s, cx| shared::apply_global(s, Discovery::get(cx).system_language()));
    SettingsStore::follow(cx, |s, cx| keymap::apply(&s.shortcuts, cx));
    SettingsStore::follow(cx, |s, cx| NetworkMonitor::get(cx).set_pair_folders(shared::pair_folders(s)));
    SettingsStore::follow(cx, |s, cx| Updater::get(cx).configure(s));
    filemar_ui_base::theme::read_settings_with(SettingsStore::try_read, cx);
}

/// Writes what is pending and stops the saver threads and the tag index (at exit).
pub(crate) fn finish(cx: &mut App) {
    SettingsStore::finish(cx);
    SessionStore::finish(cx);
    cx.update_global::<TagIndexService, _>(|t, _| t.finish());
}
