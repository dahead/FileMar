//! State shared by all windows of the process: settings, the session (closed windows, recent folders), the sidebar
//! locations, and requests from a window to the runner (open or close windows, move tabs between windows).

use super::persist::{self, Saver};
use egui::Pos2;
use filemar_core::session::{Session, TabGroup, TabState};
use filemar_core::settings::Settings;
use filemar_core::terminal::shell::ShellInfo;
use filemar_platform::{Location, Platform};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

/// Tabs on their way to another window (or a new one, or another filemar process), with their groups.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct TabBundle {
    pub tabs: Vec<TabState>,
    pub groups: Vec<TabGroup>,
    pub active: usize,
}

/// A group as other windows see it (group menus, the settings page).
#[derive(Clone, Debug, PartialEq)]
pub struct GroupInfo {
    pub id: String,
    pub name: String,
    pub color: filemar_core::folder_colors::Rgb,
    pub tabs: usize,
}

/// An open window as the other windows see it: its session id, active tab title and groups in tab bar order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowInfo {
    pub id: String,
    pub title: String,
    /// Number of tabs.
    pub tabs: usize,
    pub groups: Vec<GroupInfo>,
}

/// What a window asks the runner to do after its frame.
pub enum Request {
    /// A new window with these tabs (empty: one tab with the home folder).
    NewWindow(TabBundle),
    ReopenClosedWindow,
    /// Tabs moving to the window with session id `window` (a new window if it is gone).
    GiveTabs {
        bundle: TabBundle,
        window: String,
    },
    /// Every tab of this window moves to the window with this session id; this window closes.
    MergeInto(String),
    /// A tab command for another window (the settings page manages the groups of all windows).
    TabCmd {
        window: String,
        cmd: crate::tabs::menu::TabCmd,
    },
    /// Tabs dragged out of the window and released at `pointer` (window coordinates, points): they move to the
    /// window under the pointer, or to a new window there.
    DropTabs {
        bundle: TabBundle,
        pointer: Pos2,
    },
    /// Every tab was dragged out and released at `pointer`: the tabs join the window under the pointer and this
    /// window closes (nothing happens if there is no window there).
    MergeWindow(Pos2),
    /// Tabs dragged outside the window that the app follows itself (where it knows window positions): pointer
    /// (window coordinates) and number of tabs, so the window under the pointer can show where they would land.
    /// `None` when the drag ended.
    HoverTabs(Option<(Pos2, usize)>),
    /// The system took over a drag (files dragged out of the window): egui must see the pointer button go up.
    ReleasePointer,
    /// Minimize to the tray: hide the window.
    Hide,
    /// The user wants to quit (asks first while file operations run).
    Exit,
    /// Start filemar again with administrator rights and quit (Windows; the session is kept).
    RestartElevated,
    /// Put the downloaded update in place and restart with the session.
    InstallUpdate,
    /// Quit now; running file operations are cancelled.
    ExitNow,
    /// Quit as soon as no file operation runs any more.
    ExitWhenDone,
    /// Close the window with this session id like its close button (self-test).
    CloseWindow(String),
}

pub struct Shared {
    pub platform: &'static dyn Platform,
    pub settings: Settings,
    settings_saver: Saver<Settings>,
    /// Bumped with every settings change, so every window can follow it (theme) and repaints.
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
    pub requests: Vec<Request>,
    /// Open windows in the order they were opened ("Window 2"); each window keeps its own entry up to date.
    pub windows: Vec<WindowInfo>,
    /// Windows of other filemar processes ("Move to window" menus, tab drags), refreshed on focus.
    pub peers: Vec<crate::runner::PeerWindow>,
    /// Self-test or theme screenshots: nothing is saved and no other process sees this one.
    pub isolated: bool,
    /// A tray icon exists (minimize to tray, keep running in the tray).
    pub tray: bool,
    /// File operations of all windows.
    pub ops: crate::ops::Operations,
    /// Items cut to the clipboard (shown faded in every window).
    pub cut: Option<crate::list::CutMark>,
    /// The OS UI language ("de-DE"), used while the language setting follows the system.
    pub system_language: String,
    /// Folder of the settings and session files.
    pub config_dir: PathBuf,
    /// Update checks and downloads (all windows show their state).
    pub update: crate::update::Updater,
    /// Network drives and mounts: reachability, reconnecting.
    pub network: crate::network::NetworkMonitor,
}

impl Shared {
    pub fn new(platform: &'static dyn Platform, settings: Settings, session: Session, config_dir: PathBuf) -> Self {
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
            requests: Vec::new(),
            windows: Vec::new(),
            peers: Vec::new(),
            isolated: false,
            tray: false,
            ops: crate::ops::Operations::new(platform),
            cut: None,
            system_language,
            config_dir,
            update,
            network: crate::network::NetworkMonitor::start(platform),
        }
    }

    /// Saves the settings in the background and lets every window follow the change.
    pub fn save_settings(&mut self) {
        apply_global(&self.settings, &self.system_language);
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

/// Settings that live in process-wide state: the UI language and the keymap.
fn apply_global(settings: &Settings, system_language: &str) {
    use filemar_core::i18n::{self, Language};
    i18n::set_language(Language::resolve(&settings.language, system_language));
    crate::commands::keymap::apply(&settings.shortcuts);
}
