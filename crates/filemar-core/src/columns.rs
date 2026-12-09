//! The columns of the details view as far as the settings hold them: their stable id ([`ColumnId`]), their kinds,
//! the visible columns in order and the widths the user gave. What a column is lives in its description
//! (`filemar-view`'s columns); the stored forms keep every id, also of columns only a newer version describes.
//! A leaf below `settings` and `folder_view`; `settings` re-exports it.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// A column's stable id: its name in the stored looks, widths, sort orders and shortcuts ("Name", "Modified"). The
/// column widths store it in lowercase. Core names only the columns code needs by name; an id read from a file is
/// interned: one copy per distinct id for the process.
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
    const NAMED: [ColumnId; 6] = [Self::NAME, Self::SIZE, Self::MODIFIED, Self::CREATED, Self::ACCESSED, Self::CHANGED];
    /// The columns of fresh settings.
    const DEFAULT: [ColumnId; 5] = [Self::NAME, Self::MODIFIED, ColumnId("Type"), Self::SIZE, ColumnId("Status")];

    /// At most this many distinct ids are interned; any further one is left out as it is read.
    const MAX_INTERNED: usize = 64;

    /// The column named `id` (its stored name).
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }

    /// `id` as a column id: one of the constants without a copy, any other interned up to [`Self::MAX_INTERNED`]
    /// (`None` beyond). The copies are leaked, as an id is `Copy` and lives as long as the process.
    pub fn intern(id: &str) -> Option<Self> {
        if let Some(known) = Self::NAMED.into_iter().find(|c| c.0 == id) {
            return Some(known);
        }
        static IDS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
        let mut ids = IDS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(known) = ids.iter().find(|known| **known == id) {
            return Some(Self(known));
        }
        if ids.len() >= Self::MAX_INTERNED {
            return None;
        }
        let leaked: &'static str = Box::leak(id.to_owned().into_boxed_str());
        ids.push(leaked);
        Some(Self(leaked))
    }

    /// Whether `name` is this id in lowercase (its name in the stored widths).
    fn is_width_name(self, name: &str) -> bool {
        self.0.eq_ignore_ascii_case(name)
    }
}

impl Serialize for ColumnId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.0)
    }
}

/// An id beyond the interning bound reads as Name (a sort order's column).
impl<'de> Deserialize<'de> for ColumnId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let id = Cow::<'de, str>::deserialize(d)?;
        Ok(ColumnId::intern(&id).unwrap_or(ColumnId::NAME))
    }
}

/// A list of column ids as it is stored: an id beyond the interning bound is left out, any other kept.
fn read_ids<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<ColumnId>, D::Error> {
    let names = Vec::<Cow<'de, str>>::deserialize(d)?;
    Ok(names.iter().filter_map(|name| ColumnId::intern(name)).collect())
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

/// Visible columns of the details view in display order: each at most once, and Name always among them. Ids of
/// columns this version does not describe are kept in their place (and stored again); the views skip them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Columns(Vec<ColumnId>);

impl Columns {
    pub fn new(mut ids: Vec<ColumnId>) -> Self {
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
        Columns(ids)
    }

    /// Shows `column` at the end, or hides it; Name stays.
    pub fn set_shown(&mut self, column: ColumnId, shown: bool) {
        if shown {
            if !self.0.contains(&column) {
                self.0.push(column);
            }
        } else if column != ColumnId::NAME {
            self.0.retain(|&c| c != column);
        }
    }

    /// Moves `column` (shown or not) right before `before`, or to the end when `before` is `None` or not shown.
    pub fn place(&mut self, column: ColumnId, before: Option<ColumnId>) {
        self.0.retain(|&c| c != column);
        match before.and_then(|b| self.0.iter().position(|&c| c == b)) {
            Some(pos) => self.0.insert(pos, column),
            None => self.0.push(column),
        }
    }
}

impl Default for Columns {
    fn default() -> Self {
        Self::new(ColumnId::DEFAULT.to_vec())
    }
}

impl std::ops::Deref for Columns {
    type Target = [ColumnId];

    fn deref(&self) -> &[ColumnId] {
        &self.0
    }
}

impl From<Vec<ColumnId>> for Columns {
    fn from(columns: Vec<ColumnId>) -> Self {
        Self::new(columns)
    }
}

impl Serialize for Columns {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Columns {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Self::new(read_ids(d)?))
    }
}

/// The column widths the user gave (in points); the other columns have their auto width. Stored as a table of the
/// columns' ids in lowercase (`name = 240.0`) in the order of those names, and kept by those names: core does not
/// know which id a lowercase name stands for, so a column is found by its id regardless of case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColumnWidths(BTreeMap<String, f32>);

impl ColumnWidths {
    pub fn get(&self, column: ColumnId) -> Option<f32> {
        self.0.iter().find(|(name, _)| column.is_width_name(name)).map(|(_, w)| *w)
    }

    pub fn set(&mut self, column: ColumnId, width: f32) {
        self.0.insert(column.as_str().to_ascii_lowercase(), width);
    }

    /// Gives `column` its auto width again.
    pub fn remove(&mut self, column: ColumnId) {
        self.0.retain(|name, _| !column.is_width_name(name));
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
        self.0.serialize(s)
    }
}

impl<'de> Deserialize<'de> for ColumnWidths {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<ColumnWidths, D::Error> {
        let by_name = BTreeMap::<String, f32>::deserialize(d)?;
        Ok(ColumnWidths(by_name.into_iter().map(|(name, w)| (name.to_ascii_lowercase(), w)).collect()))
    }
}

#[cfg(test)]
mod tests;
