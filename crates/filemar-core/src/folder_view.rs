//! How a folder looks: view, zoom (the view's icon size), sort order, "Group by", the details view's columns with
//! their widths and the timeline's time unit. A tab keeps its look while it browses from folder to folder; only a
//! folder whose look the user saved (the save button next to the favorite star) shows that look when it is opened,
//! kept in [`Settings::saved_views`]. A saved look is whole: it does not follow later changes of the defaults.
//! Hidden items and thumbnails are no part of it: they decide what filemar shows at all.

use crate::listing::group::GroupBy;
use crate::listing::sort::SortOrder;
use crate::paths::PathCase;
use crate::settings::{Column, Settings, ViewMode};
use crate::timeline::TimeUnit;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Folders whose look is saved at most by default (setting `max_folder_views`, Expert page).
pub(crate) const DEFAULT_MAX_FOLDER_VIEWS: usize = 2000;
/// The choices of the most saved folders.
pub const MAX_FOLDER_VIEWS_CHOICES: [usize; 6] = [200, 500, 1000, 2000, 5000, 10000];

/// How one folder or tab looks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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
    /// The timeline's unit (`None`: the one fitting the folder's time span). Another folder spans another time, so a
    /// tab browsing on drops it; a saved look keeps it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeline_unit: Option<TimeUnit>,
}

impl Default for Look {
    /// The look of fresh settings (only for values missing in a saved file).
    fn default() -> Self {
        Look {
            view: ViewMode::Details,
            zoom: crate::settings::IconSizes::default().details,
            sort: SortOrder::default(),
            group_by: GroupBy::default(),
            columns: Column::DEFAULT.to_vec(),
            widths: BTreeMap::new(),
            timeline_unit: None,
        }
    }
}

/// A folder's saved look.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedView {
    pub look: Look,
    /// When the entry was last saved, counted up per save: when the list is full, the lowest goes.
    pub used: u64,
}

impl Settings {
    /// The look a new tab starts with.
    pub fn default_look(&self) -> Look {
        Look {
            view: self.default_view,
            zoom: self.icon_size(self.default_view),
            sort: self.sort,
            group_by: self.group_by,
            columns: self.columns.clone(),
            widths: self.column_widths.clone(),
            timeline_unit: None,
        }
    }

    /// The look the user saved for `folder` (`None`: the folder shows the look of the tab browsing into it).
    pub fn saved_look(&self, folder: &Path, case: PathCase) -> Option<&Look> {
        if self.saved_views.is_empty() {
            return None;
        }
        self.saved_views.get(&case.path_key(folder)).map(|v| &v.look)
    }

    /// Saves `look` as the look of `folder`.
    pub fn save_look(&mut self, folder: &Path, case: PathCase, look: Look) {
        let used = self.saved_views.values().map(|e| e.used).max().unwrap_or(0) + 1;
        self.saved_views.insert(case.path_key(folder), SavedView { look, used });
        self.trim_folder_views();
    }

    /// Forgets the saved look of `folder`; false when it had none.
    pub fn forget_look(&mut self, folder: &Path, case: PathCase) -> bool {
        self.saved_views.remove(&case.path_key(folder)).is_some()
    }

    /// Drops the entries saved longest ago until at most `max_folder_views` are left.
    pub fn trim_folder_views(&mut self) {
        while self.saved_views.len() > self.max_folder_views.max(1) {
            let oldest = self.saved_views.iter().min_by_key(|(_, e)| e.used).map(|(k, _)| k.clone());
            match oldest {
                Some(key) => _ = self.saved_views.remove(&key),
                None => break,
            }
        }
    }
}
