//! A directory entry as an operation sees it: its kind, size, times and the local metadata where there is one.

use crate::listing::meta_from_std;
use crate::listing::{ItemKind, ItemMeta};
use crate::path::NameShape;
use crate::time::Timestamp;
use std::fs::Metadata;

/// What an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    /// A symbolic link or junction, also to a folder.
    Link,
    /// A pipe, socket or device.
    Special,
}

/// What a file system says about one item (of the item itself, not of a link's target).
#[derive(Clone, Debug)]
pub struct Entry(Repr);

#[derive(Clone, Debug)]
enum Repr {
    Local(Metadata),
    Remote(ItemMeta),
}

impl EntryKind {
    /// Whether the item's name has an extension to keep apart: every name but a folder's.
    pub fn name_shape(self) -> NameShape {
        match self {
            EntryKind::Dir => NameShape::Whole,
            EntryKind::File | EntryKind::Link | EntryKind::Special => NameShape::File,
        }
    }
}

impl Entry {
    pub fn local(meta: Metadata) -> Entry {
        Entry(Repr::Local(meta))
    }

    pub fn remote(meta: ItemMeta) -> Entry {
        Entry(Repr::Remote(meta))
    }

    pub fn kind(&self) -> EntryKind {
        match &self.0 {
            Repr::Local(m) if m.file_type().is_symlink() => EntryKind::Link,
            Repr::Local(m) if m.is_dir() => EntryKind::Dir,
            Repr::Local(m) if m.is_file() => EntryKind::File,
            Repr::Local(_) => EntryKind::Special,
            Repr::Remote(m) => match m.kind {
                ItemKind::Link { .. } => EntryKind::Link,
                ItemKind::Folder => EntryKind::Dir,
                ItemKind::File => EntryKind::File,
            },
        }
    }

    /// A folder to walk into (not a link to one).
    pub fn is_dir(&self) -> bool {
        self.kind() == EntryKind::Dir
    }

    /// Bytes (the length the file system reports, also for folders and links).
    pub fn size(&self) -> u64 {
        match &self.0 {
            Repr::Local(m) => m.len(),
            Repr::Remote(m) => m.size,
        }
    }

    /// The bytes a copy of the item moves: a file's length; none for a folder, and none for a link on this computer
    /// (copied as a link); a link on a server is copied as its target, whose length the server reports for it.
    pub fn bytes(&self) -> u64 {
        match (self.kind(), &self.0) {
            (EntryKind::Dir, _) | (EntryKind::Link, Repr::Local(_)) => 0,
            (EntryKind::File | EntryKind::Special, _) | (EntryKind::Link, Repr::Remote(_)) => self.size(),
        }
    }

    /// Last modified.
    pub fn modified(&self) -> Option<Timestamp> {
        match &self.0 {
            Repr::Local(m) => m.modified().ok().and_then(Timestamp::from_system),
            Repr::Remote(m) => m.modified,
        }
    }

    /// As a list shows it (for a conflict).
    pub fn item_meta(&self) -> ItemMeta {
        match &self.0 {
            Repr::Local(m) => meta_from_std(m),
            Repr::Remote(m) => *m,
        }
    }

    /// The local metadata ([`Files`](crate::vfs::Files) takes it); `None` on a server.
    pub fn std(&self) -> Option<&Metadata> {
        match &self.0 {
            Repr::Local(m) => Some(m),
            Repr::Remote(_) => None,
        }
    }
}
