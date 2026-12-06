//! Cache keys: 64-bit hashes with the kind of entry packed into their low 4 bits, so per-folder entries and
//! thumbnails can be told apart without a lookup.

use std::hash::{DefaultHasher, Hasher};

/// What a cache entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyKind {
    /// A file type's icon.
    Type,
    /// The icon of a custom command's program.
    Program,
    /// The icon of one file (programs, shortcuts, folders with an icon of their own).
    Item,
    Thumb,
    /// The folder icon in a color.
    Folder,
    /// A file type's name.
    Name,
    Place,
}

impl KeyKind {
    /// The kind's number in a key's low 4 bits.
    const fn bits(self) -> u64 {
        match self {
            KeyKind::Type => 1,
            KeyKind::Item => 2,
            KeyKind::Thumb => 3,
            KeyKind::Folder => 4,
            KeyKind::Name => 5,
            KeyKind::Place => 6,
            KeyKind::Program => 7,
        }
    }
}

/// The key of a cache entry: a hash of what it shows, with its [`KeyKind`] in the low 4 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct CacheKey(u64);

impl CacheKey {
    /// The key of kind `kind` hashed from what `add` feeds the hasher.
    pub(super) fn new(kind: KeyKind, add: impl FnOnce(&mut DefaultHasher)) -> CacheKey {
        let mut h = DefaultHasher::new();
        add(&mut h);
        CacheKey((h.finish() & !0xF) | kind.bits())
    }

    fn is(self, kind: KeyKind) -> bool {
        self.0 & 0xF == kind.bits()
    }

    /// An item icon or a thumbnail: keyed by folder and name.
    pub(super) fn is_per_folder(self) -> bool {
        self.is(KeyKind::Item) || self.is(KeyKind::Thumb)
    }

    pub(super) fn is_thumbnail(self) -> bool {
        self.is(KeyKind::Thumb)
    }
}
