//! The enumerations the settings choose from: views and their modes, columns, theme, motion, address bar, tab
//! position and terminal placement.
//! A leaf below `settings`, `folder_view` and `zoom`; `settings` re-exports it.

use filemar_i18n::{Choice, tr_mark};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

/// A view mode's stable id, stored by this name in the settings and the folders' looks ("Details", "Landscape"). The
/// views register their modes (`filemar-view`'s registry); core names only the classic views' five
/// ([`ClassicMode`]), which its icon sizes and zoom steps belong to. An id read from a file is interned: one copy per
/// distinct id for the process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ModeId(&'static str);

impl ModeId {
    /// A view's mode named `id` (its stored name).
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }

    /// The classic view this mode is, if it is one.
    pub fn classic(self) -> Option<ClassicMode> {
        ClassicMode::ALL.into_iter().find(|m| m.id() == self)
    }

    /// At most this many distinct ids that are no classic mode are interned; any further one reads as the details
    /// view, which is what a mode no view shows becomes anyway.
    const MAX_INTERNED: usize = 64;

    /// `id` as a mode: the classic ones without a copy, any other interned up to [`Self::MAX_INTERNED`]. The copies
    /// are leaked, as a mode is `Copy` and compared as `&'static str` with the views' constants.
    pub fn intern(id: &str) -> Self {
        if let Some(mode) = ClassicMode::ALL.into_iter().find(|m| m.id().0 == id) {
            return mode.id();
        }
        static IDS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
        let mut ids = IDS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(known) = ids.iter().find(|known| **known == id) {
            return Self(known);
        }
        if ids.len() >= Self::MAX_INTERNED {
            return ClassicMode::Details.id();
        }
        let leaked: &'static str = Box::leak(id.to_owned().into_boxed_str());
        ids.push(leaked);
        Self(leaked)
    }
}

impl Default for ModeId {
    fn default() -> Self {
        ClassicMode::default().id()
    }
}

impl From<ClassicMode> for ModeId {
    fn from(mode: ClassicMode) -> Self {
        mode.id()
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

/// The classic views' modes, which the list paints itself: details, list, tiles and two icon sizes. The details
/// view is the default and what a mode no view shows becomes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ClassicMode {
    #[default]
    Details,
    List,
    Tiles,
    MediumIcons,
    LargeIcons,
}

impl ClassicMode {
    /// In menu order.
    pub const ALL: [ClassicMode; 5] = [
        ClassicMode::Details,
        ClassicMode::List,
        ClassicMode::Tiles,
        ClassicMode::MediumIcons,
        ClassicMode::LargeIcons,
    ];

    /// Its mode id, the name it is stored by.
    pub const fn id(self) -> ModeId {
        ModeId(match self {
            ClassicMode::Details => "Details",
            ClassicMode::List => "List",
            ClassicMode::Tiles => "Tiles",
            ClassicMode::MediumIcons => "MediumIcons",
            ClassicMode::LargeIcons => "LargeIcons",
        })
    }

    /// Whether items are rows with columns under a header (the details view): only such a view is grouped
    /// ("Group by") and has its columns sized to fit.
    pub fn shows_columns(self) -> bool {
        match self {
            ClassicMode::Details => true,
            ClassicMode::List | ClassicMode::Tiles | ClassicMode::MediumIcons | ClassicMode::LargeIcons => false,
        }
    }
}

/// A view's stable id ("timeline", "classic"): the address of its worker messages, the key of its sections of the
/// settings and of a folder's look, and its id in the view registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewId(&'static str);

impl ViewId {
    /// The classic views ([`ClassicMode`]), whose section of a look holds zoom, columns and widths.
    pub const CLASSIC: ViewId = ViewId("classic");

    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    /// The name its sections are stored under.
    pub fn as_str(self) -> &'static str {
        self.0
    }
}

/// A column of the details view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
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

    /// The kind of column, by which menus and the settings group them in [`Column::ALL`]'s order.
    pub fn group(self) -> ColumnGroup {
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
            | Column::Checksum => ColumnGroup::Item,
            Column::Modified | Column::Created | Column::Accessed | Column::Changed => ColumnGroup::Dates,
            Column::Dimensions | Column::Duration => ColumnGroup::Media,
            Column::Status => ColumnGroup::Cloud,
        }
    }

    /// The column's name (message id), in its header, the column menus and the settings.
    pub fn label(self) -> &'static str {
        match self {
            Column::Name => tr_mark!("common.name"),
            Column::Modified => tr_mark!("common.date_modified"),
            Column::Type => tr_mark!("common.type"),
            Column::Size => tr_mark!("common.size"),
            Column::Created => tr_mark!("common.date_created"),
            Column::Accessed => tr_mark!("common.date_accessed"),
            Column::Changed => tr_mark!("common.date_changed"),
            Column::Attributes => tr_mark!("common.attributes"),
            Column::Status => tr_mark!("list.status"),
            Column::Folder => tr_mark!("list.folder"),
            Column::Match => tr_mark!("list.match"),
            Column::Dimensions => tr_mark!("list.dimensions"),
            Column::Duration => tr_mark!("list.duration"),
            Column::Compare => tr_mark!("list.compare_column"),
            Column::Tags => tr_mark!("common.tags"),
            Column::Hash => tr_mark!("compare.hash_column"),
            Column::Checksum => tr_mark!("compare.checksum_column"),
        }
    }

    /// Its name in the stored column widths.
    fn stored_name(self) -> &'static str {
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

    /// The column stored under `name` in the column widths.
    fn of_stored_name(name: &str) -> Option<Column> {
        const EVERY: [Column; 17] = [
            Column::Name,
            Column::Modified,
            Column::Type,
            Column::Size,
            Column::Created,
            Column::Accessed,
            Column::Changed,
            Column::Attributes,
            Column::Status,
            Column::Folder,
            Column::Match,
            Column::Dimensions,
            Column::Duration,
            Column::Compare,
            Column::Tags,
            Column::Hash,
            Column::Checksum,
        ];
        EVERY.into_iter().find(|c| c.stored_name() == name)
    }
}

