//! State shared by all windows of the process, as a GPUI global: settings, the session (closed windows, recent
//! folders), the sidebar locations and installed shells (read once in the background). Read it with
//! `cx.global::<Shared>()`; change settings through [`Shared::save_settings`] and refresh the windows.
#![allow(clippy::partial_pub_fields, reason = "migrated in M5")]

use crate::persist::{self, Saver};
use filemar_core::launch::ShellInfo;
use filemar_core::session::Session;
use filemar_core::settings::Settings;
use filemar_core::store::Report;
use filemar_platform::Location;
use gpui::{App, BorrowAppContext as _, Global};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

pub(crate) struct Shared {
    pub(crate) settings: Settings,
    settings_saver: Saver<Settings>,
    /// Bumped with every settings change, so every window can follow it.
    pub(crate) settings_version: u64,
    /// Closed windows, recent folders and tab sessions; `windows` is filled when the session is saved.
    pub(crate) session: Session,
    session_saver: Saver<Session>,
    /// The session changed (tabs, navigation, window geometry) and should be saved soon.
    pub(crate) session_dirty: bool,
    /// Sidebar locations (user folders, cloud, drives), read once in the background.
    pub(crate) locations: Arc<OnceLock<Vec<Location>>>,
    /// Installed shells (default first), detected once in the background.
    pub(crate) shells: Arc<OnceLock<Vec<ShellInfo>>>,
    /// Another filemar process owns the session (single instance off): this one never writes `session.json`.
    pub(crate) separate: bool,
    /// A tray icon exists (minimize to tray, keep running in the tray).
    pub(crate) tray: bool,
    /// The OS UI language ("de-DE"), used while the language setting follows the system.
    pub(crate) system_language: String,
    /// Folder of the settings and session files.
    pub(crate) config_dir: PathBuf,
    /// Update checks and downloads (all windows show their state).
    pub(crate) update: crate::update::Updater,
    /// Network drives and mounts: reachability, reconnecting.
    pub(crate) network: crate::network::NetworkMonitor,
    /// Which items carry tags (on its own thread).
    pub(crate) tag_index: crate::tag_index::TagIndexService,
    /// Stored files (settings, session, tag index) that could not be read in full at the start: a card per file in
    /// every window says so until it is closed.
    store_notices: Vec<StoreNotice>,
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

/// A stored file whose reading at the start can leave a notice card.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Store {
    Settings,
    Session,
    TagIndex,
}

/// What a store's card says: that defaults are in use, and why and where the old file is kept.
pub(crate) struct StoreNotice {
    pub(crate) store: Store,
    pub(crate) title: String,
    pub(crate) text: String,
}

impl StoreNotice {
    /// The card for `store` after reading it gave `report`; `None` when it was read cleanly.
    pub(crate) fn of(store: Store, report: &Report) -> Option<Self> {
        use filemar_i18n::{t, tf};
        if report.is_clean() {
            return None;
        }
        let dropped = report.dropped.join(", ");
        let (title, what) = match (store, report.unreadable) {
            (Store::Settings, true) => (t("app.default_settings_loaded"), t("app.settings_unreadable").to_owned()),
            (Store::Settings, false) => (t("app.some_default_settings"), tf!("app.settings_partial", dropped)),
            (Store::Session, true) => (t("app.session_not_restored"), t("app.session_unreadable").to_owned()),
            (Store::Session, false) => (t("app.session_partly_restored"), tf!("app.session_partial", dropped)),
            (Store::TagIndex, true) => (t("app.tag_index_reset"), t("app.tag_index_unreadable").to_owned()),
            (Store::TagIndex, false) => (t("app.tag_index_partly_read"), tf!("app.tag_index_partial", dropped)),
        };
        let kept = match &report.copy {
            Some(copy) => tf!("app.store_file_kept", copy.display()),
            None => t("app.store_file_not_kept").to_owned(),
        };
        Some(Self { store, title: title.to_owned(), text: format!("{what} {kept}") })
    }
}

impl Global for Shared {}

