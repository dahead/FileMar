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

/// A table with one entry per item of one [`super::Listing`], indexed by [`ItemIx`]: entry `i` belongs to item `i`.
/// Like the index itself, it means nothing for another listing.
#[derive(Debug, PartialEq, Eq)]
pub struct ItemVec<T>(Vec<T>);

/// By hand: an empty table for entries of any type.
impl<T> Default for ItemVec<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// By hand: `clone_from` reuses the allocation (the selection copies its band start on every pointer move).
impl<T: Clone> Clone for ItemVec<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }

    fn clone_from(&mut self, source: &Self) {
        self.0.clone_from(&source.0);
    }
}

impl<T> ItemVec<T> {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self(Vec::with_capacity(capacity))
    }

    /// A table whose entry `k` belongs to item `k` (built in step with the listing's items).
    pub fn from_vec(entries: Vec<T>) -> Self {
        Self(entries)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// The index of every entry, in order.
    pub fn ixs(&self) -> impl Iterator<Item = ItemIx> + use<T> {
        (0..self.0.len()).map(ItemIx::from_usize)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.0.capacity()
    }

    pub fn get(&self, i: ItemIx) -> Option<&T> {
        self.0.get(i.as_usize())
    }

    pub fn get_mut(&mut self, i: ItemIx) -> Option<&mut T> {
        self.0.get_mut(i.as_usize())
    }

    /// The entry of the item pushed next onto the listing.
    pub fn push(&mut self, entry: T) {
        self.0.push(entry);
    }

    /// The entries of the items of a listing appended to this one (`Listing::append`).
    pub fn append(&mut self, other: ItemVec<T>) {
        let mut other = other.0;
        self.0.append(&mut other);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.0.iter()
    }

    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.0.iter_mut()
    }
}

impl<T: Clone> ItemVec<T> {
    /// `len` entries of `value`.
    pub fn filled(len: usize, value: T) -> Self {
        Self(vec![value; len])
    }

    pub fn resize(&mut self, len: usize, value: T) {
        self.0.resize(len, value);
    }

    pub fn fill(&mut self, value: T) {
        self.0.fill(value);
    }
}

impl<T> std::ops::Index<ItemIx> for ItemVec<T> {
    type Output = T;

    fn index(&self, i: ItemIx) -> &T {
        &self.0[i.as_usize()]
    }
}

impl<T> std::ops::IndexMut<ItemIx> for ItemVec<T> {
    fn index_mut(&mut self, i: ItemIx) -> &mut T {
        &mut self.0[i.as_usize()]
    }
}

/// Collects entries in item order: the `k`-th belongs to item `k`.
impl<T> FromIterator<T> for ItemVec<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl<T> IntoIterator for ItemVec<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, T> IntoIterator for &'a ItemVec<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}
