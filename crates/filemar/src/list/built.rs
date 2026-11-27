//! A table a view builds from the list's items (which item a node, row or station stands for), kept with the key it
//! was built for. Paint builds it again when the key changed; input handlers and tooltips read it only through
//! [`Built::get`] with the key of now, so between a change of the items and the next paint they get nothing and do
//! nothing, instead of acting on whichever item now has an old index.

use super::content::IndexStamp;
use super::core::ListCore;

/// What a table built from the items depends on: what an item index means, what the items are, and which are shown
/// in which order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::list) struct ItemsStamp {
    pub index: IndexStamp,
    pub content: u64,
    pub view: u64,
}

impl ListCore {
    /// What the items and the shown order are now.
    pub(in crate::list) fn items_stamp(&self) -> ItemsStamp {
        ItemsStamp { index: self.index_stamp(), content: self.content_version, view: self.view_version }
    }
}

/// A table `T` built for key `K` (an [`IndexStamp`] or [`ItemsStamp`], with the view's own parts such as its tree).
pub(in crate::list) struct Built<K, T> {
    key: Option<K>,
    table: T,
}

impl<K, T: Default> Default for Built<K, T> {
    fn default() -> Self {
        Self { key: None, table: T::default() }
    }
}

impl<K: Copy + PartialEq, T> Built<K, T> {
    /// The table, if it was built for `key`.
    pub fn get(&self, key: K) -> Option<&T> {
        (self.key == Some(key)).then_some(&self.table)
    }

    /// What the table was built for.
    pub fn key(&self) -> Option<K> {
        self.key
    }

    /// The table to build again for `key`, keeping its storage; `None` while it still fits.
    pub fn rebuild(&mut self, key: K) -> Option<&mut T> {
        if self.key == Some(key) {
            return None;
        }
        self.key = Some(key);
        Some(&mut self.table)
    }

    /// Sets the table built for `key`.
    pub fn set(&mut self, key: K, table: T) {
        (self.key, self.table) = (Some(key), table);
    }

    /// Lets the table go stale: reads get nothing until it is built again.
    pub fn forget(&mut self) {
        self.key = None;
    }
}
