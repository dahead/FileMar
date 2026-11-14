//! The list's state for plugins' queries (API 0.5): the shown items with their real paths and group names, the
//! selection and the focused item. Window, tab and pane are the caller's (`app/plugin_targets.rs`).

use super::FileList;
use crate::icons::Icons;
use filemar_plugin_api::abi::EVENT_PATHS_MAX;
use filemar_plugin_host::client::{Item, ListInfo, NodeList, NodeListInfo, SelectionInfo};
use std::path::PathBuf;

/// What one reply or event to the plugins may carry of names, paths and group names: a message between the
/// processes holds 96 MB, and building more on the UI thread takes too long.
pub const MAX_REPLY_TEXT: usize = 32 << 20;
/// Counted for every item or path besides its text (sizes, times, flags, lengths).
const PER_ENTRY: usize = 48;

/// A list or a selection is larger than [`MAX_REPLY_TEXT`].
#[derive(Debug, PartialEq, Eq)]
pub struct TooLarge;

/// What is left of [`MAX_REPLY_TEXT`] for one reply or event.
pub struct Budget(usize);

impl Default for Budget {
    fn default() -> Budget {
        Budget(MAX_REPLY_TEXT)
    }
}

impl Budget {
    #[cfg(test)]
    pub fn of(bytes: usize) -> Budget {
        Budget(bytes)
    }

    /// Takes one entry with `text` bytes of text.
    fn spend(&mut self, text: usize) -> Result<(), TooLarge> {
        self.0 = self.0.checked_sub(text + PER_ENTRY).ok_or(TooLarge)?;
        Ok(())
    }

    /// Takes one path.
    fn path(&mut self, path: String) -> Result<String, TooLarge> {
        self.spend(path.len())?;
        Ok(path)
    }
}

/// A path as text, without copying it twice when it is valid UTF-8.
pub fn path_text(path: PathBuf) -> String {
    path.into_os_string().into_string().unwrap_or_else(|s| s.to_string_lossy().into_owned())
}

impl FileList {
    /// The shown items in view order, the selection as indexes into them and the focused item. `icons` names
    /// the file types of "Group by type" (without it, or while a name is not known yet, the extension does).
    /// Stops as soon as the items exceed `budget`.
    pub fn plugin_list_info(&self, icons: Option<&Icons>, budget: &mut Budget) -> Result<ListInfo, TooLarge> {
        use filemar_core::listing::{ATTR_HIDDEN, ATTR_READONLY, ATTR_SYSTEM};
        use filemar_plugin_api::abi::{ITEM_DIRECTORY, ITEM_HIDDEN, ITEM_LINK, ITEM_READONLY, ITEM_SYSTEM};
        let groups = self.group_names(icons);
        let heads = self.group_heads();
        let (mut group, mut items) = (0, Vec::with_capacity(self.view.len()));
        let (mut selected, mut focused) = (Vec::new(), None);
        for (row, &i) in self.view.iter().enumerate() {
            while heads.get(group + 1).is_some_and(|h| h.first_row as usize <= row) {
                group += 1;
            }
            let it = self.listing.item(i as usize);
            let flag = |on: bool, f: u32| if on { f } else { 0 };
            let flags = flag(it.is_dir(), ITEM_DIRECTORY)
                | flag(it.is_link(), ITEM_LINK)
                | flag(it.attrs & ATTR_HIDDEN != 0, ITEM_HIDDEN)
                | flag(it.attrs & ATTR_READONLY != 0, ITEM_READONLY)
                | flag(it.attrs & ATTR_SYSTEM != 0, ITEM_SYSTEM);
            let (name, group) = (self.listing.name(i as usize), groups.get(group).map_or("", String::as_str));
            budget.spend(name.len() + group.len())?;
            items.push(Item {
                name: name.to_owned(),
                path: budget.path(path_text(self.item_path(i as usize)))?,
                group: group.to_owned(),
                size: it.size,
                modified: it.modified,
                created: it.created,
                flags,
            });
            let row = u32::try_from(row).unwrap_or(u32::MAX);
            if self.sel.is_selected(i) {
                selected.push(row);
            }
            if self.sel.cursor == Some(i) {
                focused = Some(row);
            }
        }
        let folder = self.folder.to_string_lossy().into_owned();
        Ok(ListInfo { folder, items, selected, focused, ..Default::default() })
    }

