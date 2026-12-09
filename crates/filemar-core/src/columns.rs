//! The columns of the details view: their stable id ([`ColumnId`]), the columns this version knows ([`Column`]),
//! their kinds, the visible columns in order and the widths the user gave. The stored forms keep the ids of columns
//! only a newer version knows, so reading and writing a file does not lose them.
//! A leaf below `settings` and `folder_view`; `settings` re-exports it.

use filemar_i18n::tr_mark;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// A column's stable id: its name in the stored looks, widths, sort orders and shortcuts ("Name", "Modified"). The
/// column widths store it in lowercase. An id read from a file that this version does not know is interned: one
/// copy per distinct id for the process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ColumnId(&'static str);

impl ColumnId {
    /// The master column: it is never hidden, takes the width the others leave and breaks ties when sorting.
    pub const NAME: ColumnId = ColumnId("Name");
    pub const SIZE: ColumnId = ColumnId("Size");
    pub const MODIFIED: ColumnId = ColumnId("Modified");
    pub const CREATED: ColumnId = ColumnId("Created");
    pub const ACCESSED: ColumnId = ColumnId("Accessed");
    pub const CHANGED: ColumnId = ColumnId("Changed");

    /// At most this many distinct ids this version does not know are interned; any further one is left out as it is
    /// read.
    const MAX_INTERNED: usize = 64;

    /// The column named `id` (its stored name).
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }

    /// Its name in the stored column widths: the id in lowercase.
    fn width_name(self) -> Cow<'static, str> {
        if self.0.bytes().any(|b| b.is_ascii_uppercase()) {
            Cow::Owned(self.0.to_ascii_lowercase())
        } else {
            Cow::Borrowed(self.0)
        }
    }

    /// The column this version knows by this id.
    pub fn column(self) -> Option<Column> {
        Column::EVERY.into_iter().find(|c| c.id() == self)
    }

    /// `id` as a column id: a known one without a copy, any other interned up to [`Self::MAX_INTERNED`] (`None`
    /// beyond). The copies are leaked, as an id is `Copy` and compared as `&'static str` with the constants.
    pub fn intern(id: &str) -> Option<Self> {
        Self::find_or_intern(|known| known == id, id)
    }

    /// The column stored under `name` in the column widths: the known or interned id whose lowercase it is, else
    /// `name` itself interned.
    fn of_width_name(name: &str) -> Option<Self> {
        Self::find_or_intern(|known| known.eq_ignore_ascii_case(name), name)
    }

    fn find_or_intern(matches: impl Fn(&str) -> bool, id: &str) -> Option<Self> {
        if let Some(column) = Column::EVERY.into_iter().find(|c| matches(c.id().0)) {
            return Some(column.id());
        }
        static IDS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
        let mut ids = IDS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(known) = ids.iter().find(|known| matches(known)) {
            return Some(Self(known));
        }
        if ids.len() >= Self::MAX_INTERNED {
            return None;
        }
        let leaked: &'static str = Box::leak(id.to_owned().into_boxed_str());
        ids.push(leaked);
        Some(Self(leaked))
    }
}

impl From<Column> for ColumnId {
    fn from(column: Column) -> Self {
        column.id()
    }
}

impl Serialize for ColumnId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.0)
    }
}

/// A list of column ids as it is stored: an id beyond the interning bound is left out, any other kept.
fn read_ids<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<ColumnId>, D::Error> {
    let names = Vec::<Cow<'de, str>>::deserialize(d)?;
    Ok(names.iter().filter_map(|name| ColumnId::intern(name)).collect())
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
    const DEFAULT: [Column; 5] = [Column::Name, Column::Modified, Column::Type, Column::Size, Column::Status];
    /// Every column, to find one by its id.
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

    /// Its id, the name it is stored by (its variant's name).
    pub const fn id(self) -> ColumnId {
        match self {
            Column::Name => ColumnId::NAME,
            Column::Modified => ColumnId::MODIFIED,
            Column::Type => ColumnId("Type"),
            Column::Size => ColumnId::SIZE,
            Column::Created => ColumnId::CREATED,
            Column::Accessed => ColumnId::ACCESSED,
            Column::Changed => ColumnId::CHANGED,
            Column::Attributes => ColumnId("Attributes"),
            Column::Status => ColumnId("Status"),
            Column::Folder => ColumnId("Folder"),
            Column::Match => ColumnId("Match"),
            Column::Dimensions => ColumnId("Dimensions"),
            Column::Duration => ColumnId("Duration"),
            Column::Compare => ColumnId("Compare"),
            Column::Tags => ColumnId("Tags"),
            Column::Hash => ColumnId("Hash"),
            Column::Checksum => ColumnId("Checksum"),
        }
    }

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

/// Visible columns of the details view in display order: each at most once, and Name always among them. Ids this
/// version does not know are kept in their place (and stored again) but not shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Columns {
    ids: Vec<ColumnId>,
    /// The known ones of `ids`, in their order.
    known: Vec<Column>,
}

