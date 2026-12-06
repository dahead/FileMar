//! How a folder looks: view, sort order, "Group by" and the views' own sections (the classic views' zoom, columns
//! and widths, the timeline's time unit). A tab keeps its look while it browses from folder to folder; only a
//! folder whose look the user saved (the save button next to the favorite star) shows that look when it is opened,
//! kept in the settings' `saved_views`. A saved look is whole: it does not follow later changes of the defaults.
//! Hidden items and thumbnails are no part of it: they decide what filemar shows at all.

use crate::kinds::{ClassicMode, Column, ModeId, ViewId};
use crate::settings::IconSizes;
use crate::view_sections::{Section, ViewSections};
use filemar_fs::listing::GroupBy;
use filemar_fs::listing::SortOrder;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Folders whose look is saved at most by default (setting `max_folder_views`, Expert page).
pub(crate) const DEFAULT_MAX_FOLDER_VIEWS: usize = 2000;
/// The choices of the most saved folders.
pub const MAX_FOLDER_VIEWS_CHOICES: [usize; 6] = [200, 500, 1000, 2000, 5000, 10000];

/// How one folder or tab looks: what every view shares, and the views' own sections (`view_sections`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub view: ModeId,
    pub sort: SortOrder,
    pub group_by: GroupBy,
    #[serde(skip_serializing_if = "ViewSections::is_empty")]
    pub views: ViewSections,
}

/// The classic views' section of a look. Core still knows the classic views (their modes, icon sizes and columns);
/// it moves into the classic view's crate with E4.
pub const CLASSIC: Section<ClassicLook> = Section::new(ViewId::CLASSIC);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClassicLook {
    /// Icon size of the look's view in points.
    pub zoom: u32,
    /// Visible columns of the details view in display order (Name among them).
    pub columns: Vec<Column>,
    /// Column widths the user gave (column id -> points); others have their auto width.
    pub widths: BTreeMap<String, f32>,
}

impl Default for ClassicLook {
    /// The look of fresh settings (only for values missing in a saved file).
    fn default() -> Self {
        ClassicLook {
            zoom: IconSizes::default().get(ClassicMode::Details),
            columns: Column::DEFAULT.to_vec(),
            widths: BTreeMap::new(),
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
