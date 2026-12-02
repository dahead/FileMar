//! The start and the exit of the process's shared state: the stores and services every window uses are made and
//! connected here in one visible order, and finished here at the exit. No constructor starts anything on its own.

use super::discovery::Discovery;
use super::notices::StoreNotices;
use super::session_store::SessionStore;
use super::settings_store::SettingsStore;
use crate::commands::keymap;
use crate::network::NetworkMonitor;
use crate::tag_index::TagIndexService;
use crate::update::Updater;
use filemar_core::session::Session;
use filemar_core::settings::Settings;
use filemar_ui_base::worker::Repaint;
use gpui::{App, BorrowAppContext as _};
use std::path::PathBuf;
use std::sync::Arc;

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
    crate::commands::set_platform();
    apply_language(&settings, discovery.system_language());
    // The first start names Finder's color tags in the UI language; they are saved with the next change.
    settings.list.tags.get_or_insert_with(filemar_core::tags::defaults);
    cx.set_global(discovery);
    cx.set_global(Updater::new(&settings));
    connect_remote(repaint.clone());
    let network = NetworkMonitor::start(repaint);
    network.set_pair_folders(pair_folders(&settings));
    cx.set_global(network);
    cx.set_global(SettingsStore::new(settings, config_dir.clone()));
    cx.set_global(SessionStore::new(session, config_dir.clone(), separate));
    cx.set_global(TagIndexService::start(config_dir, platform.path_case()));
    cx.set_global(StoreNotices::default());
    // What follows from a settings change, in this order.
    SettingsStore::follow(cx, |s, cx| apply_language(s, Discovery::get(cx).system_language()));
    SettingsStore::follow(cx, |s, cx| keymap::apply(&s.shortcuts, cx));
    SettingsStore::follow(cx, |s, cx| NetworkMonitor::get(cx).set_pair_folders(pair_folders(s)));
    SettingsStore::follow(cx, |s, cx| Updater::get(cx).configure(s));
    filemar_ui_base::theme::read_settings_with(SettingsStore::try_read, cx);
}

/// Writes what is pending and stops the saver threads and the tag index (at exit).
pub(crate) fn finish(cx: &mut App) {
    SettingsStore::finish(cx);
    SessionStore::finish(cx);
    cx.update_global::<TagIndexService, _>(|t, _| t.finish());
}

/// Settings that live in process-wide state: the UI language and the date format.
fn apply_language(settings: &Settings, system_language: &str) {
    use filemar_i18n::{self as i18n, Language};
    let language = Language::resolve(&settings.appearance.language, system_language);
    i18n::set_language(language);
    filemar_fs::listing::set_date_format(filemar_fs::listing::DateFormat::new(&settings.appearance.dates, language));
}

/// SFTP logins ask the user's SSH agent; servers coming and going redraw the windows (the navigation pane's Network
/// section).
fn connect_remote(repaint: Repaint) {
    filemar_remote::hub().use_agent(Arc::new(SystemAgent));
    filemar_remote::hub().on_change(move || repaint());
}

/// remote's way to the SSH agent: the platform's connection (Linux `SSH_AUTH_SOCK`, Windows the OpenSSH agent's
/// pipe).
struct SystemAgent;

impl filemar_remote::AgentSocket for SystemAgent {
    fn connect(&self) -> std::io::Result<Box<dyn filemar_remote::AgentStream>> {
        Ok(Box::new(filemar_platform::current().network().ssh_agent()?))
    }
}

/// The rsync pairs' local folders (the network monitor tells which are missing).
fn pair_folders(settings: &Settings) -> Vec<PathBuf> {
    let pairs = &settings.tools.cloud.rsync.pairs;
    pairs.iter().filter(|p| !p.local.is_empty()).map(|p| PathBuf::from(&p.local)).collect()
}
