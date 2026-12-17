//! The keyboard cursor of list widgets (navigation pane, command palette, popup menus, "Open with", the settings'
//! page list): Up / Down move one row, Page Up / Page Down one page, Home / End to the first / last row, the same
//! way everywhere. A widget turns its key into a [`Move`] and asks [`target`] for the new row.

use super::ForwardedKey;
use filemar_core::keys::Key;
use filemar_ui_base::keys::Pressed;
use gpui::{Keystroke, Pixels};

/// One cursor move.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Move {
    Prev,
    Next,
    PagePrev,
    PageNext,
    First,
    Last,
}

impl Move {
    /// The move of a key (Up, Page Down, …); `None` for every other key.
    pub(crate) fn of_key(key: Option<Key>) -> Option<Move> {
        Some(match key {
            Some(Key::ArrowUp) => Move::Prev,
            Some(Key::ArrowDown) => Move::Next,
            Some(Key::PageUp) => Move::PagePrev,
            Some(Key::PageDown) => Move::PageNext,
            Some(Key::Home) => Move::First,
            Some(Key::End) => Move::Last,
            _ => return None,
        })
    }

    /// The move of a key a text field passed on (Up, Page Down, …); `None` for Tab.
    pub(crate) fn of_forwarded(key: ForwardedKey) -> Option<Move> {
        Some(match key {
            ForwardedKey::Up => Move::Prev,
            ForwardedKey::Down => Move::Next,
            ForwardedKey::PageUp => Move::PagePrev,
            ForwardedKey::PageDown => Move::PageNext,
            ForwardedKey::Tab => return None,
        })
    }

    /// The move of a key pressed without modifiers (a modified key belongs to the commands).
    pub(crate) fn of_keystroke(keystroke: &Keystroke) -> Option<Move> {
        if keystroke.modifiers.modified() {
            return None;
        }
        Move::of_key(Key::of(keystroke))
    }

    fn forward(self) -> bool {
        matches!(self, Move::Next | Move::PageNext | Move::First)
    }
}

/// How a list's cursor moves.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rows {
    /// Number of rows.
    pub(crate) count: usize,
    /// Rows a page move goes (at least 1); see [`page_rows`].
    pub(crate) page: usize,
    /// Up on the first row goes to the last and Down on the last to the first (menus); page moves never wrap.
    pub(crate) wrap: bool,
}

impl Rows {
    /// A list that does not wrap, with every row selectable.
    pub(crate) fn new(count: usize, page: usize) -> Rows {
        Rows { count, page: page.max(1), wrap: false }
    }

    /// The row the cursor moves to from `current` (`None`: no row yet, then Down goes to the first row and Up to the
    /// last one). Rows `selectable` rejects (separators, headers) are passed over. `None` when no row can take the
    /// cursor; a move that would leave a list that does not wrap keeps the current row.
    pub(crate) fn target(self, current: Option<usize>, mv: Move, selectable: impl Fn(usize) -> bool) -> Option<usize> {
        let n = self.count;
        if n == 0 {
            return None;
        }
        let current = current.filter(|&c| c < n);
        let start = match (mv, current) {
            (Move::First, _) => 0,
            (Move::Last, _) => n - 1,
            (Move::Next, None) | (Move::PageNext, None) => 0,
            (Move::Prev, None) | (Move::PagePrev, None) => n - 1,
            (Move::Next, Some(c)) if c + 1 < n => c + 1,
            (Move::Next, Some(_)) if self.wrap => 0,
            (Move::Prev, Some(c)) if c > 0 => c - 1,
            (Move::Prev, Some(_)) if self.wrap => n - 1,
            (Move::Next | Move::Prev, Some(c)) => return Some(c),
            (Move::PageNext, Some(c)) => (c + self.page).min(n - 1),
            (Move::PagePrev, Some(c)) => c.saturating_sub(self.page),
        };
        let found = self.seek(start, mv.forward(), &selectable);
        match mv {
            // A page or end move that lands behind the last selectable row takes the nearest one before it.
            Move::PageNext | Move::PagePrev | Move::First | Move::Last => {
                found.or_else(|| self.seek(start, !mv.forward(), &selectable))
            }
            Move::Next | Move::Prev => found.or(current),
        }
    }

    /// The first selectable row from `start` on in one direction (around the end when the list wraps).
    fn seek(self, start: usize, forward: bool, selectable: &impl Fn(usize) -> bool) -> Option<usize> {
        let n = self.count;
        let steps = if self.wrap {
            n
        } else if forward {
            n - start
        } else {
            start + 1
        };
        (0..steps).map(|k| if forward { (start + k) % n } else { (start + n - k) % n }).find(|&i| selectable(i))
    }

    /// [`Rows::target`] with every row selectable.
    pub(crate) fn step(self, current: Option<usize>, mv: Move) -> Option<usize> {
        self.target(current, mv, |_| true)
    }
}

/// Rows a page move goes in a viewport `viewport` high with rows `row_height` high: one row less than fit, so the
/// row at the edge stays in view (Explorer). At least 1, also before the first layout.
pub(crate) fn page_rows(viewport: Pixels, row_height: f32) -> usize {
    let fit = (f32::from(viewport) / row_height.max(1.0)).floor() as usize;
    fit.saturating_sub(1).max(1)
}
