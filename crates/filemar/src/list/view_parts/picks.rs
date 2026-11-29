//! The keyboard's place in a view (`C`), what a Shift click or key extends from (`A`), and the list's cursor item
//! the view last followed (a change of it moves the view's cursor).

use filemar_fs::listing::ItemIx;

pub(in crate::list) struct Picks<C, A = C> {
    cursor: Option<C>,
    anchor: Option<A>,
    seen_cursor: Option<ItemIx>,
}

impl<C, A> Default for Picks<C, A> {
    fn default() -> Self {
        Self { cursor: None, anchor: None, seen_cursor: None }
    }
}

impl<C: Copy + PartialEq, A> Picks<C, A> {
    pub(in crate::list) fn cursor(&self) -> Option<C> {
        self.cursor
    }

    pub(in crate::list) fn is_cursor(&self, spot: C) -> bool {
        self.cursor == Some(spot)
    }

    pub(in crate::list) fn set_cursor(&mut self, cursor: Option<C>) {
        self.cursor = cursor;
    }

    pub(in crate::list) fn anchor(&self) -> Option<&A> {
        self.anchor.as_ref()
    }

    pub(in crate::list) fn set_anchor(&mut self, anchor: Option<A>) {
        self.anchor = anchor;
    }

    /// Whether the list's cursor item moved since the view last followed it; remembers `now` either way.
    pub(in crate::list) fn follow(&mut self, now: Option<ItemIx>) -> bool {
        std::mem::replace(&mut self.seen_cursor, now) != now
    }

    /// Remembers `now` as the list's cursor item the view follows.
    pub(in crate::list) fn mark_seen(&mut self, now: Option<ItemIx>) {
        self.seen_cursor = now;
    }

    /// Forgets the cursor, the anchor and the followed item (another folder).
    pub(in crate::list) fn clear(&mut self) {
        (self.cursor, self.anchor, self.seen_cursor) = (None, None, None);
    }
}