impl Shared {
    pub(crate) fn new(
        mut settings: Settings,
        session: Session,
        config_dir: PathBuf,
        repaint: crate::worker::Repaint,
    ) -> Self {
        let platform = filemar_platform::current();
        let locations = Arc::new(OnceLock::new());
        let cell = locations.clone();
        let _ = std::thread::Builder::new().name("locations".into()).spawn(move || {
            let _ = cell.set(platform.places().locations());
        });
        let shells = Arc::new(OnceLock::new());
        let cell = shells.clone();
        let _ = std::thread::Builder::new().name("shells".into()).spawn(move || {
            let _ = cell.set(platform.shells().shells());
        });
        crate::commands::set_platform();
        let system_language = platform.system().ui_language();
        apply_global(&settings, &system_language);
        // The first start names Finder's color tags in the UI language; they are saved with the next change.
        settings.tags.get_or_insert_with(filemar_core::tags::defaults);
        let update = crate::update::Updater::new(&settings);
        // SFTP logins ask the user's SSH agent; servers coming and going redraw the windows (the navigation pane's
        // Network section).
        filemar_remote::hub().use_agent(Arc::new(SystemAgent));
        let redraw = repaint.clone();
        filemar_remote::hub().on_change(move || redraw());
        let network = crate::network::NetworkMonitor::start(repaint);
        network.set_pair_folders(pair_folders(&settings));
        Self {
            settings,
            settings_saver: persist::settings_saver(config_dir.clone()),
            settings_version: 0,
            session,
            session_saver: persist::session_saver(config_dir.clone()),
            session_dirty: false,
            locations,
            shells,
            separate: false,
            tray: false,
            system_language,
            config_dir: config_dir.clone(),
            update,
            network,
            tag_index: crate::tag_index::TagIndexService::start(config_dir, platform.path_case()),
            store_notices: Vec::new(),
            places: Default::default(),
        }
    }

    pub(crate) fn get(cx: &App) -> &Shared {
        cx.global::<Shared>()
    }

    /// Which paths are places with their own icon, and a version that changes only when they do (views compare it
    /// to mark their items again). Built again when the locations were read or the network monitor looked again.
    pub(crate) fn places(&self) -> (Arc<crate::places::Places>, u64) {
        let net = self.network.snapshot();
        let locations = self.locations.get();
        let key = (locations.is_some(), net.version);
        let mut cache = self.places.borrow_mut();
        if cache.built != Some(key) {
            cache.built = Some(key);
            let case = filemar_platform::current().path_case();
            let places = crate::places::Places::build(locations.map_or(&[][..], Vec::as_slice), &net, case);
            if places != *cache.places {
                cache.places = Arc::new(places);
                cache.version += 1;
            }
        }
        (cache.places.clone(), cache.version)
    }

    /// Saves the settings in the background; call `cx.refresh_windows()` afterwards so every window follows.
    pub(crate) fn save_settings(&mut self, cx: &mut App) {
        apply_global(&self.settings, &self.system_language);
        crate::commands::keymap::apply(&self.settings.shortcuts, cx);
        self.network.set_pair_folders(pair_folders(&self.settings));
        self.update.configure(&self.settings);
        self.settings_saver.send(self.settings.clone());
        self.settings_version += 1;
    }

    /// Another filemar process owns the session (single instance off): this one neither restores nor saves it.
    pub(crate) fn separate(&mut self) {
        self.separate = true;
        self.session_saver.disable();
    }

    /// Writes `session` in the background.
    pub(crate) fn save_session(&mut self) {
        self.session_dirty = false;
        self.session_saver.send(self.session.clone());
    }

    /// Writes the pending settings and session and stops the saver threads (at exit).
    pub(crate) fn finish(&mut self) {
        self.session_saver.send(self.session.clone());
        self.session_saver.finish();
        self.settings_saver.finish();
        self.tag_index.finish();
    }

    /// The shells to choose from: the installed ones (default first) and the user's own from the settings; `None`
    /// while the installed ones are still being looked for.
    pub(crate) fn shell_list(&self) -> Option<Vec<ShellInfo>> {
        let detected = self.shells.get()?;
        let style = filemar_core::copy_path::PathStyle::native();
        Some(filemar_core::launch::with_custom_shells(detected, &self.settings.custom_shells, style))
    }

