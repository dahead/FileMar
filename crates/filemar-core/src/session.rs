//! The session (`session.json`): open windows with their tabs, recently closed windows, saved tab
//! sessions and recent folders. Saved often, so it is separate from the settings.

use crate::folder_colors::Rgb;
use crate::history::{History, RecentFolders};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// At most this many recently closed windows are kept.
pub const MAX_CLOSED_WINDOWS: usize = 10;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub windows: Vec<WindowSession>,
    /// Newest last.
    pub closed_windows: Vec<WindowSession>,
    pub tab_sessions: Vec<SavedTabSession>,
    pub recent_folders: RecentFolders,
    /// Files opened from filemar, newest first.
    pub recent_files: RecentFolders,
    /// The last run of each rsync pair, by pair id.
    pub sync_runs: std::collections::BTreeMap<String, crate::cloud::SyncRun>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSession {
    pub id: String,
    pub tabs: Vec<TabState>,
    pub groups: Vec<TabGroup>,
    pub active_tab: usize,
    pub geometry: WindowGeometry,
    pub sidebar_width: f32,
    /// Unix seconds; set for closed windows.
    pub closed_at: Option<i64>,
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
    pub path: String,
    pub group_id: Option<String>,
    /// Pinned tabs stand first, show only their icon and are never in a group.
    pub pinned: bool,
    pub recursive: bool,
    pub history: History,
    /// The tab shows shells only (no file list).
    pub shell_tab: bool,
    pub terminals: Vec<TerminalState>,
    pub active_terminal: usize,
    /// Terminals below the list (else beside it).
    pub terminals_below: bool,
    /// Share of the tab's area the terminals take.
    pub terminal_ratio: f32,
    pub terminals_hidden: bool,
    /// A split view: this tab is the left half, the next tab the right one.
    pub split: bool,
    /// Share of the split view's width the left half takes (saved with the left half).
    pub split_ratio: f32,
    /// A compare view made in this process (its result may still be in memory). Never saved nor sent to another
    /// process: there job ids start again and name other results, so a compare view read back is dropped.
    #[serde(skip)]
    pub compare_here: bool,
}

/// The two halves of a new split view are equally wide.
pub const SPLIT_RATIO: f32 = 0.5;

