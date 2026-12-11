//! The extensions of one listing, interned ([`Extensions`], [`ExtId`]): a folder has few distinct extensions, so
//! sorting and grouping by type compare small integers instead of text, and tables by extension ([`ExtTable`]) are
//! dense vectors.

use super::file_type::Ext;
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::ops::{Index, IndexMut};

/// An extension interned in one listing's [`Extensions`]. Like an item index, it means nothing for another listing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExtId(NonZeroU32);

impl ExtId {
    /// The id of the extension at `position` in [`Extensions`] (a listing never holds more than `u32::MAX` items,
    /// so never more extensions).
    fn at(position: usize) -> ExtId {
        ExtId(NonZeroU32::MIN.saturating_add(position as u32))
    }

    fn position(self) -> usize {
        self.0.get() as usize - 1
    }
}

#[derive(Clone, Debug, Default)]
pub struct Extensions {
    /// By id ([`ExtId::position`]).
    exts: Vec<Ext>,
    ids: HashMap<Ext, ExtId>,
}

impl Extensions {
    /// The id of the extension `lower` (case-folded, not empty). Allocates only for an extension not seen before.
    pub(super) fn intern(&mut self, lower: &str) -> ExtId {
        if let Some(&id) = self.ids.get(lower) {
            return id;
        }
        self.add(Ext::from_lower(lower))
    }

    fn intern_ext(&mut self, ext: &Ext) -> ExtId {
        match self.ids.get(ext) {
            Some(&id) => id,
            None => self.add(ext.clone()),
        }
    }

    fn add(&mut self, ext: Ext) -> ExtId {
        let id = ExtId::at(self.exts.len());
        self.ids.insert(ext.clone(), id);
        self.exts.push(ext);
        id
    }

    /// The extension `id` stands for; `None` for an id of another listing.
    pub fn get(&self, id: ExtId) -> Option<&Ext> {
        self.exts.get(id.position())
    }

    /// The id of `ext`, if a file of the listing has it.
    pub fn find(&self, ext: &Ext) -> Option<ExtId> {
        self.ids.get(ext).copied()
    }

    /// How many distinct extensions the listing's files have.
    pub fn len(&self) -> usize {
        self.exts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.exts.is_empty()
    }

    /// Every extension with its id, in the order they were first seen.
    pub fn iter(&self) -> impl Iterator<Item = (ExtId, &Ext)> {
        self.exts.iter().enumerate().map(|(position, ext)| (ExtId::at(position), ext))
    }

    /// A table with `fill` for every extension and for none.
    pub fn table<T: Clone>(&self, fill: T) -> ExtTable<T> {
        ExtTable(vec![fill; self.exts.len() + 1])
    }

    /// Adds all extensions of `other`; returns where each of `other`'s ids went in `self`.
    pub(super) fn merge(&mut self, other: &Extensions) -> ExtTable<Option<ExtId>> {
        let mut map = other.table(None);
        for (id, ext) in other.iter() {
            map[Some(id)] = Some(self.intern_ext(ext));
        }
        map
    }

    /// The alphabetical rank of each extension: comparing ranks orders extensions by their text, files without one
    /// first.
    pub fn ranks(&self) -> ExtTable<u32> {
        let mut order: Vec<ExtId> = self.iter().map(|(id, _)| id).collect();
        order.sort_unstable_by(|&a, &b| self.exts[a.position()].cmp(&self.exts[b.position()]));
        let mut ranks = self.table(0);
        for (rank, id) in order.into_iter().enumerate() {
            ranks[Some(id)] = rank as u32 + 1;
        }
        ranks
    }
}

/// A table with one entry per extension of one listing's [`Extensions`] and one for files without an extension,
/// indexed by the extension id an item has (`Option<ExtId>`). Like the ids, it means nothing for another listing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtTable<T>(Vec<T>);

impl<T> ExtTable<T> {
    /// It has an entry for every extension of `exts`.
    pub fn fits(&self, exts: &Extensions) -> bool {
        self.0.len() == exts.len() + 1
    }

    /// Every entry with its extension id: files without an extension first.
    pub fn iter(&self) -> impl Iterator<Item = (Option<ExtId>, &T)> {
        self.0.iter().enumerate().map(|(slot, entry)| (slot.checked_sub(1).map(ExtId::at), entry))
    }
}

fn slot(id: Option<ExtId>) -> usize {
    id.map_or(0, |id| id.position() + 1)
}

impl<T> Index<Option<ExtId>> for ExtTable<T> {
    type Output = T;

    fn index(&self, id: Option<ExtId>) -> &T {
        &self.0[slot(id)]
    }
}

impl<T> IndexMut<Option<ExtId>> for ExtTable<T> {
    fn index_mut(&mut self, id: Option<ExtId>) -> &mut T {
        &mut self.0[slot(id)]
    }
}
