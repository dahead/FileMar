//! State shared by all windows of the process, as a GPUI global: settings, the session (closed windows, recent
//! folders), the sidebar locations and installed shells (read once in the background). Read it with
//! [`Shared::get`]; change the settings with [`Shared::change_settings`] (written a moment later on the saver
//! thread, once for a burst of changes) and the session with [`Shared::change_session`].

use crate::persist::{self, Saver};
use filemar_core::launch::ShellInfo;
use filemar_core::session::Session;
use filemar_core::settings::Settings;
use filemar_core::store::Report;
use filemar_platform::Location;
use gpui::{App, BorrowAppContext as _, Global};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// Settings changes within this time are written together (a Ctrl+wheel zoom, clicking through themes).
const SETTINGS_SAVE_DELAY: Duration = Duration::from_millis(500);

pub(crate) struct Shared {
    settings: Settings,
    settings_saver: Saver<Settings>,
    /// A settings save is scheduled ([`SETTINGS_SAVE_DELAY`]).
    settings_save_pending: bool,
    /// Bumped with every settings change, so every window can follow it.
    settings_version: u64,
    /// Closed windows, recent folders and tab sessions; `windows` is filled when the session is saved.
    session: Session,
    session_saver: Saver<Session>,
    /// What the process found at the start and the services every window uses.
    found: Found,
    /// Stored files (settings, session, tag index) that could not be read in full at the start: a card per file in
    /// every window says so until it is closed.
    store_notices: Vec<StoreNotice>,
    /// Which paths are places with their own icon ([`Shared::places`]).
    places: std::cell::RefCell<PlacesCache>,
}