impl Default for TabState {
    fn default() -> Self {
        Self {
            path: String::new(),
            group_id: None,
            pinned: false,
            recursive: false,
            history: History::default(),
            shell_tab: false,
            terminals: Vec::new(),
            active_terminal: 0,
            terminals_below: true,
            terminal_ratio: 0.4,
            terminals_hidden: false,
            split: false,
            split_ratio: SPLIT_RATIO,
            compare_here: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalState {
    /// Shell id as detected by the platform layer.
    pub shell: String,
    pub directory: String,
    /// A running shell parked while its tab moves to another window (0: none). Never saved.
    #[serde(skip)]
    pub live: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabGroup {
    pub id: String,
    pub name: String,
    pub color: Rgb,
    #[serde(default)]
    pub collapsed: bool,
    /// Where the group's chip stands while the group has no tabs: the number of tabs before it.
    #[serde(default)]
    pub at: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedTabSession {
    pub name: String,
    pub tabs: Vec<TabState>,
    pub groups: Vec<TabGroup>,
    pub active_tab: usize,
    /// Unix seconds.
    pub saved: i64,
}

impl Session {
    pub fn load(dir: &Path) -> Session {
        crate::store::load(&dir.join(crate::store::SESSION_FILE))
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        crate::store::save(&dir.join(crate::store::SESSION_FILE), self)
    }

    /// The file in which process `pid`, which does not own the session (single instance off), hands its windows to
    /// the process restarting it.
    pub fn handoff_path(dir: &Path, pid: u32) -> std::path::PathBuf {
        dir.join(format!("restart-{pid}.json"))
    }

    /// Moves window `index` to the closed windows (newest last, at most [`MAX_CLOSED_WINDOWS`]).
    pub fn close_window(&mut self, index: usize, now: i64) {
        let mut w = self.windows.remove(index);
        w.closed_at = Some(now);
        self.closed_windows.push(w);
        let excess = self.closed_windows.len().saturating_sub(MAX_CLOSED_WINDOWS);
        self.closed_windows.drain(..excess);
    }

    /// Reopens the most recently closed window.
    pub fn reopen_window(&mut self) -> Option<&WindowSession> {
        let mut w = self.closed_windows.pop()?;
        w.closed_at = None;
        self.windows.push(w);
        self.windows.last()
    }

    /// Saves tabs under `name`; an existing session with the same name (case-insensitive) is replaced.
    pub fn save_tab_session(&mut self, session: SavedTabSession) {
        let key = session.name.to_lowercase();
        match self.tab_sessions.iter_mut().find(|s| s.name.to_lowercase() == key) {
            Some(existing) => *existing = session,
            None => self.tab_sessions.push(session),
        }
    }

    pub fn find_tab_session(&self, name: &str) -> Option<&SavedTabSession> {
        let key = name.to_lowercase();
        self.tab_sessions.iter().find(|s| s.name.to_lowercase() == key)
    }
}

impl SavedTabSession {
    /// Copy for opening: every group gets a fresh id (loading twice never merges groups), tabs without a
    /// path are dropped and the active tab is clamped.
    pub fn instantiate(&self, new_id: &mut dyn FnMut() -> String) -> (Vec<TabState>, Vec<TabGroup>, usize) {
        let mut groups = self.groups.clone();
        let ids: Vec<(String, String)> = groups
            .iter_mut()
            .map(|g| {
                let fresh = new_id();
                (std::mem::replace(&mut g.id, fresh.clone()), fresh)
            })
            .collect();
        let tabs: Vec<TabState> = self
            .tabs
            .iter()
            .filter(|t| !t.path.trim().is_empty())
            .map(|t| {
                let mut t = t.clone();
                t.group_id = t.group_id.and_then(|old| ids.iter().find(|(o, _)| *o == old).map(|(_, n)| n.clone()));
                t
            })
            .collect();
        let active = self.active_tab.min(tabs.len().saturating_sub(1));
        (tabs, groups, active)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(path: &str, group: Option<&str>) -> TabState {
        TabState { path: path.into(), group_id: group.map(Into::into), ..Default::default() }
    }

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Session::default();
        s.windows.push(WindowSession { id: "w1".into(), tabs: vec![tab("/a", None)], ..Default::default() });
        s.recent_folders.visit("/a", crate::paths::PathCase::Sensitive);
        s.save(dir.path()).unwrap();
        assert_eq!(Session::load(dir.path()), s);
    }

    #[test]
    fn closed_windows_are_limited() {
        let mut s = Session::default();
        for i in 0..12 {
            s.windows.push(WindowSession { id: i.to_string(), ..Default::default() });
            s.close_window(0, i);
        }
        assert_eq!(s.closed_windows.len(), MAX_CLOSED_WINDOWS);
        assert_eq!(s.reopen_window().unwrap().id, "11");
        assert_eq!(s.windows[0].closed_at, None);
    }

    #[test]
    fn tab_sessions() {
        let mut s = Session::default();
        let group = TabGroup { id: "g".into(), name: "Work".into(), color: Rgb(1, 2, 3), collapsed: false, at: None };
        let saved = SavedTabSession {
            name: "Work".into(),
            tabs: vec![tab("/a", Some("g")), tab(" ", None), tab("/b", None)],
            groups: vec![group],
            active_tab: 5,
            saved: 0,
        };
        s.save_tab_session(saved.clone());
        s.save_tab_session(SavedTabSession { name: "WORK".into(), ..saved });
        assert_eq!(s.tab_sessions.len(), 1, "same name replaces");
        let mut n = 0;
        let (tabs, groups, active) = s.find_tab_session("work").unwrap().instantiate(&mut || {
            n += 1;
            format!("new{n}")
        });
        assert_eq!(tabs.len(), 2);
        assert_eq!(groups[0].id, "new1");
        assert_eq!(tabs[0].group_id.as_deref(), Some("new1"));
        assert_eq!(active, 1);
    }
}
