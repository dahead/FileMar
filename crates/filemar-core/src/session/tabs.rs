//! A window's tabs as the session keeps them: the strip of tabs with their groups and the active one, each tab's
//! place, content, terminal pane and split view. Written to the file as the flat records of the `record` module.

use crate::folder_colors::Rgb;
use crate::kinds::TerminalPlacement;
use crate::navigation::History;
use filemar_fs::path::{LocalPath, Place};
use serde::{Deserialize, Serialize};

use super::ids::GroupId;

/// The tabs of a window or of a saved tab session, with their groups and the active tab.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TabStrip {
    #[serde(with = "super::record::tab_list")]
    pub tabs: Vec<TabState>,
    pub groups: Vec<TabGroup>,
    /// The active tab's index; a file may name one past the end, so it is clamped where it is used.
    #[serde(rename = "active_tab")]
    pub active: usize,
}

impl TabStrip {
    /// One tab, active.
    pub fn single(tab: TabState) -> TabStrip {
        TabStrip { tabs: vec![tab], ..TabStrip::default() }
    }

    /// The active tab's index within `tabs` (0 for no tabs).
    pub fn active_index(&self) -> usize {
        self.active.min(self.tabs.len().saturating_sub(1))
    }

    /// Adds `tab` at the end and makes it the active one.
    pub fn push_active(&mut self, tab: TabState) {
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
    }

    /// Copy for opening: every group gets a fresh id (opening twice never merges groups), tabs without a place are
    /// dropped and the active tab is clamped.
    pub fn instantiate(&self) -> TabStrip {
        let mut groups = self.groups.clone();
        let ids: Vec<(GroupId, GroupId)> = groups
            .iter_mut()
            .map(|g| {
                let fresh = GroupId::new();
                (std::mem::replace(&mut g.id, fresh), fresh)
            })
            .collect();
        let renew = |old: GroupId| ids.iter().find(|(o, _)| *o == old).map(|&(_, n)| n);
        let tabs: Vec<TabState> = (self.tabs.iter().filter(|t| t.place.is_some()))
            .map(|t| TabState { group_id: t.group_id.and_then(renew), ..t.clone() })
            .collect();
        let active = self.active.min(tabs.len().saturating_sub(1));
        TabStrip { tabs, groups, active }
    }
}

/// A tab as saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabState {
    /// The place the tab shows; `None` when the file names none (empty, or a saved search stored by its name). A
    /// shells-only tab shows it once its last shell is gone and the tab cannot close.
    pub place: Option<Place>,
    pub content: TabContent,
    pub group_id: Option<GroupId>,
    /// Pinned tabs stand first, show only their icon and are never in a group.
    pub pinned: bool,
    pub history: History,
    pub terminals: TerminalPane,
    /// `Some`: a split view whose left half this tab is, the next tab its right half, with the left half's share.
    pub split: Option<SplitRatio>,
    /// How the tab looks while it browses (`None`: the defaults); a folder with a saved look shows that instead.
    pub look: Option<crate::folder_view::Look>,
}

impl TabState {
    /// A tab showing `place`, with nothing else saved.
    pub fn at(place: Place) -> TabState {
        TabState { place: Some(place), ..TabState::default() }
    }
}

/// What a tab shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabContent {
    /// The file list of its place (with its terminal pane, if any); `recursive` is kept as the file has it.
    Folder { recursive: bool },
    /// Its shells only, no file list.
    ShellsOnly,
}

impl Default for TabContent {
    fn default() -> Self {
        TabContent::Folder { recursive: false }
    }
}

impl TabContent {
    pub fn is_shells_only(self) -> bool {
        match self {
            TabContent::Folder { .. } => false,
            TabContent::ShellsOnly => true,
        }
    }
}

/// A tab's terminals: their shells, the active one, and where and how large the pane is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerminalPane {
    pub terminals: Vec<TerminalState>,
    /// The active terminal's index; clamped where it is used.
    pub active: usize,
    pub dock: TerminalDock,
}

/// Where a tab's terminal pane stands beside its file list, how large it is and whether it is hidden; a shells-only
/// tab keeps it for when it shows its folder again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerminalDock {
    pub placement: TerminalPlacement,
    pub share: PaneShare,
    /// Hidden (the shells keep running); a shells-only tab shows them anyway.
    pub hidden: bool,
}

impl Default for TerminalDock {
    fn default() -> Self {
        TerminalDock { placement: TerminalPlacement::Below, share: PaneShare::default(), hidden: false }
    }
}

/// Share of a tab's area its docked terminal pane takes, between [`PaneShare::MIN`] and `1 - MIN`; the file holds
/// the plain number. The default (also for a value that is no number) is 0.4.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "f32", into = "f32")]
pub struct PaneShare(f32);

impl PaneShare {
    /// The smallest share either the pane or the list gets.
    pub const MIN: f32 = 0.1;

    pub fn new(share: f32) -> Self {
        if share.is_nan() { Self::default() } else { PaneShare(share.clamp(Self::MIN, 1.0 - Self::MIN)) }
    }

    pub fn get(self) -> f32 {
        self.0
    }
}

impl Default for PaneShare {
    fn default() -> Self {
        PaneShare(0.4)
    }
}

impl From<f32> for PaneShare {
    fn from(share: f32) -> Self {
        Self::new(share)
    }
}

impl From<PaneShare> for f32 {
    fn from(share: PaneShare) -> Self {
        share.0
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
