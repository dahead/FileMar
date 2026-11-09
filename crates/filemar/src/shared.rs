//! State shared by all windows of the process, as a GPUI global: settings, the session (closed windows, recent
//! folders), the sidebar locations and installed shells (read once in the background). Read it with
//! `cx.global::<Shared>()`; change settings through [`Shared::save_settings`] and refresh the windows.

use crate::persist::{self, Saver};
use filemar_core::session::Session;
use filemar_core::settings::Settings;
use filemar_core::terminal::shell::ShellInfo;
use filemar_platform::{Location, Platform};
use gpui::{App, Global};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

/// Repaints every window; callable from any thread (workers call it after publishing new state).
pub type Repaint = Arc<dyn Fn() + Send + Sync>;

pub struct Shared {
    pub platform: &'static dyn Platform,
    pub settings: Settings,
    settings_saver: Saver<Settings>,
    /// Bumped with every settings change, so every window can follow it.
    pub settings_version: u64,
    /// Closed windows, recent folders and tab sessions; `windows` is filled when the session is saved.
    pub session: Session,
    session_saver: Saver<Session>,
    /// The session changed (tabs, navigation, window geometry) and should be saved soon.
    pub session_dirty: bool,
    /// Sidebar locations (user folders, cloud, drives), read once in the background.
    pub locations: Arc<OnceLock<Vec<Location>>>,
    /// Installed shells (default first), detected once in the background.
    pub shells: Arc<OnceLock<Vec<ShellInfo>>>,
    /// Self-test or theme screenshots: nothing is saved and no other process sees this one.
    pub isolated: bool,
    /// A tray icon exists (minimize to tray, keep running in the tray).
    pub tray: bool,
    /// The OS UI language ("de-DE"), used while the language setting follows the system.
    pub system_language: String,
    /// Folder of the settings and session files.
    pub config_dir: PathBuf,
    /// Update checks and downloads (all windows show their state).
    pub update: crate::update::Updater,
    /// Network drives and mounts: reachability, reconnecting.
    pub network: crate::network::NetworkMonitor,
    /// The system's pinned folders (Windows: Explorer's Quick access) for the navigation pane.
    pub pins: crate::sidebar::SystemPins,
    /// The system's bookmarks (Linux: the GTK bookmarks) for the navigation pane and the settings.
    pub bookmarks: crate::sidebar::SystemBookmarks,
    /// The installed plugins, the plugin host and what the plugins contributed.
    pub plugins: crate::plugins::Plugins,
}

impl Global for Shared {}

impl Shared {
    /// The kind of the drive, mounted volume or network location at `path`, from the drives last read.
    pub fn drive_kind(&self, path: &std::path::Path) -> Option<filemar_platform::LocationKind> {
        let net = self.network.snapshot();
        let start = self.locations.get().map(Vec::as_slice).unwrap_or_default();
        net.drives.iter().chain(&net.locations).chain(start).find(|l| l.path == path).map(|l| l.kind)
    }

    pub fn new(
        platform: &'static dyn Platform,
        settings: Settings,
        session: Session,
        config_dir: PathBuf,
        repaint: Repaint,
    ) -> Self {
        let locations = Arc::new(OnceLock::new());
        let cell = locations.clone();
        let _ = std::thread::Builder::new().name("locations".into()).spawn(move || {
            let _ = cell.set(platform.locations());
        });
        let shells = Arc::new(OnceLock::new());
        let cell = shells.clone();
        let _ = std::thread::Builder::new().name("shells".into()).spawn(move || {
            let _ = cell.set(platform.shells());
        });
        crate::commands::set_platform(platform);
        let system_language = platform.ui_language();
        apply_global(&settings, &system_language);
        let update = crate::update::Updater::new(platform, &settings);
        let plugins = crate::plugins::Plugins::new(&config_dir);
        Self {
            platform,
            settings,
            settings_saver: persist::settings_saver(config_dir.clone()),
            settings_version: 0,
            session,
            session_saver: persist::session_saver(config_dir.clone()),
            session_dirty: false,
            locations,
            shells,
            isolated: false,
            tray: false,
            system_language,
            config_dir,
            update,
            plugins,
            network: crate::network::NetworkMonitor::start(platform, repaint.clone()),
            pins: crate::sidebar::SystemPins::start(platform, repaint.clone()),
            bookmarks: crate::sidebar::SystemBookmarks::start(platform, repaint),
        }
    }

    pub fn get(cx: &App) -> &Shared {
        cx.global::<Shared>()
    }

    /// Saves the settings in the background; call `cx.refresh_windows()` afterwards so every window follows.
    pub fn save_settings(&mut self) {
        apply_global(&self.settings, &self.system_language);
        self.plugins.check_language();
        self.update.configure(&self.settings);
        self.settings_saver.send(self.settings.clone());
        self.settings_version += 1;
    }

    /// Self-test: settings and session are never written.
    pub fn read_only(&mut self) {
        self.isolated = true;
        self.settings_saver.disable();
        self.session_saver.disable();
    }

    /// Another filemar process owns the session (single instance off): this one neither restores nor saves it.
    pub fn separate(&mut self) {
        self.session_saver.disable();
    }

    /// Writes `session` in the background.
    pub fn save_session(&mut self) {
        self.session_dirty = false;
        self.session_saver.send(self.session.clone());
    }

    /// Writes the pending settings and session and stops the saver threads (at exit).
    pub fn finish(&mut self) {
        self.session_saver.send(self.session.clone());
        self.session_saver.finish();
        self.settings_saver.finish();
    }

    /// Records a visited folder for the recent folders list.
    pub fn visited(&mut self, folder: &std::path::Path) {
        let case = self.platform.path_case();
        self.session.recent_folders.visit(&folder.to_string_lossy(), case);
    }
}

/// A [`Repaint`] for workers: wakes a foreground task that refreshes every window (several wake-ups that pile up
/// are merged into one refresh).
pub fn repaint_waker(cx: &mut App) -> Repaint {
    use futures::StreamExt as _;
    let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
    cx.spawn(async move |cx| {
        while rx.next().await.is_some() {
            while rx.try_recv().is_ok() {}
            cx.update(|cx| cx.refresh_windows());
        }
    })
    .detach();
    Arc::new(move || {
        let _ = tx.unbounded_send(());
    })
}

/// Settings that live in process-wide state: the UI language and the keymap.
fn apply_global(settings: &Settings, system_language: &str) {
    use filemar_core::i18n::{self, Language};
    let language = Language::resolve(&settings.language, system_language);
    i18n::set_language(language);
    filemar_core::datetime::set_format(filemar_core::datetime::DateFormat::new(&settings.dates, language));
    crate::commands::keymap::apply(&settings.shortcuts);
}