    /// The cards of stored files that could not be read in full, oldest first.
    pub(crate) fn store_notices(&self) -> &[StoreNotice] {
        &self.store_notices
    }

    /// Shows `notice` in every window (instead of an earlier one of the same store).
    pub(crate) fn show_store_notice(notice: StoreNotice, cx: &mut App) {
        cx.update_global::<Shared, _>(|s, _| {
            s.store_notices.retain(|n| n.store != notice.store);
            s.store_notices.push(notice);
        });
        cx.refresh_windows();
    }

    /// Closes the card of `store` in every window.
    pub(crate) fn close_store_notice(store: Store, cx: &mut App) {
        cx.update_global::<Shared, _>(|s, _| s.store_notices.retain(|n| n.store != store));
        cx.refresh_windows();
    }

    /// Records a visited folder for the recent folders list.
    pub(crate) fn visited(&mut self, folder: &std::path::Path) {
        let case = filemar_platform::current().path_case();
        self.session.recent_folders.visit(&folder.to_string_lossy(), case);
    }
}

/// Changes the settings, saves them and lets every window follow.
pub(crate) fn update_settings(cx: &mut App, f: impl FnOnce(&mut Settings)) {
    cx.update_global::<Shared, _>(|s, cx| {
        f(&mut s.settings);
        s.save_settings(cx);
    });
    cx.refresh_windows();
}

/// Shows a card when the tag index, read on its own thread, could not be read in full.
pub(crate) fn watch_tag_index(cx: &mut App) {
    let Some(loaded) = cx.update_global::<Shared, _>(|s, _| s.tag_index.take_report()) else { return };
    cx.spawn(async move |cx| {
        let Ok(report) = loaded.await else { return };
        if let Some(notice) = StoreNotice::of(Store::TagIndex, &report) {
            cx.update(|cx| Shared::show_store_notice(notice, cx));
        }
    })
    .detach();
}

/// The rsync pairs' local folders (the network monitor tells which are missing).
/// remote's way to the SSH agent: the platform's connection (Linux `SSH_AUTH_SOCK`, Windows the OpenSSH agent's
/// pipe).
struct SystemAgent;

impl filemar_remote::AgentSocket for SystemAgent {
    fn connect(&self) -> std::io::Result<Box<dyn filemar_remote::AgentStream>> {
        Ok(Box::new(filemar_platform::current().network().ssh_agent()?))
    }
}

fn pair_folders(settings: &Settings) -> Vec<PathBuf> {
    let pairs = &settings.cloud.rsync.pairs;
    pairs.iter().filter(|p| !p.local.is_empty()).map(|p| PathBuf::from(&p.local)).collect()
}

/// Settings that live in process-wide state: the UI language and the date format.
fn apply_global(settings: &Settings, system_language: &str) {
    use filemar_i18n::{self as i18n, Language};
    let language = Language::resolve(&settings.language, system_language);
    i18n::set_language(language);
    filemar_fs::listing::set_date_format(filemar_fs::listing::DateFormat::new(&settings.dates, language));
}

/// The volumes as they are now, read when a drag starts: a stick mounted a minute ago is a volume of its own
/// (a drop there copies), one that is gone is none any more. The drives come from the network monitor, which
/// follows mounts; the locations read at the start only add what it does not list.
pub(crate) fn current_volumes(cx: &App) -> Arc<Vec<PathBuf>> {
    let shared = Shared::get(cx);
    let net = shared.network.snapshot();
    let mut found = volumes(&net.drives);
    found.extend(volumes(&net.locations));
    if !net.ready {
        found.extend(volumes(shared.locations.get().map(Vec::as_slice).unwrap_or_default()));
    }
    found.sort_by_key(|p| std::cmp::Reverse(p.as_os_str().len()));
    found.dedup();
    Arc::new(found)
}

/// Mount points of drives and network locations, longest first, so the first prefix match is the volume.
fn volumes(locations: &[Location]) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = locations
        .iter()
        .filter(|l| {
            matches!(l.group, filemar_platform::LocationGroup::Drives | filemar_platform::LocationGroup::Network)
        })
        .map(|l| l.path.clone())
        .collect();
    v.sort_by_key(|p| std::cmp::Reverse(p.as_os_str().len()));
    v
}
