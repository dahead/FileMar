//! The keyboard cursor of list widgets (popup menus, and any list an application draws itself): Up / Down move one
//! row, Page Up / Page Down one page, Home / End to the first / last row, the same way everywhere. A widget turns
//! the key into a [`Move`] and asks its [`Rows`] for the new row.

use gpui::{Keystroke, Pixels};

/// One move of the cursor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Move {
    Prev,
    Next,
    PagePrev,
    PageNext,
    First,
    Last,
}

impl Move {
    /// The move of a key pressed without modifiers (Up, Page Down, …); `None` for every other key, and for a key
    /// pressed with a modifier, which belongs to the application's commands.
    pub fn of_keystroke(keystroke: &Keystroke) -> Option<Move> {
        if keystroke.modifiers.modified() {
            return None;
        }
        Some(match keystroke.key.as_str() {
            "up" => Move::Prev,
            "down" => Move::Next,
            "pageup" => Move::PagePrev,
            "pagedown" => Move::PageNext,
            "home" => Move::First,
            "end" => Move::Last,
            _ => return None,
        })
    }

    /// Whether the move goes toward the end of the list.
    fn forward(self) -> bool {
        match self {
            Move::Next | Move::PageNext | Move::First => true,
            Move::Prev | Move::PagePrev | Move::Last => false,
        }
    }
}

/// How a list's cursor moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rows {
    count: usize,
    /// Rows a page move goes, at least 1.
    page: usize,
    /// Up on the first row goes to the last and Down on the last to the first (menus); page moves never wrap.
    wrap: bool,
}

impl Rows {
    /// `count` rows, `page` of them in a page move (see [`page_rows`]), the cursor stopping at either end.
    pub fn new(count: usize, page: usize) -> Rows {
        Rows {
            count,
            page: page.max(1),
            wrap: false,
        }
    }

    /// `count` rows, `page` of them in a page move, Up and Down going around at either end (menus).
    pub fn wrapping(count: usize, page: usize) -> Rows {
        Rows {
            wrap: true,
            ..Rows::new(count, page)
        }
    }

    /// The row the cursor moves to from `current` (`None`: no row yet, then Down goes to the first row and Up to the
    /// last one). Rows `selectable` rejects (separators, headers) are passed over. `None` when no row can take the
    /// cursor; a move that would leave a list that does not wrap keeps the current row.
    pub fn target(
        self,
        current: Option<usize>,
        mv: Move,
        selectable: impl Fn(usize) -> bool,
    ) -> Option<usize> {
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

    /// [`Rows::target`] with every row selectable.
    pub fn step(self, current: Option<usize>, mv: Move) -> Option<usize> {
        self.target(current, mv, |_| true)
    }

    /// The first selectable row from `start` on in one direction (around the end when the list wraps).
    fn seek(
        self,
        start: usize,
        forward: bool,
        selectable: &impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let n = self.count;
        let steps = if self.wrap {
            n
        } else if forward {
            n - start
        } else {
            start + 1
        };
        (0..steps)
            .map(|k| {
                if forward {
                    (start + k) % n
                } else {
                    (start + n - k) % n
                }
            })
            .find(|&i| selectable(i))
    }
}

/// Rows a page move goes in a viewport `viewport` high with rows `row_height` high: one row less than fit, so the
/// row at the edge stays in view. At least 1, also before the first layout.
pub fn page_rows(viewport: Pixels, row_height: Pixels) -> usize {
    let fit = (f32::from(viewport) / f32::from(row_height).max(1.)).floor() as usize;
    fit.saturating_sub(1).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::px;

    #[test]
    fn keys_without_modifiers_move_the_cursor() {
        let mv = |key: &'static str| {
            Move::of_keystroke(&Keystroke::parse(key).expect("a valid keystroke"))
        };
        assert_eq!(mv("down"), Some(Move::Next));
        assert_eq!(mv("pageup"), Some(Move::PagePrev));
        assert_eq!(mv("end"), Some(Move::Last));
        assert_eq!(mv("ctrl-down"), None);
        assert_eq!(mv("a"), None);
    }

    #[test]
    fn a_list_that_does_not_wrap_stops_at_its_ends() {
        let rows = Rows::new(5, 2);
        assert_eq!(rows.step(Some(4), Move::Next), Some(4));
        assert_eq!(rows.step(Some(0), Move::Prev), Some(0));
        assert_eq!(rows.step(None, Move::Next), Some(0));
        assert_eq!(rows.step(None, Move::Prev), Some(4));
    }

    #[test]
    fn a_wrapping_list_goes_around_but_page_moves_do_not() {
        let rows = Rows::wrapping(5, 2);
        assert_eq!(rows.step(Some(4), Move::Next), Some(0));
        assert_eq!(rows.step(Some(0), Move::Prev), Some(4));
        assert_eq!(rows.step(Some(4), Move::PageNext), Some(4));
    }

    #[test]
    fn rows_that_cannot_be_chosen_are_passed_over() {
        let rows = Rows::wrapping(5, 2);
        let selectable = |i: usize| i != 1 && i != 2;
        assert_eq!(rows.target(Some(0), Move::Next, selectable), Some(3));
        assert_eq!(rows.target(Some(3), Move::Prev, selectable), Some(0));
    }

    #[test]
    fn an_end_move_behind_the_last_selectable_row_takes_the_nearest_before_it() {
        let rows = Rows::new(5, 2);
        assert_eq!(rows.target(None, Move::Last, |i| i < 3), Some(2));
        assert_eq!(rows.target(Some(0), Move::PageNext, |i| i < 2), Some(1));
    }

    #[test]
    fn a_list_without_selectable_rows_has_no_cursor() {
        assert_eq!(Rows::new(3, 1).target(None, Move::Next, |_| false), None);
        assert_eq!(Rows::new(0, 1).step(None, Move::Next), None);
    }

    #[test]
    fn a_page_keeps_the_row_at_the_edge_in_view() {
        assert_eq!(page_rows(px(280.), px(28.)), 9);
        assert_eq!(page_rows(px(0.), px(28.)), 1);
    }
}
