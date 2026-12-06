//! [`Sides`]: one value for each of the two compared things (folders, lists, files), `a` the first and `b` the
//! second, instead of tuples and two-element arrays read by position.

/// One value per side of a comparison.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Sides<T> {
    pub a: T,
    pub b: T,
}

impl<T> Sides<T> {
    pub const fn new(a: T, b: T) -> Self {
        Sides { a, b }
    }

    /// Both values by reference.
    pub fn as_ref(&self) -> Sides<&T> {
        Sides { a: &self.a, b: &self.b }
    }

    /// `f` applied to each side.
    pub fn map<U>(self, mut f: impl FnMut(T) -> U) -> Sides<U> {
        Sides { a: f(self.a), b: f(self.b) }
    }

    /// Each side with the same side of `other`.
    pub fn zip<U>(self, other: Sides<U>) -> Sides<(T, U)> {
        Sides { a: (self.a, other.a), b: (self.b, other.b) }
    }
}
