//! How a folder looks, remembered per folder: view, zoom (the view's icon size), sort order, "Group by" and the
//! details view's columns with their widths, kept together in one entry of [`Settings::folder_views`]. An entry
//! holds only what differs from the defaults (the settings' global view, sort order, grouping, columns and widths),
//! so a folder follows a changed default in everything it never set itself. With "Remember view per folder" off
//! every folder shows the defaults and a change in any folder changes them; the entries stay for turning it on
//! again. Hidden items and thumbnails are no part of it: they decide what filemar shows at all.

use crate::listing::group::GroupBy;
use crate::listing::sort::SortOrder;
use crate::paths::PathCase;
use crate::settings::{Column, Settings, ViewMode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Folders remembered at most by default (setting `max_folder_views`, Expert page).
pub const DEFAULT_MAX_FOLDER_VIEWS: usize = 2000;
/// The choices of the most folders remembered.
pub const MAX_FOLDER_VIEWS_CHOICES: [usize; 6] = [200, 500, 1000, 2000, 5000, 10000];

/// How one folder looks, resolved: its own values over the defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub view: ViewMode,
    /// Icon size of `view` in points.
    pub zoom: u32,
    pub sort: SortOrder,
    pub group_by: GroupBy,
    /// Visible columns of the details view in display order (Name among them).
    pub columns: Vec<Column>,
    /// Column widths the user gave (column id -> points); others have their auto width.
    pub widths: BTreeMap<String, f32>,
}

/// A remembered folder's own values (`None` = the default).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<ViewMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<SortOrder>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_by: Option<GroupBy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub columns: Option<Vec<Column>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub widths: Option<BTreeMap<String, f32>>,
    /// When the entry was last changed, counted up per change: when the list is full, the lowest goes.
    pub used: u64,
}

impl FolderView {
    pub(crate) fn is_empty(&self) -> bool {
        self.view.is_none()
            && self.zoom.is_none()
            && self.sort.is_none()
            && self.group_by.is_none()
            && self.columns.is_none()
            && self.widths.is_none()
    }
}

impl Settings {
    /// The defaults every folder starts with.
    pub fn default_look(&self) -> Look {
        Look {
            view: self.default_view,
            zoom: self.icon_size(self.default_view),
            sort: self.sort,
            group_by: self.group_by,
            columns: self.columns.clone(),
            widths: self.column_widths.clone(),
        }
    }

    /// How `folder` looks: its remembered values over the defaults (only the defaults while remembering is off).
    pub fn look_for(&self, folder: &Path, case: PathCase) -> Look {
        let own = self.remember_folder_views.then(|| self.folder_views.get(&case.path_key(folder))).flatten();
        let Some(own) = own else { return self.default_look() };
        let view = own.view.unwrap_or(self.default_view);
        Look {
            view,
            zoom: own.zoom.unwrap_or_else(|| self.icon_size(view)),
            sort: own.sort.unwrap_or(self.sort),
            group_by: own.group_by.unwrap_or(self.group_by),
            columns: own.columns.clone().unwrap_or_else(|| self.columns.clone()),
            widths: own.widths.clone().unwrap_or_else(|| self.column_widths.clone()),
        }
    }

    /// Changes how `folder` looks with `change` and returns the new look (`None`: nothing changed). Remembering on,
    /// the folder's entry keeps what differs from the defaults (no entry when nothing does); off, the defaults
    /// change. A new view without a zoom of its own takes that view's default zoom.
    pub fn edit_look(&mut self, folder: &Path, case: PathCase, change: impl FnOnce(&mut Look)) -> Option<Look> {
        let before = self.look_for(folder, case);
        let mut look = before.clone();
        change(&mut look);
        if look.view != before.view && look.zoom == before.zoom {
            look.zoom = self.icon_size(look.view);
        }
        if look == before {
            return None;
        }
        if !self.remember_folder_views {
            self.default_view = look.view;
            self.set_icon_size(look.view, look.zoom);
            self.sort = look.sort;
            self.group_by = look.group_by;
            self.columns.clone_from(&look.columns);
            self.column_widths.clone_from(&look.widths);
            return Some(look);
        }
        let key = case.path_key(folder);
        let entry = FolderView {
            view: (look.view != self.default_view).then_some(look.view),
            zoom: (look.zoom != self.icon_size(look.view)).then_some(look.zoom),
            sort: (look.sort != self.sort).then_some(look.sort),
            group_by: (look.group_by != self.group_by).then_some(look.group_by),
            columns: (look.columns != self.columns).then(|| look.columns.clone()),
            widths: (look.widths != self.column_widths).then(|| look.widths.clone()),
            used: self.folder_views.values().map(|e| e.used).max().unwrap_or(0) + 1,
        };
        if entry.is_empty() {
            self.folder_views.remove(&key);
        } else {
            self.folder_views.insert(key, entry);
            self.trim_folder_views();
        }
        Some(look)
    }

