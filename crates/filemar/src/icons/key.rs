//! Cache keys: 64-bit hashes with the kind of entry in their low 4 bits, so per-folder entries and thumbnails can be
//! told apart without a lookup.

use std::hash::{DefaultHasher, Hasher};

pub(super) const KIND_TYPE: u64 = 1;
pub(super) const KIND_ITEM: u64 = 2;
pub(super) const KIND_THUMB: u64 = 3;
pub(super) const KIND_FOLDER: u64 = 4;
pub(super) const KIND_NAME: u64 = 5;
pub(super) const KIND_PLACE: u64 = 6;

/// An item icon or a thumbnail: keyed by folder and name.
pub(super) fn is_per_folder(key: u64) -> bool {
    matches!(key & 0xF, KIND_ITEM | KIND_THUMB)
}

pub(super) fn is_thumbnail(key: u64) -> bool {
    key & 0xF == KIND_THUMB
}

/// The key of kind `kind` hashed from what `add` feeds the hasher.
pub(super) fn hash_key(kind: u64, add: impl FnOnce(&mut DefaultHasher)) -> u64 {
    let mut h = DefaultHasher::new();
    add(&mut h);
    (h.finish() & !0xF) | kind
}
