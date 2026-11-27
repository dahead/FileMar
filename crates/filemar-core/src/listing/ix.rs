//! The typed index of an item in a [`super::Listing`].

/// Index of an item in one [`super::Listing`]: the position of its [`super::FileItem`], which never moves while the
/// listing lives (sorting and filtering reorder vectors of these). An index means nothing for another listing, so
/// whatever keeps one past a reload must also keep the stamp of the listing it belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct ItemIx(u32);

impl ItemIx {
    pub const fn new(i: u32) -> Self {
        Self(i)
    }

    /// From a position in the listing's items (listings never hold more than `u32::MAX` items).
    pub const fn from_usize(i: usize) -> Self {
        Self(i as u32)
    }

    pub const fn as_u32(self) -> u32 {
        self.0
    }

    /// The position in the listing's items, also used for side tables kept by item index (tags, ranks, sizes).
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}
