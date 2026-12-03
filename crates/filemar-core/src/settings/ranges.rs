//! Settings values with a range: each type keeps its value inside the range when it is read from a file and on every
//! change, so no code can store a value outside it. The file holds the plain number or list.

use crate::kinds::{Column, ModeId};
use serde::{Deserialize, Serialize};

/// Rows scrolled per mouse wheel notch (1–10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u32", into = "u32")]
pub struct ScrollLines(u32);

impl ScrollLines {
    pub fn new(lines: u32) -> Self {
        ScrollLines(lines.clamp(1, 10))
    }

    pub fn get(self) -> u32 {
        self.0
    }
}

impl From<u32> for ScrollLines {
    fn from(lines: u32) -> Self {
        Self::new(lines)
    }
}

impl From<ScrollLines> for u32 {
    fn from(lines: ScrollLines) -> Self {
        lines.0
    }
}

/// How long a folder read may go without an answer before the list says the drive does not respond, in seconds
/// (1–600).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u32", into = "u32")]
pub struct DriveTimeout(u32);

impl DriveTimeout {
    pub fn new(secs: u32) -> Self {
        DriveTimeout(secs.clamp(1, 600))
    }

    pub fn get(self) -> std::time::Duration {
        std::time::Duration::from_secs(u64::from(self.0))
    }
}

impl Default for DriveTimeout {
    fn default() -> Self {
        DriveTimeout(30)
    }
}

impl From<u32> for DriveTimeout {
    fn from(secs: u32) -> Self {
        Self::new(secs)
    }
}

impl From<DriveTimeout> for u32 {
    fn from(secs: DriveTimeout) -> Self {
        secs.0
    }
}

/// The most folders named like archives (`backup.zip/`) the folder readers remember as real folders (64–1,000,000);
/// the ones learned longest ago are forgotten first and checked again on the next visit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "usize", into = "usize")]
pub struct LearnedFolders(usize);

impl LearnedFolders {
    pub fn new(count: usize) -> Self {
        LearnedFolders(count.clamp(64, 1_000_000))
    }

    pub fn get(self) -> usize {
        self.0
    }
}

impl Default for LearnedFolders {
    fn default() -> Self {
        LearnedFolders(4096)
    }
}

impl From<usize> for LearnedFolders {
    fn from(count: usize) -> Self {
        Self::new(count)
    }
}

impl From<LearnedFolders> for usize {
    fn from(count: LearnedFolders) -> Self {
        count.0
    }
}

/// Zoom factor of the navigation pane or the preview pane, inside the panes' zoom range (1 for a value that is no
/// number).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "f32", into = "f32")]
pub struct PaneZoom(f32);

impl PaneZoom {
    pub fn new(zoom: f32) -> Self {
        PaneZoom(crate::zoom::pane_clamp(zoom))
    }

    pub fn get(self) -> f32 {
        self.0
    }
}

impl Default for PaneZoom {
    fn default() -> Self {
        PaneZoom(1.0)
    }
}

impl From<f32> for PaneZoom {
    fn from(zoom: f32) -> Self {
        Self::new(zoom)
    }
}

impl From<PaneZoom> for f32 {
    fn from(zoom: PaneZoom) -> Self {
        zoom.0
    }
}

/// The size, in pixels, the user dragged a pane to (more than 0); a pane without one has its default size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaneSize(f32);

impl PaneSize {
    /// `None` for a size that is no positive number.
    pub fn new(px: f32) -> Option<Self> {
        (px.is_finite() && px > 0.0).then_some(PaneSize(px))
    }

    pub fn get(self) -> f32 {
        self.0
    }
}

/// A pane's size as the file holds it: the plain number, 0 for the default size.
pub(super) mod pane_size {
    use super::PaneSize;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(crate) fn serialize<S: Serializer>(size: &Option<PaneSize>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_f32(size.map_or(0.0, PaneSize::get))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<PaneSize>, D::Error> {
        Ok(PaneSize::new(f32::deserialize(d)?))
    }
}

/// Visible columns of the details view in display order: each at most once, and Name always among them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<Column>", into = "Vec<Column>")]
pub struct Columns(Vec<Column>);

impl Columns {
    pub fn new(mut columns: Vec<Column>) -> Self {
        // Keeps the first of each column, wherever the duplicates are (the list is a handful long).
        let mut seen: Vec<Column> = Vec::with_capacity(columns.len());
        columns.retain(|c| {
            !seen.contains(c) && {
                seen.push(*c);
                true
            }
        });
        if !columns.contains(&Column::Name) {
            columns.insert(0, Column::Name);
        }
        Columns(columns)
    }

    /// Shows `column` at the end, or hides it; Name stays.
    pub fn set_shown(&mut self, column: Column, shown: bool) {
        if shown {
            if !self.0.contains(&column) {
                self.0.push(column);
            }
        } else if column != Column::Name {
            self.0.retain(|&c| c != column);
        }
    }
}

impl Default for Columns {
    fn default() -> Self {
        Columns(Column::DEFAULT.to_vec())
    }
}

impl std::ops::Deref for Columns {
    type Target = [Column];

    fn deref(&self) -> &[Column] {
        &self.0
    }
}

impl From<Vec<Column>> for Columns {
    fn from(columns: Vec<Column>) -> Self {
        Self::new(columns)
    }
}

impl From<Columns> for Vec<Column> {
    fn from(columns: Columns) -> Self {
        columns.0
    }
}

/// Zoomed icon size of the details, list, tiles and medium icons views (the rows and cells of a view grow with its
/// icons), each inside its view's zoom range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "IconSizesFile", into = "IconSizesFile")]
pub struct IconSizes(IconSizesFile);

/// The icon sizes as the file holds them, unchecked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct IconSizesFile {
    details: u32,
    list: u32,
    tiles: u32,
    medium: u32,
}

impl IconSizes {
    /// The icon size of `view`; 0 for a view without one here (large icons have their own setting).
    pub fn get(&self, view: ModeId) -> u32 {
        match view {
            ModeId::DETAILS => self.0.details,
            ModeId::LIST => self.0.list,
            ModeId::TILES => self.0.tiles,
            ModeId::MEDIUM_ICONS => self.0.medium,
            _ => 0,
        }
    }
}

impl Default for IconSizesFile {
    fn default() -> Self {
        IconSizesFile { details: 16, list: 16, tiles: 48, medium: 48 }
    }
}

impl From<IconSizesFile> for IconSizes {
    fn from(f: IconSizesFile) -> Self {
        use crate::zoom::clamp;
        IconSizes(IconSizesFile {
            details: clamp(ModeId::DETAILS, f.details),
            list: clamp(ModeId::LIST, f.list),
            tiles: clamp(ModeId::TILES, f.tiles),
            medium: clamp(ModeId::MEDIUM_ICONS, f.medium),
        })
    }
}

impl From<IconSizes> for IconSizesFile {
    fn from(sizes: IconSizes) -> Self {
        sizes.0
    }
}

/// Icon size of the large icons view, inside its zoom range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u32", into = "u32")]
pub struct LargeIconSize(u32);

impl LargeIconSize {
    pub fn new(size: u32) -> Self {
        LargeIconSize(crate::zoom::clamp(ModeId::LARGE_ICONS, size))
    }

    pub fn get(self) -> u32 {
        self.0
    }
}

impl Default for LargeIconSize {
    fn default() -> Self {
        LargeIconSize(96)
    }
}

impl From<u32> for LargeIconSize {
    fn from(size: u32) -> Self {
        Self::new(size)
    }
}

impl From<LargeIconSize> for u32 {
    fn from(size: LargeIconSize) -> Self {
        size.0
    }
}
