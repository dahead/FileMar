//! The enumerations the settings choose from: views, columns, theme, motion, address bar, tab position and terminal
//! placement.
//! A leaf below `settings`, `folder_view` and `zoom`; `settings` re-exports it.

use serde::{Deserialize, Serialize};

/// A view mode's stable id, stored by this name in the settings and the folders' looks ("Details", "Landscape"). The
/// views register their modes (`filemar-view`'s registry); core names only the classic views' five, which its icon
/// sizes and zoom steps belong to. An id read from a file is interned: one copy per distinct id for the process.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModeId(&'static str);

/// The bare name, as the enum it replaced printed it: the keymap stores a command's shortcut under its debug text
/// (`View(Details)`).
impl std::fmt::Debug for ModeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl ModeId {
    pub const DETAILS: ModeId = ModeId("Details");
    pub const LIST: ModeId = ModeId("List");
    pub const TILES: ModeId = ModeId("Tiles");
    pub const MEDIUM_ICONS: ModeId = ModeId("MediumIcons");
    pub const LARGE_ICONS: ModeId = ModeId("LargeIcons");
    /// The classic views' modes, in menu order.
    pub const CLASSIC: [ModeId; 5] = [Self::DETAILS, Self::LIST, Self::TILES, Self::MEDIUM_ICONS, Self::LARGE_ICONS];

    /// A view's mode named `id` (its stored name).
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }

    /// One of the classic views' modes (details, list, tiles, icons).
    pub fn is_classic(self) -> bool {
        Self::CLASSIC.contains(&self)
    }

    /// `id` as a mode: the classic ones without a copy, any other interned.
    pub fn intern(id: &str) -> Self {
        if let Some(&mode) = Self::CLASSIC.iter().find(|m| m.0 == id) {
            return mode;
        }
        // Read from files only (a handful of distinct ids per process), so the leaked copies stay few.
        static IDS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
        let mut ids = IDS.lock().unwrap_or_else(|e| e.into_inner());
        match ids.iter().find(|known| **known == id) {
            Some(known) => Self(known),
            None => {
                let leaked: &'static str = Box::leak(id.to_owned().into_boxed_str());
                ids.push(leaked);
                Self(leaked)
            }
        }
    }
}

impl Default for ModeId {
    fn default() -> Self {
        Self::DETAILS
    }
}

impl Serialize for ModeId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for ModeId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let id = std::borrow::Cow::<'de, str>::deserialize(d)?;
        Ok(Self::intern(&id))
    }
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
    /// The BLAKE3 hash of a compared file (`filemar_fs::compare`); shown only in a compare result.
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

    /// Key in `ListPrefs::column_widths`.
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

/// Where a tab's terminals stand next to its file list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TerminalPlacement {
    #[default]
    Below,
    Beside,
}

impl TerminalPlacement {
    /// Both, in menu order.
    pub const ALL: [TerminalPlacement; 2] = [TerminalPlacement::Below, TerminalPlacement::Beside];

    /// The other placement.
    pub fn other(self) -> TerminalPlacement {
        match self {
            TerminalPlacement::Below => TerminalPlacement::Beside,
            TerminalPlacement::Beside => TerminalPlacement::Below,
        }
    }
}

/// Where a search shows its results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResultsIn {
    #[default]
    CurrentTab,
    NewTab,
}

/// [`ResultsIn`] in its stored form, a bool that is true for [`ResultsIn::NewTab`].
pub(crate) mod new_tab_flag {
    use super::ResultsIn;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(crate) fn serialize<S: Serializer>(place: &ResultsIn, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bool(*place == ResultsIn::NewTab)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<ResultsIn, D::Error> {
        Ok(if bool::deserialize(d)? { ResultsIn::NewTab } else { ResultsIn::CurrentTab })
    }
}

/// [`TerminalPlacement`] in its stored form, a bool that is true for [`TerminalPlacement::Below`].
pub(crate) mod below_flag {
    use super::TerminalPlacement;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(crate) fn serialize<S: Serializer>(placement: &TerminalPlacement, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bool(*placement == TerminalPlacement::Below)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<TerminalPlacement, D::Error> {
        Ok(if bool::deserialize(d)? { TerminalPlacement::Below } else { TerminalPlacement::Beside })
    }
}
