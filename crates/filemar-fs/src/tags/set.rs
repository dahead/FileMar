//! `TagBit`: the place of a tag among the first [`TagBit::COUNT`] tags of the tag list; `TagSet`: the tags of an
//! item as such places, as sorting, grouping, filtering and the tag dots use them.

/// The position of a tag in the tag list, for the first [`TagBit::COUNT`] tags (the ones lists show).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TagBit(u8);

impl TagBit {
    /// How many tags of the list have a bit.
    pub const COUNT: usize = u64::BITS as usize;

    /// The bit of the tag at `position` of the tag list; `None` beyond the first [`TagBit::COUNT`].
    pub const fn at(position: usize) -> Option<TagBit> {
        if position < Self::COUNT { Some(TagBit(position as u8)) } else { None }
    }

    /// The tag's position in the tag list.
    pub const fn position(self) -> usize {
        self.0 as usize
    }

    /// The bits of the first `len` tags of the list, in list order.
    pub fn first(len: usize) -> impl Iterator<Item = TagBit> {
        (0..len.min(Self::COUNT)).map(|p| TagBit(p as u8))
    }

    const fn mask(self) -> u64 {
        1 << self.0
    }
}

/// The tags of an item by their [`TagBit`]s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TagSet(u64);

impl TagSet {
    pub const EMPTY: TagSet = TagSet(0);

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn len(self) -> usize {
        self.0.count_ones() as usize
    }

    pub const fn contains(self, bit: TagBit) -> bool {
        self.0 & bit.mask() != 0
    }

    /// The set with `bit` added.
    #[must_use]
    pub const fn with(self, bit: TagBit) -> TagSet {
        TagSet(self.0 | bit.mask())
    }

    /// The set's first tag in tag list order.
    pub const fn first(self) -> Option<TagBit> {
        if self.is_empty() { None } else { Some(TagBit(self.0.trailing_zeros() as u8)) }
    }

    /// The set's tags in tag list order.
    pub fn iter(self) -> impl Iterator<Item = TagBit> {
        let mut rest = self.0;
        std::iter::from_fn(move || {
            let bit = TagSet(rest).first()?;
            rest &= rest - 1;
            Some(bit)
        })
    }

    /// The sort rank of an item with these tags (smaller first): items carrying the first tag of the list come
    /// first, among them by the following tags; the empty set ranks after every other.
    pub const fn rank(self) -> u64 {
        !self.0.reverse_bits()
    }
}

impl FromIterator<TagBit> for TagSet {
    fn from_iter<I: IntoIterator<Item = TagBit>>(bits: I) -> Self {
        bits.into_iter().fold(TagSet::EMPTY, TagSet::with)
    }
}
