//! Settings values with a range: each type keeps its value inside the range when it is read from a file and on every
//! change, so no code can store a value outside it. The file holds the plain number or list.

use crate::kinds::ClassicMode;
use serde::{Deserialize, Serialize};

/// Rows scrolled per mouse wheel notch (1–10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u32", into = "u32")]
pub struct ScrollLines(u32);

impl ScrollLines {
    pub const MIN: u32 = 1;
    pub const MAX: u32 = 10;

    pub fn new(lines: u32) -> Self {
        ScrollLines(lines.clamp(Self::MIN, Self::MAX))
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

/// How far the background of the Aqua look shifts with the pointer, in percent of the usual way (0–200; 0: it stands
/// still).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "u32", into = "u32")]
pub struct Parallax(u32);

impl Parallax {
    pub const MAX: u32 = 200;
    /// The distance between the values offered.
    pub const STEP: u32 = 10;

    pub fn new(percent: u32) -> Self {
        Parallax(percent.min(Self::MAX))
    }

    pub fn percent(self) -> u32 {
        self.0
    }

    /// As a factor: 1 is the usual way.
    pub fn share(self) -> f32 {
        self.0 as f32 / 100.0
    }
}

impl Default for Parallax {
    fn default() -> Self {
        Parallax(100)
    }
}

impl From<u32> for Parallax {
    fn from(percent: u32) -> Self {
        Self::new(percent)
    }
}

impl From<Parallax> for u32 {
    fn from(value: Parallax) -> Self {
        value.0
    }
}

/// How much of the background shines through the panes of the Aqua look, in percent (0–60).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "u32", into = "u32")]
pub struct SeeThrough(u32);

impl SeeThrough {
    pub const MAX: u32 = 60;
    /// The distance between the values offered.
    pub const STEP: u32 = 5;

    pub fn new(percent: u32) -> Self {
        SeeThrough(percent.min(Self::MAX))
    }

    pub fn percent(self) -> u32 {
        self.0
    }

    /// As a share of 1.
    pub fn share(self) -> f32 {
        self.0 as f32 / 100.0
    }
}

impl Default for SeeThrough {
    fn default() -> Self {
        SeeThrough(20)
    }
}

impl From<u32> for SeeThrough {
    fn from(percent: u32) -> Self {
        Self::new(percent)
    }
}

impl From<SeeThrough> for u32 {
    fn from(value: SeeThrough) -> Self {
        value.0
    }
}

/// The smallest icon size at which the rows of small icons (details, list and columns views) show thumbnails: one of
/// those views' zoom steps (16–96 pixels), 32 at first. Smaller icons show the type's icon, as a thumbnail that small
/// is hard to make out but costs as much to make.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u32", into = "u32")]
pub struct RowThumbnailMin(u32);

impl RowThumbnailMin {
    /// The sizes offered: the zoom steps of the details view, which the list and columns views share.
    pub fn steps() -> &'static [u32] {
        ClassicMode::Details.zoom_steps()
    }

    /// The step at or above `px` (the largest step above them all).
    pub fn new(px: u32) -> Self {
        let steps = Self::steps();
        RowThumbnailMin(steps.iter().copied().find(|&step| step >= px).unwrap_or(steps[steps.len() - 1]))
    }

    pub fn get(self) -> u32 {
        self.0
    }

    /// Whether rows with icons `icon` points large show thumbnails.
    pub fn shows(self, icon: f32) -> bool {
        icon >= self.0 as f32
    }
}

impl Default for RowThumbnailMin {
    fn default() -> Self {
        RowThumbnailMin(32)
    }
}

impl From<u32> for RowThumbnailMin {
    fn from(px: u32) -> Self {
        Self::new(px)
    }
}

impl From<RowThumbnailMin> for u32 {
    fn from(min: RowThumbnailMin) -> Self {
        min.0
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

/// Zoomed icon size of each classic view (the rows and cells of a view grow with its icons), each inside its view's
/// zoom range. The file holds two settings: `icon_sizes` for four views and `large_icon_size` for the large icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "IconSizesFile", into = "IconSizesFile")]
pub struct IconSizes {
    details: u32,
    list: u32,
    tiles: u32,
    medium: u32,
    large: u32,
}

impl IconSizes {
    /// The icon size of `mode`.
    pub fn get(&self, mode: ClassicMode) -> u32 {
        match mode {
            ClassicMode::Details => self.details,
            ClassicMode::List => self.list,
            ClassicMode::Tiles => self.tiles,
            ClassicMode::MediumIcons => self.medium,
            ClassicMode::LargeIcons => self.large,
        }
    }

    /// Sets the icon size of `mode`, limited to its zoom range.
    pub fn set(&mut self, mode: ClassicMode, size: u32) {
        let slot = match mode {
            ClassicMode::Details => &mut self.details,
            ClassicMode::List => &mut self.list,
            ClassicMode::Tiles => &mut self.tiles,
            ClassicMode::MediumIcons => &mut self.medium,
            ClassicMode::LargeIcons => &mut self.large,
        };
        *slot = mode.clamp_zoom(size);
    }
}

impl Default for IconSizes {
    fn default() -> Self {
        IconSizesFile::default().into()
    }
}

/// The icon sizes as the file holds them, unchecked: two settings of the list's preferences, which flatten this.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct IconSizesFile {
    icon_sizes: FourIconSizes,
    large_icon_size: u32,
}

/// The `icon_sizes` setting: the classic views but the large icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct FourIconSizes {
    details: u32,
    list: u32,
    tiles: u32,
    medium: u32,
}

impl Default for IconSizesFile {
    fn default() -> Self {
        IconSizesFile { icon_sizes: FourIconSizes::default(), large_icon_size: 96 }
    }
}

impl Default for FourIconSizes {
    fn default() -> Self {
        FourIconSizes { details: 16, list: 16, tiles: 48, medium: 48 }
    }
}

impl From<IconSizesFile> for IconSizes {
    fn from(f: IconSizesFile) -> Self {
        let four = f.icon_sizes;
        IconSizes {
            details: ClassicMode::Details.clamp_zoom(four.details),
            list: ClassicMode::List.clamp_zoom(four.list),
            tiles: ClassicMode::Tiles.clamp_zoom(four.tiles),
            medium: ClassicMode::MediumIcons.clamp_zoom(four.medium),
            large: ClassicMode::LargeIcons.clamp_zoom(f.large_icon_size),
        }
    }
}

impl From<IconSizes> for IconSizesFile {
    fn from(sizes: IconSizes) -> Self {
        let IconSizes { details, list, tiles, medium, large } = sizes;
        IconSizesFile { icon_sizes: FourIconSizes { details, list, tiles, medium }, large_icon_size: large }
    }
}
