//! The tabs of a window: each tab has its folder, its back/forward history and – once it was shown – its own
//! [`FileList`] (the per-tab cache: switching tabs shows the list at once). Tabs restored from the session read
//! their folder only when they are first shown.
//!
//! Minimal model of the port's skeleton; groups, pinning, closed-tab history, the animated tab bar and drag & drop
//! are ported from `crates/filemar/src/tabs/`.

use crate::list::FileList;
use filemar_core::history::History;
use gpui::Entity;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Tab ids are unique in the process, so state keyed by id survives moving tabs between windows.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub fn new_tab_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

pub struct Tab {
    pub id: u64,
    pub path: PathBuf,
    pub history: History,
    pub list: Option<Entity<FileList>>,
    /// Embedded shells of the tab (`terminal::tab`).
    pub terms: crate::terminal::tab::TabTerminals,
}

impl Tab {
    pub fn new(path: PathBuf) -> Self {
        Tab { id: new_tab_id(), path, history: History::default(), list: None, terms: Default::default() }
    }

    pub fn title(&self) -> Cow<'_, str> {
        folder_title(&self.path)
    }
}

/// Display name of a folder: its last component, or the path itself for roots.
pub fn folder_title(path: &Path) -> Cow<'_, str> {
    if filemar_core::virtual_folder::is_this_pc(path) {
        return Cow::Borrowed(filemar_core::i18n::t("This PC"));
    }
    match path.file_name() {
        Some(name) => name.to_string_lossy(),
        None => path.to_string_lossy(),
    }
}

pub struct Tabs {
    pub tabs: Vec<Tab>,
    pub active: usize,
    /// The tabs changed (open, close, move): the session should be saved.
    pub changed: bool,
}

impl Tabs {
    pub fn new(mut tabs: Vec<Tab>, active: usize) -> Self {
        if tabs.is_empty() {
            tabs.push(Tab::new(std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"))));
        }
        let active = active.min(tabs.len() - 1);
        Tabs { tabs, active, changed: false }
    }

    pub fn active_tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn active_tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    pub fn active_list(&self) -> Option<&Entity<FileList>> {
        self.tabs[self.active].list.as_ref()
    }

    pub fn activate(&mut self, index: usize) {
        if index < self.tabs.len() && index != self.active {
            self.active = index;
            self.changed = true;
        }
    }

    /// Opens a tab for `path` at `at` (default: after the active tab) and optionally shows it.
    pub fn open(&mut self, path: PathBuf, at: Option<usize>, activate: bool) -> usize {
        let at = at.unwrap_or(self.active + 1).min(self.tabs.len());
        self.tabs.insert(at, Tab::new(path));
        if activate {
            self.active = at;
        } else if at <= self.active {
            self.active += 1;
        }
        self.changed = true;
        at
    }

    /// Closes tab `index`; returns false for the last tab (the window closes instead).
    pub fn close(&mut self, index: usize) -> bool {
        if self.tabs.len() <= 1 || index >= self.tabs.len() {
            return false;
        }
        self.tabs.remove(index);
        if self.active > index || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.changed = true;
        true
    }

    pub fn cycle(&mut self, forward: bool) {
        let n = self.tabs.len();
        let next = if forward { (self.active + 1) % n } else { (self.active + n - 1) % n };
        self.activate(next);
    }
}
