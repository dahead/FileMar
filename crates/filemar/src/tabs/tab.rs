//! One tab: its folder, its back/forward history, its look, its shells (with the terminal pane it was saved with)
//! and what it shows once it was shown ([`TabContent`]). Its group and pin are the strip's order data: read here, written only
//! inside `tabs`. Which split view a tab is in is not the tab's: `SplitViews` knows it by tab id.

use super::content::TabContent;
use super::kind::TabKind;
use crate::app_state::settings_store::SettingsStore;
use crate::terminal::TermSessionId;
use crate::terminal::tab::TabTerminals;
use filemar_core::folder_view::Look;
use filemar_core::navigation::History;
use filemar_core::session::GroupId;
use filemar_core::session::{self, TerminalPane};
use filemar_fs::path::Place;
use filemar_ui_base::page_turn::PageFade;
use filemar_ui_base::place_label::PlaceLabel as _;
use gpui::App;
use std::borrow::Cow;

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

/// What a tab keeps of its saved state besides its place, history, group and pin.
#[derive(Clone, Debug, Default)]
pub(crate) struct SavedParts {
    pub(crate) look: Option<Look>,
    pub(crate) shows: session::TabContent,
    pub(crate) pane: TerminalPane,
}

pub(crate) struct Tab {
    id: TabId,
    /// The shown place.
    place: Place,
    history: History,
    group: Option<GroupId>,
    pin: PinState,
    content: TabContent,
    /// Embedded shells of the tab (`terminal::tab`).
    terms: TabTerminals,
    /// How its list looks while it browses (`None`: the defaults); written by the list, read when the list is made.
    look: Option<Look>,
    /// What the session has the tab show: the shells-only mark and the `recursive` flag kept as the file has them.
    shows: session::TabContent,
    /// The terminal pane as last saved: the shells start from it when the window starts or the tab arrives, and it
    /// is rewritten when the shells are parked; the live pane is `terms`.
    pane: TerminalPane,
    /// Its running shells while it moves between windows, one id for each of the first saved terminals: parked by
    /// the window it leaves, taken over by the window that receives it.
    parked: Vec<TermSessionId>,
}

impl Tab {
    pub(crate) fn new(place: Place) -> Self {
        Self::restored(place, History::default(), None, PinState::Unpinned, SavedParts::default())
    }

    /// A tab from saved parts (a new id; its folder is read when it is first shown).
    pub(super) fn restored(
        place: Place,
        history: History,
        group: Option<GroupId>,
        pin: PinState,
        saved: SavedParts,
    ) -> Self {
        let SavedParts { look, shows, pane } = saved;
        Self {
            id: TabId::new(),
            place,
            history,
            group,
            pin,
            content: TabContent::default(),
            terms: TabTerminals::default(),
            look,
            shows,
            pane,
            parked: Vec::new(),
        }
    }

    pub(crate) fn id(&self) -> TabId {
        self.id
    }

    /// The shown place.
    pub(crate) fn place(&self) -> &Place {
        &self.place
    }

