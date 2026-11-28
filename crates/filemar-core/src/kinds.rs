//! The enumerations the settings choose from: views, columns, theme, renderer, motion, address bar, tab position,
//! and the icon size per view. A leaf below `settings`, `folder_view` and `zoom`; `settings` re-exports it.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ViewMode {
    #[default]
    Details,
    List,
    Tiles,
    MediumIcons,
    LargeIcons,
    /// The 3D landscape (core `scape`).
    Landscape,
    /// The items on one time lane (core `timeline`).
    Timeline,
    /// The 3D view after SGI's File System Navigator (core `scape::fsn`).
    Fsn,
    /// The folder tree as a transit network map (core `metro`).
    Metro,
    /// The folder as a room walked through in first person (core `fps`).
    Fps,
    /// The folder as a side-scrolling level a character runs and jumps through (core `plat`).
    Platformer,
    /// The sizes below the folder as rows of bars, one row per level (core `space::icicle`).
    Icicle,
    /// The sizes below the folder as nested rectangles (core `space::treemap`).
    Treemap,
    /// The sizes below the folder as rings around it, one per level (core `space::icicle` bent into a circle).
    Sunburst,
    /// The days the files below the folder were changed on, as a heatmap of years (core `calendar`).
    Calendar,
    /// The folder as a bookcase: its files as books, each subfolder a shelf of its own (core `library`).
    Library,
}

/// A column of the details view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Column {
    Name,
    Modified,
    Type,
    Size,
    Created,
    /// Last access.
    Accessed,
    /// Last metadata change (Linux `ctime`, Windows `ChangeTime`).
    Changed,
    Attributes,
    /// Cloud sync state (OneDrive); shown only in cloud folders.
    Status,
    /// Folder of a search result (relative to the searched folder); shown only for search results.
    Folder,
    /// First matching line of a full-text search result; shown only for those results.
    Match,
    /// Width × height of images (read from their headers).
    Dimensions,
    /// Playing time of audio and video files (read from their headers).
    Duration,
    /// The mark of "Compare the two lists"; shown only while comparing.
    Compare,
    /// The item's tags (`crate::tags`) as color dots and names.
    Tags,
    /// The BLAKE3 hash of a compared file (`crate::compare_files`); shown only in a compare result.
    Hash,
    /// A checksum of a compared file computed on demand (the algorithm of "Copy hash"); shown only once computed.
    Checksum,
}

impl Column {
    pub const ALL: [Column; 12] = [
        Column::Name,
        Column::Type,
        Column::Size,
        Column::Attributes,
        Column::Tags,
        Column::Modified,
        Column::Created,
        Column::Accessed,
        Column::Changed,
        Column::Dimensions,
        Column::Duration,
        Column::Status,
    ];
    pub(crate) const DEFAULT: [Column; 5] =
        [Column::Name, Column::Modified, Column::Type, Column::Size, Column::Status];

    /// The kind of column, by which menus and the settings group them in [`Column::ALL`]'s order: 0 the file's own
    /// columns (name, type, size, attributes, tags; the search columns too), 1 the dates, 2 media (read from the
    /// file's contents), 3 the cloud sync state.
    pub fn group(self) -> u8 {
        match self {
            Column::Name
            | Column::Type
            | Column::Size
            | Column::Attributes
            | Column::Tags
            | Column::Folder
            | Column::Match
            | Column::Compare
            | Column::Hash
            | Column::Checksum => 0,
            Column::Modified | Column::Created | Column::Accessed | Column::Changed => 1,
            Column::Dimensions | Column::Duration => 2,
            Column::Status => 3,
        }
    }

    /// Key in [`Settings::column_widths`].
    pub fn id(self) -> &'static str {
        match self {
            Column::Name => "name",
            Column::Modified => "modified",
            Column::Type => "type",
            Column::Size => "size",
            Column::Created => "created",
            Column::Accessed => "accessed",
            Column::Changed => "changed",
            Column::Attributes => "attributes",
            Column::Status => "status",
            Column::Folder => "folder",
            Column::Match => "match",
            Column::Dimensions => "dimensions",
            Column::Duration => "duration",
            Column::Compare => "compare",
            Column::Tags => "tags",
            Column::Hash => "hash",
            Column::Checksum => "checksum",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
    Graphite,
    Midnight,
    Slate,
    Sand,
    Sage,
    Cyberpunk,
    Neon,
    Miami,
}

impl Theme {
    pub const ALL: [Theme; 11] = [
        Theme::System,
        Theme::Light,
        Theme::Dark,
        Theme::Graphite,
        Theme::Midnight,
        Theme::Slate,
        Theme::Sand,
        Theme::Sage,
        Theme::Cyberpunk,
        Theme::Neon,
        Theme::Miami,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RendererChoice {
    /// CPU first, switch to the GPU if a real one is found.
    #[default]
    Automatic,
    Cpu,
    Gpu,
}

/// Reduced motion: skip functional animations (tab sliding, collapsing groups) and jump to the end state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReduceMotion {
    /// On when the CPU renderer runs on a machine without a real GPU (VM, remote desktop).
    #[default]
    Automatic,
    On,
    Off,
}

/// How the address bar shows the folder; a click on it turns it into a text field in both styles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AddressBar {
    /// One button per folder of the path, each with a menu of its subfolders.
    #[default]
    Breadcrumbs,
    /// The path as text, like a classic address bar.
    Path,
}

/// Where a new tab opens (Ctrl+T, the "+" button, "Open in new tab", middle click). Pinned tabs stay in front;
/// a reopened closed tab returns to where it was, a duplicate stands right of its original.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NewTabPosition {
    /// Right of the current tab (in its group when the new tab belongs to it).
    NextToCurrent,
    /// At the left end, right of the pinned tabs.
    Left,
    /// At the right end.
    #[default]
    Right,
}

/// Zoomed icon size per view (the rows and cells of a view grow with its icons).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct IconSizes {
    pub details: u32,
    pub list: u32,
    pub tiles: u32,
    pub medium: u32,
}

impl Default for IconSizes {
    fn default() -> Self {
        IconSizes { details: 16, list: 16, tiles: 48, medium: 48 }
    }
}