    /// Drops the entries changed longest ago until at most `max_folder_views` are left.
    pub fn trim_folder_views(&mut self) {
        while self.folder_views.len() > self.max_folder_views.max(1) {
            let oldest = self.folder_views.iter().min_by_key(|(_, e)| e.used).map(|(k, _)| k.clone());
            match oldest {
                Some(key) => _ = self.folder_views.remove(&key),
                None => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::sort::SortKey;

    const CASE: PathCase = PathCase::Insensitive;

    fn by_size() -> SortOrder {
        SortOrder { key: SortKey::Size, descending: true }
    }

    #[test]
    fn a_folder_without_an_entry_has_the_defaults() {
        let s = Settings::default();
        assert_eq!(s.look_for(Path::new("/x"), CASE), s.default_look());
    }

    #[test]
    fn an_entry_keeps_only_what_differs_and_goes_when_nothing_does() {
        let mut s = Settings::default();
        s.edit_look(Path::new("/X/"), CASE, |l| l.sort = by_size());
        let entry = &s.folder_views[&CASE.path_key(Path::new("/x"))];
        assert_eq!((entry.sort, entry.view, entry.columns.as_ref()), (Some(by_size()), None, None));
        assert_eq!(s.look_for(Path::new("/x"), CASE).sort, by_size());
        let default_sort = s.sort;
        s.edit_look(Path::new("/x"), CASE, |l| l.sort = default_sort);
        assert!(s.folder_views.is_empty());
    }

    #[test]
    fn a_folder_follows_a_changed_default_it_never_set() {
        let mut s = Settings::default();
        s.edit_look(Path::new("/a"), CASE, |l| l.view = ViewMode::Tiles);
        s.group_by = GroupBy::Type;
        let look = s.look_for(Path::new("/a"), CASE);
        assert_eq!((look.view, look.group_by), (ViewMode::Tiles, GroupBy::Type));
    }

    #[test]
    fn a_new_view_takes_its_default_zoom() {
        let mut s = Settings::default();
        s.edit_look(Path::new("/a"), CASE, |l| l.zoom = 32);
        let look = s.edit_look(Path::new("/a"), CASE, |l| l.view = ViewMode::Tiles).unwrap();
        assert_eq!(look.zoom, s.icon_size(ViewMode::Tiles));
        assert_eq!(s.folder_views.values().next().unwrap().zoom, None);
    }

    #[test]
    fn remembering_off_changes_the_defaults_and_keeps_the_entries() {
        let mut s = Settings::default();
        s.edit_look(Path::new("/a"), CASE, |l| l.view = ViewMode::List);
        s.remember_folder_views = false;
        assert_eq!(s.look_for(Path::new("/a"), CASE).view, ViewMode::Details);
        s.edit_look(Path::new("/b"), CASE, |l| {
            l.sort = by_size();
            l.columns.push(Column::Created);
        });
        assert_eq!(s.sort, by_size());
        assert!(s.columns.contains(&Column::Created));
        assert_eq!(s.folder_views.len(), 1);
        s.remember_folder_views = true;
        assert_eq!(s.look_for(Path::new("/a"), CASE).view, ViewMode::List);
    }

    #[test]
    fn the_entry_changed_longest_ago_goes_first() {
        let mut s = Settings { max_folder_views: 3, ..Settings::default() };
        for name in ["/c", "/a", "/b"] {
            s.edit_look(Path::new(name), CASE, |l| l.view = ViewMode::List);
        }
        s.edit_look(Path::new("/c"), CASE, |l| l.view = ViewMode::Tiles);
        s.edit_look(Path::new("/d"), CASE, |l| l.view = ViewMode::List);
        // Keys are spelled the platform's way (Windows: backslashes).
        let key = |name: &str| CASE.path_key(Path::new(name));
        let mut keys: Vec<&String> = s.folder_views.keys().collect();
        keys.sort();
        assert_eq!(keys, [&key("/b"), &key("/c"), &key("/d")]);
        s.max_folder_views = 1;
        s.trim_folder_views();
        assert_eq!(s.folder_views.keys().collect::<Vec<_>>(), [&key("/d")]);
    }
}
