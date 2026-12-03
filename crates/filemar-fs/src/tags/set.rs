//! `TagSet`: the tags of an item as positions in the tag list, as sorting and grouping by tags use them.

/// The tags of an item: the positions in the tag list (only the first 64 tags of the list have one) of the tags it
/// carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TagSet(u64);

impl TagSet {
    pub const EMPTY: TagSet = TagSet(0);

    /// The set whose bit `n` stands for the tag at position `n` of the tag list.
    pub const fn from_bits(bits: u64) -> Self {
        TagSet(bits)
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The position of the set's first tag in the tag list.
    pub const fn first(self) -> Option<u8> {
        if self.is_empty() { None } else { Some(self.0.trailing_zeros() as u8) }
    }

    /// The sort rank of an item with these tags (smaller first): items carrying the first tag of the list come
    /// first, among them by the following tags; the empty set ranks after every other.
    pub const fn rank(self) -> u64 {
        !self.0.reverse_bits()
    }
}
