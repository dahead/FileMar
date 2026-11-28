//! The tabs of a window: each tab has its folder, its back/forward history, an optional group and – once it was
//! shown – its own [`FileList`] (the per-tab cache: switching tabs shows the list at once). Tabs restored from the
//! session read their folder only when they are first shown.
//!
//! Group members always stand together. A group outlives its tabs: without tabs it stays (settings, session, "Add tab to group") but has no chip in the tab bar. The tab bar's layout and animation state is in [`bar`], its elements in
//! [`paint`] (the window wires them up in `app/tab_bar.rs`), group operations in [`groups`], conversion to and from the session in [`session`].
#![allow(clippy::multiple_inherent_impl, clippy::partial_pub_fields, reason = "migrated in M6")]

pub mod bar;
pub mod drag;
pub mod group_name;
mod group_place;
pub mod groups;
pub mod list_menu;
pub mod menu;
pub mod paint;
pub mod session;
mod split;
pub mod title;

use crate::list::FileList;
use filemar_core::folder_colors::Rgb;
use filemar_core::navigation::History;
use filemar_core::place::{Place, PlaceKind};
use filemar_core::session::{TabGroup, TabState};
use filemar_core::settings::NewTabPosition;
use gpui::{App, Entity};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Closed tabs kept per window for "Reopen closed tab".
const MAX_CLOSED: usize = 25;

/// Tab ids are unique in the process, so animations keyed by id survive moving tabs between windows.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub fn new_tab_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

pub struct Tab {
    pub id: u64,
    /// The shown place: read through [`Self::path`] / [`Self::place`], set only through [`Self::set_path`], so the
    /// path and its kind stay in step.
    place: Place,
    pub history: History,
    pub group: Option<String>,
    /// Pinned: first in the bar, icon only, never in a group.
    pub pinned: bool,
    pub list: Option<Entity<FileList>>,
    /// The jobs view, in place of the list while the tab shows `::Jobs`.
    pub jobs: Option<Entity<crate::jobs::JobsView>>,
    /// The result of a compare view moved here from another window, held while the tab lives: its list is made
    /// only when the tab is first shown, and the result may have no other holder by then.
    pub compared: Option<crate::compared::SharedResult>,
    /// The other half of the split view this tab is in (its id; [`split`]).
    pub split: Option<u64>,
    /// Share of the split view's width the left half takes (kept on the left half).
    pub split_ratio: f32,
    /// Embedded shells of the tab (`terminal::tab`).
    pub terms: crate::terminal::tab::TabTerminals,
    /// Item to select once the list exists and has read the folder (`/select` from the command line).
    pub pending_select: Option<String>,
    /// The rest of the saved state this port does not model yet (sort, terminals): kept as it was, so a session
    /// survives a round trip unchanged.
    pub saved: TabState,
}

impl Tab {
    pub fn new(path: PathBuf) -> Self {
        Self {
            id: new_tab_id(),
            place: crate::archive::place(path),
            history: History::default(),
            group: None,
            pinned: false,
            list: None,
            jobs: None,
            compared: None,
            split: None,
            split_ratio: filemar_core::session::SPLIT_RATIO,
            pending_select: None,
            saved: TabState::default(),
            terms: Default::default(),
        }
    }

    /// The shown folder's path.
    pub fn path(&self) -> &Path {
        self.place.path()
    }

    /// The shown folder with its kind.
    pub fn place(&self) -> &Place {
        &self.place
    }

    /// Shows `path` from now on (its kind is parsed here).
    pub fn set_path(&mut self, path: PathBuf) {
        self.place = crate::archive::place(path);
    }

