//! How a folder looks: view, zoom (the view's icon size), sort order, "Group by", the details view's columns with
//! their widths and the timeline's time unit. A tab keeps its look while it browses from folder to folder; only a
//! folder whose look the user saved (the save button next to the favorite star) shows that look when it is opened,
//! kept in the settings' `saved_views`. A saved look is whole: it does not follow later changes of the defaults.
//! Hidden items and thumbnails are no part of it: they decide what filemar shows at all.

use crate::kinds::{Column, IconSizes, ViewMode};
use filemar_fs::listing::GroupBy;
use filemar_fs::listing::SortOrder;
use filemar_scenes::timeline::TimeUnit;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
            zoom: IconSizes::default().details,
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
