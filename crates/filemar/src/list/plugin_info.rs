//! The list's state for plugins' queries (API 0.5): the shown items with their real paths and group names, the
//! selection and the focused item. Window, tab and pane are the caller's (`app/plugin_targets.rs`).

use super::FileList;
use crate::icons::Icons;
use filemar_plugin_host::client::{Item, ListInfo, SelectionInfo};
use std::path::PathBuf;

/// A path as text, without copying it twice when it is valid UTF-8.
pub fn path_text(path: PathBuf) -> String {
    path.into_os_string().into_string().unwrap_or_else(|s| s.to_string_lossy().into_owned())
}

impl FileList {
    /// The shown items in view order, the selection as indexes into them and the focused item. `icons` names
    /// the file types of "Group by type" (without it, or while a name is not known yet, the extension does).
    pub fn plugin_list_info(&self, icons: Option<&Icons>) -> ListInfo {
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
            items.push(Item {
                name: self.listing.name(i as usize).to_owned(),
                path: path_text(self.item_path(i as usize)),
                group: groups.get(group).cloned().unwrap_or_default(),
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
        ListInfo { folder: self.folder.to_string_lossy().into_owned(), items, selected, focused, ..Default::default() }
    }

    /// The full paths of the selection in view order and of the focused item.
    pub fn plugin_selection_info(&self) -> SelectionInfo {
        SelectionInfo {
            folder: self.folder.to_string_lossy().into_owned(),
            paths: self.sel.in_order(&self.view).map(|i| path_text(self.item_path(i as usize))).collect(),
            focused: self.sel.cursor.map(|i| path_text(self.item_path(i as usize))).unwrap_or_default(),
            ..Default::default()
        }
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