    /// Shows `place` from now on.
    pub(crate) fn set_place(&mut self, place: Place) {
        self.place = place;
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

    pub(crate) fn look(&self) -> Option<&Look> {
        self.look.as_ref()
    }

    pub(crate) fn set_look(&mut self, look: Option<Look>) {
        self.look = look;
    }

    /// What the tab shows as the session keeps it: its shells only when its live shells say so.
    pub(crate) fn shows(&self) -> session::TabContent {
        self.terms.shows(self.shows)
    }

    /// Whether the session had the tab show its shells only (before they started).
    pub(crate) fn saved_shells_only(&self) -> bool {
        self.shows.is_shells_only()
    }

    /// The terminal pane as last saved or parked (see [`Self::park_shells`]).
    pub(crate) fn saved_pane(&self) -> &TerminalPane {
        &self.pane
    }

    /// Its parts as the session keeps them: the terminal pane from the live shells when `cx` is given, else as last
    /// saved or parked.
    pub(crate) fn saved_parts(&self, cx: Option<&App>) -> SavedParts {
        let pane = cx.map_or_else(|| self.pane.clone(), |cx| self.terms.pane(cx));
        SavedParts { look: self.look.clone(), shows: self.shows(), pane }
    }

    /// Its running shells leave the tab and are parked, so the window receiving the tab takes them over; the pane
    /// they were in is kept as the tab's saved pane.
    pub(crate) fn park_shells(&mut self, cx: &mut App) {
        self.shows = self.shows();
        self.pane = self.terms.pane(cx);
        self.parked = self.terms.park(cx);
    }

    pub(crate) fn parked(&self) -> &[TermSessionId] {
        &self.parked
    }

    pub(super) fn set_parked(&mut self, parked: Vec<TermSessionId>) {
        self.parked = parked;
    }

    /// The parked shells, which the tab gives up.
    pub(crate) fn take_parked(&mut self) -> Vec<TermSessionId> {
        std::mem::take(&mut self.parked)
    }

    /// What the tab is: a shell tab while its shells are the whole tab, the jobs view while it shows `::Jobs`, else a
    /// folder tab.
    pub(crate) fn kind(&self) -> TabKind {
        if self.terms.shell_tab() {
            TabKind::Shells
        } else if self.place == Place::Jobs {
            TabKind::Jobs
        } else {
            TabKind::Folder
        }
    }

    /// The tab's title: the folder name, or the whole path for a root (`/`, `C:\`) and with the setting "Show the
    /// full path in tab titles"; a shell tab shows its shell's title.
    pub(crate) fn title(&self, cx: &App) -> Cow<'_, str> {
        match (self.kind(), self.terms.active_session()) {
            (TabKind::Shells, Some(session)) => Cow::Owned(session.read(cx).shell().title()),
            _ if self.shows_full_path(cx) => self.place.address(&[]),
            _ => self.folder_title(cx),
        }
    }

    /// How visible the texts around the tab's list that change with its page are; all there without a list.
    pub(crate) fn page_fade(&self, cx: &App) -> PageFade {
        self.content().list().map_or(PageFade::Still, |list| list.read(cx).page_fade())
    }

    /// Whether [`Self::title`] is the folder's full path (virtual folders keep their names).
    pub(crate) fn shows_full_path(&self, cx: &App) -> bool {
        self.kind().shows_place()
            && SettingsStore::try_read(cx).is_some_and(|s| s.windows.tab_title_full_path)
            && !self.place.is_virtual()
    }

    /// The title next to the full path (command palette): [`Self::title`] but the folder name where
    /// that is the path.
    pub(crate) fn short_title(&self, cx: &App) -> Cow<'_, str> {
        if self.shows_full_path(cx) { self.folder_title(cx) } else { self.title(cx) }
    }

    /// The folder's display name (the title of a folder tab), without the shell's title.
    pub(crate) fn folder_title(&self, cx: &App) -> Cow<'_, str> {
        let saved = SettingsStore::try_read(cx).map_or(&[][..], |s| &s.search.saved_searches);
        self.place.label(saved)
    }

    /// The line icon the tab shows instead of a folder icon (the jobs view, a saved search, a compare result).
    pub(crate) fn glyph(&self) -> Option<crate::ops::look::Icon> {
        match self.kind() {
            TabKind::Folder | TabKind::Jobs => crate::ops::look::Icon::of_place(&self.place),
            TabKind::Shells => None,
        }
    }

    /// The comparison whose result the tab shows.
    pub(crate) fn compare_job(&self) -> Option<filemar_fs::transfer::JobId> {
        match self.place {
            Place::Compare(id) => Some(id),
            _ => None,
        }
    }

    /// The folder files can be dropped, copied or moved into (`None`: a shell tab, the jobs view, or a place that
    /// cannot take items).
    pub(crate) fn drop_folder(&self) -> Option<&Place> {
        (self.kind().shows_list() && self.place.takes_items()).then_some(&self.place)
    }

    pub(crate) fn is_loading(&self, cx: &App) -> bool {
        self.content.list().is_some_and(|l| l.read(cx).is_loading())
    }

    /// Its folder has just begun to load, too short to show it.
    pub(crate) fn just_began_loading(&self, cx: &App) -> bool {
        self.content.list().is_some_and(|l| l.read(cx).just_began_loading())
    }
}