/// What the process found at the start (read once, some in the background) and the services every window uses.
struct Found {
    /// Sidebar locations (user folders, cloud, drives), read once in the background.
    locations: Arc<OnceLock<Vec<Location>>>,
    /// Installed shells (default first), detected once in the background.
    shells: Arc<OnceLock<Vec<ShellInfo>>>,
    /// Another filemar process owns the session (single instance off): this one never writes `session.json`.
    separate: bool,
    /// The OS UI language ("de-DE"), used while the language setting follows the system.
    system_language: String,
    /// Folder of the settings and session files.
    config_dir: PathBuf,
    /// Update checks and downloads (all windows show their state).
    update: crate::update::Updater,
    /// Network drives and mounts: reachability, reconnecting.
    network: crate::network::NetworkMonitor,
    /// Which items carry tags (on its own thread).
    tag_index: crate::tag_index::TagIndexService,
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
        repaint: filemar_ui_base::worker::Repaint,
    ) -> Self {
        let platform = filemar_platform::current();
        let locations = Arc::new(OnceLock::new());
        let cell = locations.clone();
        let _ = filemar_ui_base::worker::start("locations", move || {
            let _ = cell.set(platform.places().locations());
        });
        let shells = Arc::new(OnceLock::new());
        let cell = shells.clone();
        let _ = filemar_ui_base::worker::start("shells", move || {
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
            settings_save_pending: false,
            settings_version: 0,
            session,
            session_saver: persist::session_saver(config_dir.clone()),
            found: Found {
                locations,
                shells,
                separate: false,
                system_language,
                config_dir: config_dir.clone(),
                update,
                network,
                tag_index: crate::tag_index::TagIndexService::start(config_dir, platform.path_case()),
            },
            store_notices: Vec::new(),
            places: Default::default(),
        }
    }

    pub(crate) fn get(cx: &App) -> &Shared {
        cx.global::<Shared>()
    }

    pub(crate) fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Changes with every settings change ([`Self::change_settings`]): views compare it to follow the settings.
    pub(crate) fn settings_version(&self) -> u64 {
        self.settings_version
    }

    pub(crate) fn session(&self) -> &Session {
        &self.session
    }

    /// The sidebar locations (empty while they are still being read in the background).
    pub(crate) fn locations(&self) -> &Arc<OnceLock<Vec<Location>>> {
        &self.found.locations
    }

    /// Another filemar process owns the session (single instance off).
    pub(crate) fn is_separate(&self) -> bool {
        self.found.separate
    }

    /// The OS UI language ("de-DE").
    pub(crate) fn system_language(&self) -> &str {
        &self.found.system_language
    }

    /// Folder of the settings and session files.
    pub(crate) fn config_dir(&self) -> &Path {
        &self.found.config_dir
    }

    pub(crate) fn update(&self) -> &crate::update::Updater {
        &self.found.update
    }

    pub(crate) fn network(&self) -> &crate::network::NetworkMonitor {
        &self.found.network
    }

    pub(crate) fn tag_index(&self) -> &crate::tag_index::TagIndexService {
        &self.found.tag_index
    }

    /// Changes the settings with `f` and applies what follows from them in the process (language and dates,
    /// shortcuts, the sync pairs' folders, update checks). Every window follows with its next frame (the settings'
    /// version changes; call `cx.refresh_windows()` where nothing else redraws them). The settings are written a
    /// moment later on the saver thread: the changes until then are written once ([`SETTINGS_SAVE_DELAY`]).
    pub(crate) fn change_settings<R>(cx: &mut App, f: impl FnOnce(&mut Settings) -> R) -> R {
        let result = cx.update_global::<Shared, _>(|s, _| f(&mut s.settings));
        Self::settings_changed(cx);
        result
    }

    /// [`Self::change_settings`] for a change that may turn out to change nothing: `f` says whether it did.
    pub(crate) fn change_settings_if(cx: &mut App, f: impl FnOnce(&mut Settings) -> bool) -> bool {
        let changed = cx.update_global::<Shared, _>(|s, _| f(&mut s.settings));
        if changed {
            Self::settings_changed(cx);
        }
        changed
    }

    /// Applies changed settings and schedules their save (once for all changes until it runs).
    fn settings_changed(cx: &mut App) {
        let schedule = cx.update_global::<Shared, _>(|s, cx| {
            s.apply_settings(cx);
            !std::mem::replace(&mut s.settings_save_pending, true)
        });
        if schedule {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(SETTINGS_SAVE_DELAY).await;
                cx.update(|cx| cx.update_global::<Shared, _>(|s, _| s.send_settings()));
            })
            .detach();
        }
    }

    /// Changes the session with `f`. It is written with the next session save (`window_list::schedule_save`,
    /// [`Self::save_session`] or the exit).
    pub(crate) fn change_session<R>(cx: &mut App, f: impl FnOnce(&mut Session) -> R) -> R {
        cx.update_global::<Shared, _>(|s, _| f(&mut s.session))
    }

    /// Takes the report of reading the tag index (once).
    fn take_tag_index_report(cx: &mut App) -> Option<futures::channel::oneshot::Receiver<Report>> {
        cx.update_global::<Shared, _>(|s, _| s.found.tag_index.take_report())
    }

    /// Which paths are places with their own icon, and a version that changes only when they do (views compare it
    /// to mark their items again). Built again when the locations were read or the network monitor looked again.
    pub(crate) fn places(&self) -> (Arc<crate::places::Places>, u64) {
        self.places_for(&self.found.network.snapshot())
    }

    /// The same for the network monitor's check `net` the caller already holds (the list's paint reads it once).
    pub(crate) fn places_for(&self, net: &crate::network::NetSnapshot) -> (Arc<crate::places::Places>, u64) {
        let locations = self.found.locations.get();
        let key = (locations.is_some(), net.version);
        let mut cache = self.places.borrow_mut();
        if cache.built != Some(key) {
            cache.built = Some(key);
            let case = filemar_platform::current().path_case();
            let places = crate::places::Places::build(locations.map_or(&[][..], Vec::as_slice), net, case);
            if places != *cache.places {
                cache.places = Arc::new(places);
                cache.version += 1;
            }
        }
        (cache.places.clone(), cache.version)
    }

    /// What follows from changed settings in the process; the version tells every window.
    fn apply_settings(&mut self, cx: &mut App) {
        apply_global(&self.settings, &self.found.system_language);
        crate::commands::keymap::apply(&self.settings.shortcuts, cx);
        self.found.network.set_pair_folders(pair_folders(&self.settings));
        self.found.update.configure(&self.settings);
        self.settings_version += 1;
    }

    /// Hands the settings to the saver thread (the scheduled save, or what is pending at the exit).
    fn send_settings(&mut self) {
        if std::mem::take(&mut self.settings_save_pending) {
            self.settings_saver.send(self.settings.clone());
        }
    }

    /// Another filemar process owns the session (single instance off): this one neither restores nor saves it.
    pub(crate) fn separate(&mut self) {
        self.found.separate = true;
        self.session_saver.disable();
    }

    /// Writes the session in the background.
    pub(crate) fn save_session(cx: &mut App) {
        cx.update_global::<Shared, _>(|s, _| s.session_saver.send(s.session.clone()));
    }

    /// Writes the pending settings and the session and stops the saver threads (at exit).
    pub(crate) fn finish(cx: &mut App) {
        cx.update_global::<Shared, _>(|s, _| {
            s.send_settings();
            s.session_saver.send(s.session.clone());
            s.session_saver.finish();
            s.settings_saver.finish();
            s.found.tag_index.finish();
        });
    }

    /// The shells to choose from: the installed ones (default first) and the user's own from the settings; `None`
    /// while the installed ones are still being looked for.
    pub(crate) fn shell_list(&self) -> Option<Vec<ShellInfo>> {
        let detected = self.found.shells.get()?;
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
    pub(crate) fn visited(folder: &std::path::Path, cx: &mut App) {
        let case = filemar_platform::current().path_case();
        Self::change_session(cx, |s| s.recent_folders.visit(&folder.to_string_lossy(), case));
    }
}

/// Changes the settings ([`Shared::change_settings`]) and redraws every window.
pub(crate) fn update_settings(cx: &mut App, f: impl FnOnce(&mut Settings)) {
    Shared::change_settings(cx, f);
    cx.refresh_windows();
}

/// Shows a card when the tag index, read on its own thread, could not be read in full.
pub(crate) fn watch_tag_index(cx: &mut App) {
    let Some(loaded) = Shared::take_tag_index_report(cx) else { return };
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
    let net = shared.found.network.snapshot();
    let mut found = volumes(&net.drives);
    found.extend(volumes(&net.locations));
    if !net.ready {
        found.extend(volumes(shared.found.locations.get().map(Vec::as_slice).unwrap_or_default()));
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