impl Columns {
    pub fn new(columns: Vec<Column>) -> Self {
        Self::of_ids(columns.into_iter().map(Column::id).collect())
    }

    fn of_ids(mut ids: Vec<ColumnId>) -> Self {
        // Keeps the first of each column, wherever the duplicates are (the list is a handful long).
        let mut seen: Vec<ColumnId> = Vec::with_capacity(ids.len());
        ids.retain(|c| {
            !seen.contains(c) && {
                seen.push(*c);
                true
            }
        });
        if !ids.contains(&ColumnId::NAME) {
            ids.insert(0, ColumnId::NAME);
        }
        let known = ids.iter().filter_map(|id| id.column()).collect();
        Columns { ids, known }
    }

    /// Shows `column` at the end, or hides it; Name stays.
    pub fn set_shown(&mut self, column: Column, shown: bool) {
        let id = column.id();
        if shown {
            if !self.ids.contains(&id) {
                self.ids.push(id);
            }
        } else if id != ColumnId::NAME {
            self.ids.retain(|&c| c != id);
        }
        self.known = self.ids.iter().filter_map(|id| id.column()).collect();
    }

    /// Moves `column` (shown or not) right before `before`, or to the end when `before` is `None` or not shown.
    pub fn place(&mut self, column: Column, before: Option<Column>) {
        let id = column.id();
        self.ids.retain(|&c| c != id);
        match before.and_then(|b| self.ids.iter().position(|&c| c == b.id())) {
            Some(pos) => self.ids.insert(pos, id),
            None => self.ids.push(id),
        }
        self.known = self.ids.iter().filter_map(|id| id.column()).collect();
    }
}

impl Default for Columns {
    fn default() -> Self {
        Self::new(Column::DEFAULT.to_vec())
    }
}

impl std::ops::Deref for Columns {
    type Target = [Column];

    fn deref(&self) -> &[Column] {
        &self.known
    }
}

impl From<Vec<Column>> for Columns {
    fn from(columns: Vec<Column>) -> Self {
        Self::new(columns)
    }
}

impl Serialize for Columns {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.ids.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Columns {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Self::of_ids(read_ids(d)?))
    }
}

/// The column widths the user gave (in points); the other columns have their auto width. Stored as a table of the
/// columns' ids in lowercase (`name = 240.0`) in the order of those names; widths of columns this version does not
/// know are kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColumnWidths(BTreeMap<ColumnId, f32>);

impl ColumnWidths {
    pub fn get(&self, column: Column) -> Option<f32> {
        self.0.get(&column.id()).copied()
    }

    pub fn set(&mut self, column: Column, width: f32) {
        self.0.insert(column.id(), width);
    }

    /// Gives `column` its auto width again.
    pub fn remove(&mut self, column: Column) {
        self.0.remove(&column.id());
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
        let by_name: BTreeMap<Cow<'static, str>, f32> = self.0.iter().map(|(c, w)| (c.width_name(), *w)).collect();
        by_name.serialize(s)
    }
}

impl<'de> Deserialize<'de> for ColumnWidths {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<ColumnWidths, D::Error> {
        let by_name = BTreeMap::<String, f32>::deserialize(d)?;
        Ok(ColumnWidths(by_name.iter().filter_map(|(name, w)| Some((ColumnId::of_width_name(name)?, *w))).collect()))
    }
}

#[cfg(test)]
mod tests;