    /// The tab's title: the folder name, or the whole path for a root (`/`, `C:\`) and with the setting "Show the
    /// full path in tab titles"; a shell tab shows its shell's title.
    pub fn title(&self, cx: &App) -> Cow<'_, str> {
        match self.terms.active_session() {
            Some(session) if self.terms.shell_tab => Cow::Owned(session.read(cx).title()),
            _ if self.shows_full_path(cx) => self.path().to_string_lossy(),
            _ => place_title(self.path(), self.place.kind()),
        }
    }

    /// Whether [`Self::title`] is the folder's full path (virtual folders keep their names).
    pub fn shows_full_path(&self, cx: &App) -> bool {
        !self.terms.shell_tab
            && cx.try_global::<crate::shared::Shared>().is_some_and(|s| s.settings.tab_title_full_path)
            && !self.place.kind().is_virtual()
    }

    /// The title next to the full path (command palette): [`Self::title`] but the folder name where
    /// that is the path.
    pub fn short_title(&self, cx: &App) -> Cow<'_, str> {
        if self.shows_full_path(cx) { self.folder_title() } else { self.title(cx) }
    }

    /// The folder's display name (the title of a folder tab), without the shell's title.
    pub fn folder_title(&self) -> Cow<'_, str> {
        place_title(self.path(), self.place.kind())
    }

    /// Shows the jobs view instead of a folder.
    pub fn is_jobs(&self) -> bool {
        !self.terms.shell_tab && self.place.kind().is_jobs()
    }

    /// The line icon the tab shows instead of a folder icon (the jobs view, a saved search, a compare result).
    pub fn glyph(&self) -> Option<crate::ops::look::Icon> {
        if self.terms.shell_tab {
            None
        } else if self.is_jobs() {
            Some(crate::ops::look::Icon::Jobs)
        } else if *self.place.kind() == PlaceKind::Search {
            Some(crate::ops::look::Icon::Search)
        } else {
            self.place.kind().compare_job().map(|_| crate::ops::look::Icon::Compare)
        }
    }

    /// Whether the tab shows a folder or virtual folder (not a shell tab, not the jobs view).
    pub fn shows_folder(&self) -> bool {
        !self.terms.shell_tab && !self.is_jobs()
    }

    /// The folder files can be dropped, copied or moved into (`None`: a shell tab, the jobs view, or a folder that
    /// cannot take items, [`crate::drop::takes_items`]).
    pub fn drop_folder(&self) -> Option<PathBuf> {
        (self.shows_folder() && crate::drop::takes_items(self.path())).then(|| self.path().to_path_buf())
    }

    pub fn is_loading(&self, cx: &App) -> bool {
        self.list.as_ref().is_some_and(|l| l.read(cx).is_loading())
    }
}

/// Display name of a folder: its last component, or the path itself for roots.
pub fn folder_title(path: &Path) -> Cow<'_, str> {
    place_title(path, &PlaceKind::of(path, &filemar_platform::place_rules()))
}

