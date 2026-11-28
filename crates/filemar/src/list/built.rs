//! A table a view builds from the list's items (which item a node, row or station stands for), kept with the key it
//! was built for. Paint builds it again when the key changed; input handlers and tooltips read it only through
//! [`Built::get`] with the key of now, so between a change of the items and the next paint they get nothing and do
//! nothing, instead of acting on whichever item now has an old index.

use super::content::IndexStamp;
use super::core::ListCore;

/// What a table of the shown items depends on: what an item index means, and which items are shown in which order.
/// Not what the items hold (sizes, dates): that changes in place without changing which item an index names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::list) struct ViewStamp {
    pub(crate) index: IndexStamp,
    pub(crate) view: u64,
}

impl ListCore {
    /// What the shown items are now.
    pub(in crate::list) fn view_stamp(&self) -> ViewStamp {
        ViewStamp { index: self.index_stamp(), view: self.view_version }
    }
}

/// A table `T` built for key `K` (an [`IndexStamp`] or [`ViewStamp`], with the view's own parts such as its tree).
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
    pub(super) fn get(&self, key: K) -> Option<&T> {
        (self.key == Some(key)).then_some(&self.table)
    }

    /// What the table was built for.
    pub(super) fn key(&self) -> Option<K> {
        self.key
    }

    /// The table to build again for `key`, keeping its storage; `None` while it still fits.
    pub(super) fn rebuild(&mut self, key: K) -> Option<&mut T> {
        if self.key == Some(key) {
            return None;
        }
        self.key = Some(key);
        Some(&mut self.table)
    }

    /// The table to build for `key`, also when it was built for it already (it depends on more than the key).
    pub(super) fn build(&mut self, key: K) -> &mut T {
        self.key = Some(key);
        &mut self.table
    }

    /// Sets the table built for `key`.
    pub(super) fn set(&mut self, key: K, table: T) {
        (self.key, self.table) = (Some(key), table);
    }

    /// Lets the table go stale: reads get nothing until it is built again.
    pub(super) fn forget(&mut self) {
        self.key = None;
    }
}
