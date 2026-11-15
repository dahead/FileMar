//! Totals of the selection for the status bar and the command states, counted once per change (selection, shown
//! items) instead of on every question: with everything selected in a 100,000 item folder each count walked the
//! whole view.

use super::FileList;
use std::cell::Cell;

/// What the selection holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelectionSummary {
    pub files: usize,
    pub folders: usize,
    /// Selected files that can be extracted.
    pub archives: usize,
    /// Total size of the selected files.
    pub bytes: u64,
    /// Selected entries of a virtual file system with nothing on the disk behind them: commands that touch the
    /// disk are off while there are any.
    pub virtual_entries: usize,
    /// The `CAN_*` flags that the types of all those entries share: what can be done with every one of them.
    pub node_caps: u32,
    /// Those entries that can be copied out of their root: containers, and nodes whose contents can be read.
    pub nodes_out: usize,
    /// Those entries that are files to filemar (`ROLE_FILE`) whose contents can be read: other programs open them.
    pub node_files: usize,
    /// Selected nodes of a plugin's level that stand for real files (a value of a path field).
    pub file_nodes: usize,
    /// The `CAN_*` flags that the types of all those nodes share: what filemar may do with their files.
    pub file_caps: u32,
}

/// The versions a total was counted for: listing, shown items, selection.
type Key = (u64, u64, u64);

/// The last totals and what they were counted for.
#[derive(Default)]
pub(super) struct Summaries {
    selection: Cell<Option<(Key, SelectionSummary)>>,
}

impl FileList {
    /// Files, folders, archives and the size of the files in the selection.
    pub fn selection_summary(&self) -> SelectionSummary {
        let key = (self.load_generation, self.view_version, self.sel.version);
        if let Some((k, s)) = self.summaries.selection.get()
            && k == key
        {
            return s;
        }
        let mut s = SelectionSummary { node_caps: u32::MAX, file_caps: u32::MAX, ..SelectionSummary::default() };
        let level = self.in_vfs_level();
        for i in self.sel.in_order(&self.view) {
            let it = self.listing.item(i as usize);
            if self.is_virtual_entry(i as usize) {
                s.virtual_entries += 1;
                let caps = self.level.capabilities(i as usize);
                s.node_caps &= caps;
                let readable = caps & filemar_plugin_api::abi::CAN_READ != 0;
                if it.is_dir() || readable {
                    s.nodes_out += 1;
                }
                if readable && self.level.role(i as usize) == filemar_plugin_api::abi::ROLE_FILE {
                    s.node_files += 1;
                }
                if it.is_dir() {
                    s.folders += 1;
                } else {
                    s.files += 1;
                    s.bytes += it.size;
                }
                continue;
            }
            if level && self.real_path(i as usize).is_some() {
                s.file_nodes += 1;
                s.file_caps &= self.level.capabilities(i as usize);
            }
            if it.is_dir() {
                s.folders += 1;
            } else {
                s.files += 1;
                s.bytes += it.size;
                if crate::archive::is_extractable(self.listing.name(i as usize)) {
                    s.archives += 1;
                }
            }
        }
        if s.virtual_entries == 0 {
            s.node_caps = 0;
        }
        if s.file_nodes == 0 {
            s.file_caps = 0;
        }
        self.summaries.selection.set(Some((key, s)));
        s
    }

    /// Whether filemar may change the selected items on the disk by the operation of `capability` (`CAN_DELETE`:
    /// Delete, `CAN_RENAME`: Rename, `CAN_MOVE`: Cut): in a folder unless it is read-only; in a plugin's level when
    /// every one is a node that stands for a real file and its type has the capability.
    pub fn may_change_selected(&self, capability: u32) -> bool {
        let s = self.selection_summary();
        let selected = s.files + s.folders;
        match self.in_vfs_level() {
            true => selected > 0 && s.file_nodes == selected && s.file_caps & capability != 0,
            false => selected > 0 && !self.is_read_only(),
        }
    }
}

/// The capability of a node's type that lets filemar run `cmd` on the real file the node stands for: Rename,
/// Cut (a move) or a Delete.
pub fn change_capability(cmd: crate::commands::Cmd) -> u32 {
    use crate::commands::Cmd;
    use filemar_plugin_api::abi::{CAN_DELETE, CAN_MOVE, CAN_RENAME};
    match cmd {
        Cmd::Rename | Cmd::RenameMultiple => CAN_RENAME,
        Cmd::Cut => CAN_MOVE,
        _ => CAN_DELETE,
    }
}
