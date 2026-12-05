//! One tab: its folder, its back/forward history, its shells, the saved state this port does not model yet and what
//! it shows once it was shown ([`TabContent`]). Its group and pin are the strip's order data: read here, written only
//! inside `tabs`. Which split view a tab is in is not the tab's: `SplitViews` knows it by tab id.

use super::content::TabContent;
use crate::app_state::settings_store::SettingsStore;
use crate::terminal::TermSessionId;
use crate::terminal::tab::TabTerminals;
use filemar_core::navigation::History;
use filemar_core::session::GroupId;
use filemar_core::session::TabState;
use filemar_fs::path::{PlaceKind, PlaceText};
use gpui::App;
use std::borrow::Cow;
use std::path::{Path, PathBuf};

/// Whether a tab is pinned: first in the bar, icon only, never in a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PinState {
    Pinned,
    Unpinned,
}

impl PinState {
    /// The state "Pin tab" or "Unpin tab" switches to.
    pub(crate) fn toggled(self) -> PinState {
        match self {
            PinState::Pinned => PinState::Unpinned,
            PinState::Unpinned => PinState::Pinned,
        }
    }

    /// The state the session stores as the bool `pinned`.
    pub(super) fn of(pinned: bool) -> PinState {
        if pinned { PinState::Pinned } else { PinState::Unpinned }
    }
}

filemar_fs::serial_type!(
    /// A tab's id, unique in the process (so animations keyed by it survive moving tabs between windows). Commands
    /// address tabs by it, so a menu opened before another tab closed still acts on the tab it was opened for.
    pub(crate) TabId
);

/// Sent between processes as its number (tabs dropped on another process' window name their ids).
impl serde::Serialize for TabId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for TabId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<TabId, D::Error> {
        filemar_fs::ids::Serial::deserialize(deserializer).map(TabId)
    }
}

/// The tabs a change of a window's tabs is about.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TabScope<'a> {
    All,
    Only(&'a [TabId]),
}

impl TabScope<'_> {
    pub(crate) fn has(self, id: TabId) -> bool {
        match self {
            TabScope::All => true,
            TabScope::Only(ids) => ids.contains(&id),
        }
    }
}

pub(crate) struct Tab {
    id: TabId,
    /// The shown place, set only through [`Self::set_path`], so the path and its kind stay in step.
    place: PlaceText,
    history: History,
    group: Option<GroupId>,
    pin: PinState,
    content: TabContent,
    /// Embedded shells of the tab (`terminal::tab`).
    terms: TabTerminals,
    /// The rest of the saved state this port does not model yet (sort, terminals): kept as it was, so a session
    /// survives a round trip unchanged.
    saved: TabState,
    /// Its running shells while it moves between windows, one id for each of the first saved terminals: parked by
    /// the window it leaves, taken over by the window that receives it.
    parked: Vec<TermSessionId>,
}

