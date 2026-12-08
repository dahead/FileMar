//! The stored form of a tab: one flat record per tab, as the session file has always held it. A split view is
//! written as its left half marked `split`; both halves carry the view's share, so the list of tabs is converted as
//! a whole ([`tab_list`]).

use super::ids::GroupId;
use super::tabs::{PaneShare, SplitRatio, TabContent, TabState, TerminalDock, TerminalPane, TerminalState};
use crate::kinds::TerminalPlacement;
use crate::navigation::History;
use filemar_fs::path::Place;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct TabRecord {
    #[serde(rename = "path", with = "crate::store::text::optional")]
    place: Option<Place>,
    group_id: Option<GroupId>,
    pinned: bool,
    recursive: bool,
    history: History,
    shell_tab: bool,
    terminals: Vec<TerminalState>,
    active_terminal: usize,
    #[serde(rename = "terminals_below", with = "crate::kinds::below_flag")]
    terminal_placement: TerminalPlacement,
    terminal_ratio: PaneShare,
    terminals_hidden: bool,
    split: bool,
    split_ratio: SplitRatio,
    #[serde(skip_serializing_if = "Option::is_none")]
    look: Option<crate::folder_view::Look>,
}

impl Default for TabRecord {
    fn default() -> Self {
        TabRecord::of(TabState::default(), None)
    }
}

impl TabRecord {
    /// The record of `tab`; `left` is the share of the split view whose right half it is.
    fn of(tab: TabState, left: Option<SplitRatio>) -> TabRecord {
        let (shell_tab, recursive) = match tab.content {
            TabContent::Folder { recursive } => (false, recursive),
            TabContent::ShellsOnly => (true, false),
        };
        let TerminalPane { terminals, active, dock: TerminalDock { placement, share, hidden } } = tab.terminals;
        TabRecord {
            place: tab.place,
            group_id: tab.group_id,
            pinned: tab.pinned,
            recursive,
            history: tab.history,
            shell_tab,
            terminals,
            active_terminal: active,
            terminal_placement: placement,
            terminal_ratio: share,
            terminals_hidden: hidden,
            split: tab.split.is_some(),
            split_ratio: tab.split.or(left).unwrap_or_default(),
            look: tab.look,
        }
    }

    fn into_tab(self) -> TabState {
        TabState {
            place: self.place,
            content: if self.shell_tab {
                TabContent::ShellsOnly
            } else {
                TabContent::Folder { recursive: self.recursive }
            },
            group_id: self.group_id,
            pinned: self.pinned,
            history: self.history,
            terminals: TerminalPane {
                terminals: self.terminals,
                active: self.active_terminal,
                dock: TerminalDock {
                    placement: self.terminal_placement,
                    share: self.terminal_ratio,
                    hidden: self.terminals_hidden,
                },
            },
            split: self.split.then_some(self.split_ratio),
            look: self.look,
        }
    }
}

/// A list of tabs in its stored form (`#[serde(with = …)]`), for the session and for tabs sent to another process.
pub mod tab_list {
    use super::{TabRecord, TabState};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(tabs: &[TabState], s: S) -> Result<S::Ok, S::Error> {
        let mut left = None;
        let records: Vec<TabRecord> = (tabs.iter().cloned())
            .map(|tab| {
                let split = tab.split;
                let record = TabRecord::of(tab, left);
                left = split;
                record
            })
            .collect();
        records.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<TabState>, D::Error> {
        Ok(Vec::<TabRecord>::deserialize(d)?.into_iter().map(TabRecord::into_tab).collect())
    }
}
