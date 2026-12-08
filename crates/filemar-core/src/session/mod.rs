//! The session (`session.json`): open windows with their tabs, recently closed windows, saved tab
//! sessions and recent folders. Saved often, so it is separate from the settings.

use crate::navigation::{RecentFiles, RecentPlaces};
use filemar_fs::time::{self, Timestamp};
use serde::{Deserialize, Serialize};
use std::path::Path;

mod ids;
mod record;
mod saved;
mod tabs;
pub use ids::{GroupId, WindowId};
pub use record::tab_list;
pub use saved::{SavedTabSession, SessionName, TabSessionId};
pub use tabs::{
    PaneShare, SplitRatio, TabContent, TabGroup, TabState, TabStrip, TerminalDock, TerminalPane, TerminalState,
};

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
    #[serde(flatten)]
    pub strip: TabStrip,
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

    /// Saves tabs under their name; an existing session with the same name is replaced and keeps its id.
    pub fn save_tab_session(&mut self, mut session: SavedTabSession) {
        match self.tab_sessions.iter_mut().find(|s| s.name == session.name) {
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
