//! The session (`session.json`): open windows with their tabs, recently closed windows, saved tab
//! sessions and recent folders. Saved often, so it is separate from the settings.

use crate::folder_colors::Rgb;
use crate::kinds::TerminalPlacement;
use crate::navigation::{History, RecentFiles, RecentPlaces};
use filemar_fs::path::{LocalPath, Place};
use filemar_fs::time::{self, Timestamp};
use serde::{Deserialize, Serialize};
use std::path::Path;

mod ids;
pub use ids::{GroupId, WindowId};

/// At most this many recently closed windows are kept.
pub const MAX_CLOSED_WINDOWS: usize = 10;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub windows: Vec<WindowSession>,
    /// Newest last.
    pub closed_windows: Vec<WindowSession>,
    pub tab_sessions: Vec<SavedTabSession>,
    pub recent_folders: RecentPlaces,
    /// Files opened from filemar, newest first.
    pub recent_files: RecentFiles,
    /// The last run of each rsync pair.
    pub sync_runs: std::collections::BTreeMap<crate::cloud::SyncPairId, crate::cloud::SyncRun>,
    /// Files and folders collected on the shelf (one for all windows).
    pub shelf: crate::shelf::Shelf,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSession {
    /// `None` for a window not opened yet (it gets an id when it opens).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<WindowId>,
    pub tabs: Vec<TabState>,
    pub groups: Vec<TabGroup>,
    pub active_tab: usize,
    pub geometry: WindowGeometry,
    pub sidebar_width: f32,
    /// When the window was closed; set for closed windows.
    #[serde(deserialize_with = "time::zero_unknown::deserialize")]
    pub closed_at: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowGeometry {
    /// `None` = let the window manager place the window.
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

impl Default for WindowGeometry {
    fn default() -> Self {
        Self { x: None, y: None, width: 1280, height: 780, maximized: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TabState {
    /// The place the tab shows; `None` when the file names none (empty, or a saved search stored by its name).
    #[serde(rename = "path", with = "crate::store::text::optional")]
    pub place: Option<Place>,
    pub group_id: Option<GroupId>,
    /// Pinned tabs stand first, show only their icon and are never in a group.
    pub pinned: bool,
    pub recursive: bool,
    pub history: History,
    /// The tab shows shells only (no file list).
    pub shell_tab: bool,
    pub terminals: Vec<TerminalState>,
    pub active_terminal: usize,
    /// Stored as the bool `terminals_below`.
    #[serde(rename = "terminals_below", with = "crate::kinds::below_flag")]
    pub terminal_placement: TerminalPlacement,
    /// Share of the tab's area the terminals take.
    pub terminal_ratio: f32,
    pub terminals_hidden: bool,
    /// A split view: this tab is the left half, the next tab the right one.
    pub split: bool,
    /// Share of the split view's width the left half takes (saved with the left half).
    pub split_ratio: SplitRatio,
    /// How the tab looks while it browses (`None`: the defaults); a folder with a saved look shows that instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<crate::folder_view::Look>,
}

/// Share of a split view's width its left half takes, leaving each half at least [`SplitRatio::MIN`]; the file
/// holds the plain number. The default (also for a value that is no number, or 0 or less) is half.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "f32", into = "f32")]
pub struct SplitRatio(f32);

impl SplitRatio {
    /// The narrowest a half gets, as a share of the pair's width.
    pub const MIN: f32 = 0.15;

    pub fn new(ratio: f32) -> Self {
        if ratio > 0.0 { SplitRatio(ratio.clamp(Self::MIN, 1.0 - Self::MIN)) } else { Self::default() }
    }

    pub fn get(self) -> f32 {
        self.0
    }
}

impl Default for SplitRatio {
    /// The two halves of a new split view are equally wide.
    fn default() -> Self {
        SplitRatio(0.5)
    }
}

impl From<f32> for SplitRatio {
    fn from(ratio: f32) -> Self {
        Self::new(ratio)
    }
}

impl From<SplitRatio> for f32 {
    fn from(ratio: SplitRatio) -> Self {
        ratio.0
    }
}

impl Default for TabState {
    fn default() -> Self {
        Self {
            place: None,
            group_id: None,
            pinned: false,
            recursive: false,
            history: History::default(),
            shell_tab: false,
            terminals: Vec::new(),
            active_terminal: 0,
            terminal_placement: TerminalPlacement::Below,
            terminal_ratio: 0.4,
            terminals_hidden: false,
            split: false,
            split_ratio: SplitRatio::default(),
            look: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalState {
    /// `None`: the default shell; stored as `""`.
    #[serde(with = "crate::launch::shell_choice")]
    pub shell: Option<crate::launch::ShellId>,
    /// The folder the shell started in; `None` (stored as `""`): the home folder.
    #[serde(with = "crate::store::text::optional_path")]
    pub directory: Option<LocalPath>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabGroup {
    pub id: GroupId,
    pub name: String,
    pub color: Rgb,
    #[serde(default)]
    pub collapsed: bool,
    /// Where the group's chip stands while the group has no tabs: the number of tabs before it.
    #[serde(default)]
    pub at: Option<usize>,
}

filemar_fs::serial_type!(
    /// A saved tab session while the app runs (not stored: made when the session file is read).
    pub TabSessionId
);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedTabSession {
    #[serde(skip, default = "TabSessionId::new")]
    pub id: TabSessionId,
    pub name: String,
    pub tabs: Vec<TabState>,
    pub groups: Vec<TabGroup>,
    pub active_tab: usize,
    /// When the tabs were saved; unknown when the file does not say.
    #[serde(with = "time::zero_unknown")]
    pub saved: Option<Timestamp>,
}

impl Default for SavedTabSession {
    /// No tabs, with a new id.
    fn default() -> Self {
        Self {
            id: TabSessionId::new(),
            name: String::new(),
            tabs: Vec::new(),
            groups: Vec::new(),
            active_tab: 0,
            saved: None,
        }
    }
}

impl Session {
    /// Loads `session.json` from `dir` (defaults if missing or broken) and what had to be left out.
    pub fn load(dir: &Path) -> (Session, crate::store::Report) {
        crate::store::load(&dir.join(crate::store::SESSION_FILE))
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        crate::store::save(&dir.join(crate::store::SESSION_FILE), self)
    }

    /// The file in which process `pid`, which does not own the session (single instance off), hands its windows to
    /// the process restarting it.
    pub fn handoff_path(dir: &Path, pid: filemar_fs::ids::Pid) -> std::path::PathBuf {
        dir.join(format!("restart-{pid}.json"))
    }

    /// Adds `window`, closed `at`, to the closed windows (newest last, at most [`MAX_CLOSED_WINDOWS`]).
    pub fn close_window(&mut self, mut window: WindowSession, at: Timestamp) {
        window.closed_at = Some(at);
        self.closed_windows.push(window);
        let excess = self.closed_windows.len().saturating_sub(MAX_CLOSED_WINDOWS);
        self.closed_windows.drain(..excess);
    }

    /// Saves tabs under `name`; an existing session with the same name (case-insensitive) is replaced and keeps its
    /// id.
    pub fn save_tab_session(&mut self, mut session: SavedTabSession) {
        let key = session.name.to_lowercase();
        match self.tab_sessions.iter_mut().find(|s| s.name.to_lowercase() == key) {
            Some(existing) => {
                session.id = existing.id;
                *existing = session;
            }
            None => self.tab_sessions.push(session),
        }
    }

    /// The saved tab session `id`.
    pub fn tab_session(&self, id: TabSessionId) -> Option<&SavedTabSession> {
        self.tab_sessions.iter().find(|s| s.id == id)
    }

    pub fn tab_session_mut(&mut self, id: TabSessionId) -> Option<&mut SavedTabSession> {
        self.tab_sessions.iter_mut().find(|s| s.id == id)
    }

    /// Removes the saved tab session `id`; returns it.
    pub fn remove_tab_session(&mut self, id: TabSessionId) -> Option<SavedTabSession> {
        let at = self.tab_sessions.iter().position(|s| s.id == id)?;
        Some(self.tab_sessions.remove(at))
    }
}

impl SavedTabSession {
    /// Copy for opening: every group gets a fresh id (loading twice never merges groups), tabs without a
    /// place are dropped and the active tab is clamped.
    pub fn instantiate(&self) -> (Vec<TabState>, Vec<TabGroup>, usize) {
        let mut groups = self.groups.clone();
        let ids: Vec<(GroupId, GroupId)> = groups
            .iter_mut()
            .map(|g| {
                let fresh = GroupId::new();
                (std::mem::replace(&mut g.id, fresh), fresh)
            })
            .collect();
        let tabs: Vec<TabState> = self
            .tabs
            .iter()
            .filter(|t| t.place.is_some())
            .map(|t| {
                let mut t = t.clone();
                t.group_id = t.group_id.and_then(|old| ids.iter().find(|(o, _)| *o == old).map(|&(_, n)| n));
                t
            })
            .collect();
        let active = self.active_tab.min(tabs.len().saturating_sub(1));
        (tabs, groups, active)
    }
}