    /// The shown nodes in view order with the fields their values follow, the selection as indexes into them and
    /// the focused node; `None` unless the list shows the children of a plugin's container. Fails when the nodes
    /// exceed `budget`.
    pub fn plugin_node_list_info(&self, budget: &mut Budget) -> Option<Result<NodeListInfo, TooLarge>> {
        let level = filemar_core::virtual_folder::vfs_level(&self.folder)?;
        let entries = &self.level.entries;
        let mut nodes = NodeList::default();
        nodes.reserve_exact(self.view.len(), 0);
        let (mut selected, mut focused) = (Vec::new(), None);
        for &i in &self.view {
            let index = i as usize;
            if index >= entries.len() {
                continue;
            }
            let texts = entries.id(index).len() + entries.label(index).len();
            if budget.spend(texts + entries.values_of(index).len() * 16).is_err() {
                return Some(Err(TooLarge));
            }
            let row = u32::try_from(nodes.len()).unwrap_or(u32::MAX);
            nodes.push_from(entries, index);
            if self.sel.is_selected(i) {
                selected.push(row);
            }
            if self.sel.cursor == Some(i) {
                focused = Some(row);
            }
        }
        Some(Ok(NodeListInfo {
            container: self.folder.to_string_lossy().into_owned(),
            plugin: level.plugin.to_owned(),
            fields: self.level.head.fields.clone(),
            nodes,
            selected,
            focused,
            ..Default::default()
        }))
    }

    /// The selection for `EVENT_SELECTION`: how many items are selected and, when at most `EVENT_PATHS_MAX`, their
    /// paths in view order (else none: a plugin that needs them asks with `get_selection`), the focused item.
    pub fn plugin_selection_event(&self) -> Result<(usize, SelectionInfo), TooLarge> {
        let count = self.sel.count();
        let info = if count <= EVENT_PATHS_MAX {
            self.plugin_selection_info(&mut Budget::default())?
        } else {
            SelectionInfo {
                folder: self.folder.to_string_lossy().into_owned(),
                focused: self.sel.cursor.map(|i| path_text(self.item_path(i as usize))).unwrap_or_default(),
                ..Default::default()
            }
        };
        Ok((count, info))
    }

    /// The full paths of the selection in view order and of the focused item; stops as soon as they exceed
    /// `budget`.
    pub fn plugin_selection_info(&self, budget: &mut Budget) -> Result<SelectionInfo, TooLarge> {
        let paths = self.sel.in_order(&self.view).map(|i| budget.path(path_text(self.item_path(i as usize))));
        Ok(SelectionInfo {
            folder: self.folder.to_string_lossy().into_owned(),
            paths: paths.collect::<Result<_, _>>()?,
            focused: self.sel.cursor.map(|i| path_text(self.item_path(i as usize))).unwrap_or_default(),
            ..Default::default()
        })
    }

    /// The name of every group of the view, as its header shows it (without the count).
    fn group_names(&self, icons: Option<&Icons>) -> Vec<String> {
        let heads = self.group_heads();
        let mut names = Vec::with_capacity(heads.len());
        for head in heads {
            let mut name = String::new();
            self.push_group_label(head.label, |ext| icons.and_then(|i| i.known_type_name(ext, false)), &mut name);
            names.push(name);
        }
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_budget_refuses_what_does_not_fit() {
        let mut budget = Budget::of(2 * PER_ENTRY + 10);
        assert_eq!(budget.path("/a/bcd".into()), Ok("/a/bcd".into()));
        assert_eq!(budget.spend(4), Ok(()));
        assert_eq!(budget.spend(1), Err(TooLarge));
        // A budget is spent across lists (`get_selections`): what is left stays refused.
        assert_eq!(budget.spend(0), Err(TooLarge));
        // 100,000 items with paths of 100 bytes fit the default budget.
        let mut budget = Budget::default();
        assert!((0..100_000).all(|_| budget.spend(20).is_ok() && budget.spend(100).is_ok()));
    }
}
