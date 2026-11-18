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
    /// Another filemar process owns the session (single instance off): this one never writes `session.json`.
    pub separate: bool,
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
    /// Which items carry tags (on its own thread).
    pub tag_index: crate::tag_index::TagIndexService,
    /// The settings file could not be read (in full) at the start: a card in every window says so until closed.
    pub settings_notice: Option<SettingsNotice>,
    /// Which paths are places with their own icon ([`Shared::places`]).
    places: std::cell::RefCell<PlacesCache>,
}

/// [`crate::places::Places`] and what they were built from: whether the locations were read, the network snapshot.
#[derive(Default)]
struct PlacesCache {
    built: Option<(bool, u64)>,
    places: Arc<crate::places::Places>,
    version: u64,
}

/// What the settings card says: that defaults are in use, and why and where the old file is kept.
pub struct SettingsNotice {
    pub title: String,
    pub text: String,
}

impl Global for Shared {}

impl Shared {
    pub fn new(
        platform: &'static dyn Platform,
        mut settings: Settings,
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
        // The first start names Finder's color tags in the UI language; they are saved with the next change.
        settings.tags.get_or_insert_with(filemar_core::tags::defaults);
        let update = crate::update::Updater::new(platform, &settings);
        // Servers coming and going redraw the windows (the navigation pane's Network section).
        let redraw = repaint.clone();
        filemar_remote::hub().on_change(move || redraw());
        let network = crate::network::NetworkMonitor::start(platform, repaint);
        network.set_pair_folders(pair_folders(&settings));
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
            separate: false,
            tray: false,
            system_language,
            config_dir: config_dir.clone(),
            update,
            network,
            tag_index: crate::tag_index::TagIndexService::start(config_dir, platform.path_case()),
            settings_notice: None,
            places: Default::default(),
        }
    }

    pub fn get(cx: &App) -> &Shared {
        cx.global::<Shared>()
    }

    /// Which paths are places with their own icon, and a version that changes only when they do (views compare it
    /// to mark their items again). Built again when the locations were read or the network monitor looked again.
    pub fn places(&self) -> (Arc<crate::places::Places>, u64) {
        let net = self.network.snapshot();
        let locations = self.locations.get();
        let key = (locations.is_some(), net.version);
        let mut cache = self.places.borrow_mut();
        if cache.built != Some(key) {
            cache.built = Some(key);
            let case = self.platform.path_case();
            let places = crate::places::Places::build(locations.map_or(&[][..], Vec::as_slice), &net, case);
            if places != *cache.places {
                cache.places = Arc::new(places);
                cache.version += 1;
            }
        }
        (cache.places.clone(), cache.version)
    }

    /// Saves the settings in the background; call `cx.refresh_windows()` afterwards so every window follows.
    pub fn save_settings(&mut self) {
        apply_global(&self.settings, &self.system_language);
        self.network.set_pair_folders(pair_folders(&self.settings));
        self.update.configure(&self.settings);
        self.settings_saver.send(self.settings.clone());
        self.settings_version += 1;
    }

    /// Self-test: settings and session are never written.
    pub fn read_only(&mut self) {
        self.isolated = true;
        self.settings_saver.disable();
        self.session_saver.disable();
        self.tag_index.disable();
    }

    /// Another filemar process owns the session (single instance off): this one neither restores nor saves it.
    pub fn separate(&mut self) {
        self.separate = true;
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
        self.tag_index.finish();
    }

    /// The shells to choose from: the installed ones (default first) and the user's own from the settings; `None`
    /// while the installed ones are still being looked for.
    pub fn shell_list(&self) -> Option<Vec<ShellInfo>> {
        let detected = self.shells.get()?;
        let style = filemar_core::copy_path::PathStyle::native();
        Some(filemar_core::terminal::shell::with_custom(detected, &self.settings.custom_shells, style))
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

/// The rsync pairs' local folders (the network monitor tells which are missing).
fn pair_folders(settings: &Settings) -> Vec<PathBuf> {
    let pairs = &settings.cloud.rsync.pairs;
    pairs.iter().filter(|p| !p.local.is_empty()).map(|p| PathBuf::from(&p.local)).collect()
}

/// Settings that live in process-wide state: the UI language and the keymap.
fn apply_global(settings: &Settings, system_language: &str) {
    use filemar_core::i18n::{self, Language};
    let language = Language::resolve(&settings.language, system_language);
    i18n::set_language(language);
    filemar_core::datetime::set_format(filemar_core::datetime::DateFormat::new(&settings.dates, language));
    crate::commands::keymap::apply(&settings.shortcuts);
}
