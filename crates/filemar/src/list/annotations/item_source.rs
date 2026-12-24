//! Where the items of the shown place lie, as its last read said ([`ItemSource`]): in the place itself, or – for the
//! virtual places – at paths of their own, read with them: the trash's entries, This PC's drives and the real paths
//! of a tag view's or a compare view's items, which lie in many folders.

use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_fs::path::LocalPath;
use filemar_platform::{ThisPcDrive, TrashEntry};

/// Where the items of the shown place lie, by item index (from the last read; an item added later lies in the place).
#[derive(Default)]
pub(in crate::list) enum ItemSource {
    /// In the shown place under their names (and, while search results are shown, below the searched folder).
    #[default]
    Place,
    /// The trash's entries: each item's id, original place and real path.
    Trash(ItemVec<TrashEntry>),
    /// This PC's drives with their display names.
    Drives(ItemVec<ThisPcDrive>),
    /// The real paths of a tag view's or a compare view's items.
    RealPaths(ItemVec<LocalPath>),
}

/// Where one item lies, by its [`ItemSource`].
#[derive(Clone, Copy)]
pub(in crate::list) enum SourceItem<'a> {
    /// In the shown place (or below the searched folder).
    InPlace,
    Trash(&'a TrashEntry),
    Drive(&'a ThisPcDrive),
    Real(&'a LocalPath),
}

impl ItemSource {
    /// Where item `i` lies.
    pub(in crate::list) fn item(&self, i: ItemIx) -> SourceItem<'_> {
        let item = match self {
            ItemSource::Place => None,
            ItemSource::Trash(entries) => entries.get(i).map(SourceItem::Trash),
            ItemSource::Drives(drives) => drives.get(i).map(SourceItem::Drive),
            ItemSource::RealPaths(paths) => paths.get(i).map(SourceItem::Real),
        };
        item.unwrap_or(SourceItem::InPlace)
    }

    /// The items that lie at real paths of their own (a tag or compare view's).
    pub(in crate::list) fn real_items(&self) -> impl Iterator<Item = ItemIx> + use<> {
        let paths = match self {
            ItemSource::RealPaths(paths) => Some(paths.ixs()),
            ItemSource::Place | ItemSource::Trash(_) | ItemSource::Drives(_) => None,
        };
        paths.into_iter().flatten()
    }

    /// Heap bytes it keeps (for the memory budget).
    pub(in crate::list) fn heap_bytes(&self) -> usize {
        match self {
            ItemSource::Place => 0,
            ItemSource::Trash(entries) => {
                let original = |e: &TrashEntry| e.original.as_ref().map_or(0, |path| path.as_os_str().len());
                let texts = entries.iter().map(|e| e.id.as_os_str().len() + e.name.len() + original(e));
                entries.capacity() * size_of::<TrashEntry>() + texts.sum::<usize>()
            }
            ItemSource::Drives(drives) => {
                let texts = drives.iter().map(|d| d.root.as_os_str().len() + d.label.len());
                drives.capacity() * size_of::<ThisPcDrive>() + texts.sum::<usize>()
            }
            ItemSource::RealPaths(paths) => {
                paths.capacity() * size_of::<LocalPath>() + paths.iter().map(|p| p.as_os_str().len()).sum::<usize>()
            }
        }
    }
}