/// The kinds of columns, in the order menus and the settings show them (a separator between two kinds).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColumnGroup {
    /// The file's own columns: name, type, size, attributes, tags; the search and compare columns too.
    Item,
    Dates,
    /// Read from the file's contents (dimensions, duration).
    Media,
    /// The cloud sync state.
    Cloud,
}

/// The column widths the user gave (in points); the other columns have their auto width. Stored as a table of the
/// columns' lowercase names (`name = 240.0`) in the order of those names; a name this version does not know is left
/// out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColumnWidths(BTreeMap<Column, f32>);

impl ColumnWidths {
    pub fn get(&self, column: Column) -> Option<f32> {
        self.0.get(&column).copied()
    }

    pub fn set(&mut self, column: Column, width: f32) {
        self.0.insert(column, width);
    }

    /// Gives `column` its auto width again.
    pub fn remove(&mut self, column: Column) {
        self.0.remove(&column);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Serialize for ColumnWidths {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let by_name: BTreeMap<&str, f32> = self.0.iter().map(|(c, w)| (c.stored_name(), *w)).collect();
        by_name.serialize(s)
    }
}

impl<'de> Deserialize<'de> for ColumnWidths {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<ColumnWidths, D::Error> {
        let by_name = BTreeMap::<String, f32>::deserialize(d)?;
        Ok(ColumnWidths(by_name.iter().filter_map(|(name, w)| Some((Column::of_stored_name(name)?, *w))).collect()))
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

impl Choice for Theme {
    const ALL: &'static [Theme] = &[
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

    fn label(self) -> &'static str {
        match self {
            Theme::System => tr_mark!("theme.use_system_setting"),
            Theme::Light => tr_mark!("theme.light"),
            Theme::Dark => tr_mark!("theme.dark"),
            Theme::Graphite => tr_mark!("theme.graphite_dark"),
            Theme::Midnight => tr_mark!("theme.midnight_dark"),
            Theme::Slate => tr_mark!("theme.slate_dark"),
            Theme::Sand => tr_mark!("theme.sand_light"),
            Theme::Sage => tr_mark!("theme.sage_light"),
            Theme::Cyberpunk => tr_mark!("theme.cyberpunk_dark"),
            Theme::Neon => tr_mark!("theme.neon_dark"),
            Theme::Miami => tr_mark!("theme.miami_dark"),
        }
    }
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

impl Choice for ReduceMotion {
    const ALL: &'static [ReduceMotion] = &[ReduceMotion::Automatic, ReduceMotion::On, ReduceMotion::Off];

    fn label(self) -> &'static str {
        match self {
            ReduceMotion::Automatic => tr_mark!("prefs.automatic_fewer_frames_without"),
            ReduceMotion::On => tr_mark!("common.on"),
            ReduceMotion::Off => tr_mark!("common.off"),
        }
    }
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

impl Choice for AddressBar {
    const ALL: &'static [AddressBar] = &[AddressBar::Breadcrumbs, AddressBar::Path];

    fn label(self) -> &'static str {
        match self {
            AddressBar::Breadcrumbs => tr_mark!("prefs.breadcrumbs_folder_menus"),
            AddressBar::Path => tr_mark!("prefs.path_as_text"),
        }
    }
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

impl Choice for NewTabPosition {
    const ALL: &'static [NewTabPosition] =
        &[NewTabPosition::NextToCurrent, NewTabPosition::Left, NewTabPosition::Right];

    fn label(self) -> &'static str {
        match self {
            NewTabPosition::NextToCurrent => tr_mark!("prefs.next_current_tab"),
            NewTabPosition::Left => tr_mark!("prefs.at_left_end"),
            NewTabPosition::Right => tr_mark!("prefs.at_right_end"),
        }
    }
}

/// Where a tab's terminals stand next to its file list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TerminalPlacement {
    #[default]
    Below,
    Beside,
}

impl Choice for TerminalPlacement {
    const ALL: &'static [TerminalPlacement] = &[TerminalPlacement::Below, TerminalPlacement::Beside];

    fn label(self) -> &'static str {
        match self {
            TerminalPlacement::Below => tr_mark!("common.below_list"),
            TerminalPlacement::Beside => tr_mark!("common.right_list"),
        }
    }
}

impl TerminalPlacement {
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

impl Choice for ResultsIn {
    const ALL: &'static [ResultsIn] = &[ResultsIn::CurrentTab, ResultsIn::NewTab];

    fn label(self) -> &'static str {
        match self {
            ResultsIn::CurrentTab => tr_mark!("prefs.current_tab"),
            ResultsIn::NewTab => tr_mark!("common.new_tab"),
        }
    }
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