impl Tab {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self::restored(path, History::default(), None, PinState::Unpinned, TabState::default())
    }

    /// A tab from saved parts (a new id; its folder is read when it is first shown).
    pub(super) fn restored(
        path: PathBuf,
        history: History,
        group: Option<GroupId>,
        pin: PinState,
        saved: TabState,
    ) -> Self {
        Self {
            id: TabId::new(),
            place: crate::archive::place(path),
            history,
            group,
            pin,
            content: TabContent::default(),
            terms: TabTerminals::default(),
            saved,
            parked: Vec::new(),
        }
    }

    pub(crate) fn id(&self) -> TabId {
        self.id
    }

    /// The shown folder's path.
    pub(crate) fn path(&self) -> &Path {
        self.place.path()
    }

    /// The shown folder with its kind.
    pub(crate) fn place(&self) -> &PlaceText {
        &self.place
    }

    /// Shows `path` from now on (its kind is parsed here).
    pub(crate) fn set_path(&mut self, path: PathBuf) {
        self.place = crate::archive::place(path);
    }

    pub(crate) fn history(&self) -> &History {
        &self.history
    }

    pub(crate) fn history_mut(&mut self) -> &mut History {
        &mut self.history
    }

    /// The id of the tab's group.
    pub(crate) fn group(&self) -> Option<&GroupId> {
        self.group.as_ref()
    }

    pub(super) fn set_group(&mut self, group: Option<GroupId>) {
        self.group = group;
    }

    pub(crate) fn pin(&self) -> PinState {
        self.pin
    }

    pub(crate) fn pinned(&self) -> bool {
        self.pin == PinState::Pinned
    }

    pub(super) fn set_pin(&mut self, pin: PinState) {
        self.pin = pin;
    }

    pub(crate) fn content(&self) -> &TabContent {
        &self.content
    }

    pub(crate) fn content_mut(&mut self) -> &mut TabContent {
        &mut self.content
    }

    pub(crate) fn terms(&self) -> &TabTerminals {
        &self.terms
    }

    pub(crate) fn terms_mut(&mut self) -> &mut TabTerminals {
        &mut self.terms
    }

    pub(crate) fn saved(&self) -> &TabState {
        &self.saved
    }

    pub(crate) fn saved_mut(&mut self) -> &mut TabState {
        &mut self.saved
    }

    pub(crate) fn parked(&self) -> &[TermSessionId] {
        &self.parked
    }

    pub(crate) fn set_parked(&mut self, parked: Vec<TermSessionId>) {
        self.parked = parked;
    }

    /// The parked shells, which the tab gives up.
    pub(crate) fn take_parked(&mut self) -> Vec<TermSessionId> {
        std::mem::take(&mut self.parked)
    }

    /// The tab's title: the folder name, or the whole path for a root (`/`, `C:\`) and with the setting "Show the
    /// full path in tab titles"; a shell tab shows its shell's title.
    pub(crate) fn title(&self, cx: &App) -> Cow<'_, str> {
        match self.terms.active_session() {
            Some(session) if self.terms.shell_tab() => Cow::Owned(session.read(cx).shell().title()),
            _ if self.shows_full_path(cx) => self.path().to_string_lossy(),
            _ => self.folder_title(cx),
        }
    }

    /// Whether [`Self::title`] is the folder's full path (virtual folders keep their names).
    pub(crate) fn shows_full_path(&self, cx: &App) -> bool {
        !self.terms.shell_tab()
            && SettingsStore::try_read(cx).is_some_and(|s| s.windows.tab_title_full_path)
            && !self.place.kind().is_virtual()
    }

    /// The title next to the full path (command palette): [`Self::title`] but the folder name where
    /// that is the path.
    pub(crate) fn short_title(&self, cx: &App) -> Cow<'_, str> {
        if self.shows_full_path(cx) { self.folder_title(cx) } else { self.title(cx) }
    }

    /// The folder's display name (the title of a folder tab), without the shell's title.
    pub(crate) fn folder_title(&self, cx: &App) -> Cow<'_, str> {
        let saved = SettingsStore::try_read(cx).map_or(&[][..], |s| &s.search.saved_searches);
        match self.place.place() {
            Some(place) => filemar_ui_base::format::place_title(place, saved),
            // A text that names no place, by its own last name.
            None => filemar_ui_base::format::path_title(self.path()),
        }
    }

    /// Shows the jobs view instead of a folder.
    pub(crate) fn is_jobs(&self) -> bool {
        !self.terms.shell_tab() && self.place.kind().is_jobs()
    }

    /// The line icon the tab shows instead of a folder icon (the jobs view, a saved search, a compare result).
    pub(crate) fn glyph(&self) -> Option<crate::ops::look::Icon> {
        if self.terms.shell_tab() {
            None
        } else if self.is_jobs() {
            Some(crate::ops::look::Icon::Jobs)
        } else if self.place.kind() == PlaceKind::Search {
            Some(crate::ops::look::Icon::Search)
        } else {
            self.place.kind().compare_job().map(|_| crate::ops::look::Icon::Compare)
        }
    }

    /// Whether the tab shows a folder or virtual folder (not a shell tab, not the jobs view).
    pub(crate) fn shows_folder(&self) -> bool {
        !self.terms.shell_tab() && !self.is_jobs()
    }

    /// The folder files can be dropped, copied or moved into (`None`: a shell tab, the jobs view, or a folder that
    /// cannot take items, [`crate::archive::takes_items`]).
    pub(crate) fn drop_folder(&self) -> Option<PathBuf> {
        (self.shows_folder() && crate::archive::takes_items(self.path())).then(|| self.path().to_path_buf())
    }

    pub(crate) fn is_loading(&self, cx: &App) -> bool {
        self.content.list().is_some_and(|l| l.read(cx).is_loading())
    }
}
