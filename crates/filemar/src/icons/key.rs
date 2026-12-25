//! Cache keys: 64-bit hashes with the kind of entry packed into their low 4 bits, so per-folder entries and
//! thumbnails can be told apart without a lookup.

use std::hash::{DefaultHasher, Hash as _, Hasher};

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

    /// The key of the image of `self` made at `px` pixels.
    fn at(self, px: u32) -> CacheKey {
        let mut h = DefaultHasher::new();
        (self, px).hash(&mut h);
        CacheKey((h.finish() & !0xF) | (self.0 & 0xF))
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

/// An image the cache makes: what it shows (its key without a size) and the size in pixels it is asked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SizedImage {
    pub(super) subject: CacheKey,
    px: u32,
}

impl SizedImage {
    pub(super) fn new(subject: CacheKey, px: u32) -> SizedImage {
        SizedImage { subject, px }
    }

    pub(super) fn key(self) -> CacheKey {
        self.subject.at(self.px)
    }

    /// The one of `sizes` that suits this size best: the smallest larger one, else the largest.
    pub(super) fn nearest(self, sizes: &[SizedImage]) -> Option<SizedImage> {
        let larger = sizes.iter().filter(|size| size.px >= self.px).min_by_key(|size| size.px);
        larger.or_else(|| sizes.iter().max_by_key(|size| size.px)).copied()
    }

    /// How much this image is enlarged to stand in for `other`, the same at another size; `None` where it would show
    /// as a blur.
    pub(super) fn scale_to(self, other: SizedImage) -> Option<f32> {
        /// An image enlarged further than this looks blurred.
        const MOST: f32 = 2.0;
        let scale = other.px as f32 / self.px.max(1) as f32;
        (scale <= MOST).then_some(scale)
    }

    /// Whether an image `longer` pixels on its longer side fills the size it was asked at (a small picture is not
    /// enlarged to it).
    pub(super) fn is_filled_by(self, longer: u32) -> bool {
        longer >= self.px
    }
}