/// [`folder_title`] of a path whose kind is known: virtual folders by their names.
fn place_title<'a>(path: &'a Path, kind: &PlaceKind) -> Cow<'a, str> {
    match kind {
        PlaceKind::ThisPc => return Cow::Borrowed(filemar_core::i18n::t("common.this_pc")),
        PlaceKind::Trash => {
            return Cow::Borrowed(filemar_core::i18n::t(filemar_platform::current().capabilities().trash_name));
        }
        PlaceKind::Jobs => return Cow::Borrowed(filemar_core::i18n::t("jobs.title")),
        PlaceKind::Tag | PlaceKind::Search => {
            if let Some(name) = kind.name_in(path) {
                return Cow::Borrowed(name);
            }
        }
        PlaceKind::Compare(id) => return Cow::Owned(filemar_core::tf!("compare.tab_title", id)),
        _ => {}
    }
    match path.file_name() {
        Some(name) => name.to_string_lossy(),
        None => path.to_string_lossy(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub color: Rgb,
    pub collapsed: bool,
    /// The tab the chip stood behind at the last [`Tabs::normalize`] (`None`: first after the pinned tabs) …
    pub after: Option<u64>,
    /// … and the index of the tab it stood before: where a group without tabs stays (a tab added to it opens there).
    pub at: usize,
}

impl Group {
    pub fn new(id: String, name: String, color: Rgb) -> Self {
        Self { id, name, color, collapsed: false, after: None, at: usize::MAX }
    }
}

impl From<TabGroup> for Group {
    fn from(g: TabGroup) -> Self {
        let at = g.at.unwrap_or(usize::MAX);
        Self { collapsed: g.collapsed, at, ..Group::new(g.id, g.name, g.color) }
    }
}

impl From<&Group> for TabGroup {
    fn from(g: &Group) -> Self {
        let (id, name) = (g.id.clone(), g.name.clone());
        Self { id, name, color: g.color, collapsed: g.collapsed, at: Some(g.at) }
    }
}

struct ClosedTab {
    state: TabState,
    index: usize,
    group: Option<TabGroup>,
}

pub struct Tabs {
    pub tabs: Vec<Tab>,
    pub groups: Vec<Group>,
    pub active: usize,
    closed: Vec<ClosedTab>,
    /// Layout, animation and drag state of the tab bar.
    pub bar: bar::BarState,
    /// The tabs changed (open, close, move, group): the session should be saved.
    pub changed: bool,
    /// Ask before closing many tabs at once (the setting, kept in sync by the window).
    pub confirm_close: bool,
    /// Where [`Tabs::open`] puts a tab without a given place (the setting, kept in sync by the window).
    pub new_tab_position: NewTabPosition,
}

impl Tabs {
    pub fn new(tabs: Vec<Tab>, groups: Vec<Group>, active: usize) -> Self {
        let bar = Default::default();
        let mut t = Self {
            tabs,
            groups,
            active,
            closed: Vec::new(),
            bar,
            changed: false,
            confirm_close: false,
            new_tab_position: NewTabPosition::default(),
        };
        if t.tabs.is_empty() {
            t.tabs.push(Tab::new(std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"))));
        }
        t.active = t.active.min(t.tabs.len() - 1);
        t.normalize();
        // The active tab is never hidden in a collapsed group.
        t.activate(t.active);
        t.changed = false;
        t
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

    pub fn group(&self, id: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn group_mut(&mut self, id: &str) -> Option<&mut Group> {
        self.groups.iter_mut().find(|g| g.id == id)
    }

    /// The group of tab `index`, if it has one.
    pub fn group_of(&self, index: usize) -> Option<&Group> {
        self.tabs.get(index).and_then(|t| t.group.as_deref()).and_then(|g| self.group(g))
    }

    /// Shows tab `index` (expanding its group if it is collapsed).
    pub fn activate(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if let Some(gid) = self.tabs[index].group.clone()
            && let Some(group) = self.group_mut(&gid)
            && group.collapsed
        {
            group.collapsed = false;
        }
        if self.active != index {
            self.active = index;
            self.changed = true;
        }
    }

    /// Opens a tab for `path` at `at` (default: where [`Tabs::new_tab_position`] says), in `group`, and optionally
    /// shows it. At the left or right end the tab stays out of `group`: a group stays in one piece.
    pub fn open(&mut self, path: PathBuf, at: Option<usize>, mut group: Option<String>, activate: bool) -> usize {
        let at = match (at, self.new_tab_position) {
            (Some(at), _) => at,
            (None, NewTabPosition::NextToCurrent) => self.active + 1,
            (None, NewTabPosition::Left) => {
                group = None;
                self.pinned_count()
            }
            (None, NewTabPosition::Right) => {
                group = None;
                self.tabs.len()
            }
        }
        .min(self.tabs.len());
        let mut tab = Tab::new(path);
        tab.group = group;
        let id = tab.id;
        self.tabs.insert(at, tab);
        if at <= self.active && self.tabs.len() > 1 && !activate {
            self.active += 1;
        }
        if activate {
            self.activate(at);
        }
        self.normalize();
        self.changed = true;
        self.position_of(id).unwrap_or(at)
    }

    pub fn position_of(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    /// Closes tab `index`; returns false if it was the last tab (the window should close instead).
    pub fn close(&mut self, index: usize) -> bool {
        if self.tabs.len() <= 1 || index >= self.tabs.len() {
            return false;
        }
        // Closing a half of a split view shows the other half.
        let partner = self.partner(index).filter(|_| index == self.active);
        let tab = self.tabs.remove(index);
        if let Some(p) = partner {
            self.active = if p > index { p - 1 } else { p };
        }
        let group = tab.group.as_deref().and_then(|g| self.group(g)).map(TabGroup::from);
        let state = session::tab_state(&tab);
        if self.closed.len() == MAX_CLOSED {
            self.closed.remove(0);
        }
        self.closed.push(ClosedTab { state, index, group });
        // Like the browsers: the tab to the right becomes active, or the left one at the end.
        if index < self.active || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        let active = self.active;
        self.activate(active);
        self.normalize();
        self.changed = true;
        true
    }

    /// Closes the tabs `ids` (the last tab of the window always stays).
    pub fn close_many(&mut self, ids: &[u64]) {
        for id in ids.iter().rev() {
            if let Some(i) = self.position_of(*id) {
                self.close(i);
            }
        }
    }

    pub fn can_reopen(&self) -> bool {
        !self.closed.is_empty()
    }

    /// Reopens the most recently closed tab where it was, in its group (recreated if it is gone).
    pub fn reopen_closed(&mut self) {
        let Some(closed) = self.closed.pop() else { return };
        let mut tab = session::tab_from_state(closed.state);
        if let Some(group) = closed.group
            && self.group(&group.id).is_none()
        {
            self.groups.push(group.into());
        }
        tab.group = tab.group.filter(|g| self.group(g).is_some());
        let at = closed.index.min(self.tabs.len());
        self.tabs.insert(at, tab);
        self.activate(at);
        self.normalize();
        self.changed = true;
    }

    /// Moves the tabs `ids` (in this order) to index `to` of the remaining tabs.
    pub fn move_tabs(&mut self, ids: &[u64], to: usize) {
        let active_id = self.tabs[self.active].id;
        let mut moved = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(i) = self.position_of(*id) {
                moved.push(self.tabs.remove(i));
            }
        }
        let to = to.min(self.tabs.len());
        self.tabs.splice(to..to, moved);
        // Pinned tabs always stand first.
        if self.tabs.iter().skip_while(|t| t.pinned).any(|t| t.pinned) {
            self.tabs.sort_by_key(|t| !t.pinned);
        }
        self.active = self.position_of(active_id).unwrap_or(0);
        self.changed = true;
    }

    /// Removes the tabs `ids` (moving to another window); returns them in order.
    pub fn take_tabs(&mut self, ids: &[u64]) -> Vec<Tab> {
        let active_id = self.tabs[self.active].id;
        let mut taken = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(i) = self.position_of(*id) {
                taken.push(self.tabs.remove(i));
            }
        }
        match self.position_of(active_id) {
            Some(i) => self.active = i,
            None => self.active = self.active.min(self.tabs.len().saturating_sub(1)),
        }
        self.normalize();
        self.changed = true;
        taken
    }

    /// Pins or unpins tab `index` (a pinned tab leaves its group and moves to the pinned tabs at the left).
    pub fn set_pinned(&mut self, index: usize, pinned: bool) {
        let Some(tab) = self.tabs.get_mut(index) else { return };
        if tab.pinned == pinned {
            return;
        }
        tab.pinned = pinned;
        if pinned {
            tab.group = None;
        }
        let active_id = self.tabs[self.active].id;
        // Pinning puts the tab at the end of the pinned tabs, unpinning right behind them.
        let tab = self.tabs.remove(index);
        let at = self.tabs.iter().take_while(|t| t.pinned).count();
        self.tabs.insert(at, tab);
        self.active = self.position_of(active_id).unwrap_or(0);
        self.normalize();
        self.changed = true;
    }

    /// Number of pinned tabs (they stand first).
    pub fn pinned_count(&self) -> usize {
        self.tabs.iter().take_while(|t| t.pinned).count()
    }

    /// Keeps pinned tabs first and group members together (members are moved behind the first member) and records
    /// where every group's chip stands. Groups without tabs stay.
    pub fn normalize(&mut self) {
        let active_id = self.tabs.get(self.active).map(|t| t.id);
        for tab in &mut self.tabs {
            if tab.pinned {
                tab.group = None;
            }
        }
        // Stable: pinned tabs keep their order, so do the others.
        if self.tabs.iter().skip_while(|t| t.pinned).any(|t| t.pinned) {
            self.tabs.sort_by_key(|t| !t.pinned);
        }
        let mut i = 0;
        while i < self.tabs.len() {
            let Some(gid) = self.tabs[i].group.clone() else {
                i += 1;
                continue;
            };
            let mut end = i + 1;
            while end < self.tabs.len() && self.tabs[end].group.as_deref() == Some(gid.as_str()) {
                end += 1;
            }
            // Pull later members of the same group to the end of this run.
            let mut j = end;
            while j < self.tabs.len() {
                if self.tabs[j].group.as_deref() == Some(gid.as_str()) {
                    let tab = self.tabs.remove(j);
                    self.tabs.insert(end, tab);
                    end += 1;
                }
                j += 1;
            }
            i = end;
        }
        for tab in &mut self.tabs {
            if tab.group.as_deref().is_some_and(|g| !self.groups.iter().any(|x| x.id == g)) {
                tab.group = None;
            }
        }
        self.normalize_splits();
        if let Some(id) = active_id {
            self.active = self.position_of(id).unwrap_or(0);
        }
        self.place_groups();
    }
}
