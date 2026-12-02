//! What a change of one of the list's parts asks of the list as a whole: sort the shown order again, build it again,
//! repaint. The parts answer with [`Effects`] instead of deciding the follow-up at each call site; the list carries
//! them out in one place ([`FileList::reshape`], [`FileList::apply`]).

use super::FileList;
use gpui::Context;
use std::ops::{BitOr, BitOrAssign};

/// The follow-ups a change needs; combine them with `|`.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
#[must_use = "the list has to carry out the effects (`FileList::reshape` or `FileList::apply`)"]
pub(in crate::list) struct Effects(u8);

impl Effects {
    /// Nothing to do.
    pub(in crate::list) const NONE: Self = Self(0);
    /// Build the shown items again from the sorted order (filters, groups).
    pub(in crate::list) const REBUILD: Self = Self(1);
    /// Sort the order again, which builds the shown items again too.
    pub(in crate::list) const RESORT: Self = Self(2);
    /// Repaint the list (and let the window check its bars).
    pub(in crate::list) const NOTIFY: Self = Self(4);

    /// `then` when `cond` holds, else nothing.
    pub(in crate::list) fn when(cond: bool, then: Self) -> Self {
        if cond { then } else { Self::NONE }
    }

    pub(in crate::list) fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl BitOr for Effects {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for Effects {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl FileList {
    /// Carries out the shown order's part of `fx` (sort or build again); a repaint is left to the caller.
    pub(in crate::list) fn reshape(&mut self, fx: Effects) {
        if fx.contains(Effects::RESORT) {
            self.resort();
        } else if fx.contains(Effects::REBUILD) {
            self.rebuild_view();
        }
    }

    /// Carries out `fx`, repaint included.
    pub(in crate::list) fn apply(&mut self, fx: Effects, cx: &mut Context<Self>) {
        self.reshape(fx);
        if fx.contains(Effects::NOTIFY) {
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Effects;

    #[test]
    fn combines_and_tests_flags() {
        let fx = Effects::REBUILD | Effects::NOTIFY;
        assert!(fx.contains(Effects::REBUILD));
        assert!(fx.contains(Effects::NOTIFY));
        assert!(!fx.contains(Effects::RESORT));
        assert!(fx.contains(Effects::NONE));
        let mut acc = Effects::NONE;
        acc |= Effects::RESORT;
        assert_eq!(acc, Effects::RESORT);
    }

    #[test]
    fn when_is_conditional() {
        assert_eq!(Effects::when(true, Effects::RESORT), Effects::RESORT);
        assert_eq!(Effects::when(false, Effects::RESORT), Effects::NONE);
    }
}
