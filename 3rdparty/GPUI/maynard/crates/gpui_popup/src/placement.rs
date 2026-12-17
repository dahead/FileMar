//! Where a popup goes ([`Placement`]): at a point of the window, such as a context menu at the pointer, or beside
//! the element that opens it ([`Beside`]), such as a drop-down below its button or a submenu right of its row. A
//! side that has no room gives way to the opposite side; what is left over is pushed into the window's free area
//! ([`crate::PopupArea`]).

use gpui::{Along as _, Axis, Bounds, Half as _, Pixels, Point, Size, point};

/// Where a popup goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    /// Its top left corner at this window position (a context menu at the pointer or at the keyboard's anchor),
    /// only pushed into the window where it would stick out.
    At(Point<Pixels>),
    /// Beside the element that opens it.
    Beside(Beside),
}

impl Placement {
    /// The popup's top left corner, for a popup `size` big opened from `trigger`, inside `area`.
    pub(crate) fn origin(
        self,
        trigger: Bounds<Pixels>,
        size: Size<Pixels>,
        area: Bounds<Pixels>,
    ) -> Point<Pixels> {
        let wanted = match self {
            Placement::At(at) => at,
            Placement::Beside(beside) => beside.origin(trigger, size, area),
        };
        point(
            pushed_inside(wanted.x, size.width, area.left(), area.right()),
            pushed_inside(wanted.y, size.height, area.top(), area.bottom()),
        )
    }
}

/// A popup beside the element that opens it: on `side` when it has room there, else on the opposite side when that
/// has room, else on the side with more room; along that side aligned by `align`, `gap` away from the element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beside {
    pub side: Side,
    pub align: Align,
    pub gap: Pixels,
}

impl Beside {
    /// The top left corner of a popup `size` big beside `trigger`, before it is pushed into `area`.
    fn origin(
        self,
        trigger: Bounds<Pixels>,
        size: Size<Pixels>,
        area: Bounds<Pixels>,
    ) -> Point<Pixels> {
        let side = self.side.chosen(trigger, size, area, self.gap);
        let main = side.axis();
        let cross = main.invert();
        let along_side = side.origin(trigger, size.along(main), self.gap);
        let across = self.align.origin(
            trigger.origin.along(cross),
            trigger.size.along(cross),
            size.along(cross),
        );
        match main {
            Axis::Horizontal => point(along_side, across),
            Axis::Vertical => point(across, along_side),
        }
    }
}

/// The side of the opening element a popup goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Above,
    Below,
    Left,
    Right,
}

impl Side {
    /// The side across the element.
    pub fn opposite(self) -> Side {
        match self {
            Side::Above => Side::Below,
            Side::Below => Side::Above,
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }

    /// The axis a popup on this side moves away from the element along.
    fn axis(self) -> Axis {
        match self {
            Side::Above | Side::Below => Axis::Vertical,
            Side::Left | Side::Right => Axis::Horizontal,
        }
    }

    /// This side if a popup `size` big has room there, else the opposite one if it has, else the one with more room.
    fn chosen(
        self,
        trigger: Bounds<Pixels>,
        size: Size<Pixels>,
        area: Bounds<Pixels>,
        gap: Pixels,
    ) -> Side {
        let needed = size.along(self.axis());
        let here = self.room(trigger, area, gap);
        let there = self.opposite().room(trigger, area, gap);
        if here >= needed || (there < needed && here >= there) {
            self
        } else {
            self.opposite()
        }
    }

    /// The room between `trigger` and the edge of `area` on this side, less the gap.
    fn room(self, trigger: Bounds<Pixels>, area: Bounds<Pixels>, gap: Pixels) -> Pixels {
        let room = match self {
            Side::Above => trigger.top() - area.top(),
            Side::Below => area.bottom() - trigger.bottom(),
            Side::Left => trigger.left() - area.left(),
            Side::Right => area.right() - trigger.right(),
        };
        room - gap
    }

    /// Where a popup `length` long along this side's axis starts, `gap` away from `trigger`.
    fn origin(self, trigger: Bounds<Pixels>, length: Pixels, gap: Pixels) -> Pixels {
        match self {
            Side::Above => trigger.top() - gap - length,
            Side::Below => trigger.bottom() + gap,
            Side::Left => trigger.left() - gap - length,
            Side::Right => trigger.right() + gap,
        }
    }
}

/// How a popup lines up with the opening element along the side it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// Flush with the element's left or top edge.
    Start,
    Center,
    /// Flush with the element's right or bottom edge.
    End,
}

impl Align {
    /// Where a popup `length` long starts beside an element starting at `start`, `extent` long.
    fn origin(self, start: Pixels, extent: Pixels, length: Pixels) -> Pixels {
        match self {
            Align::Start => start,
            Align::Center => start + (extent - length).half(),
            Align::End => start + extent - length,
        }
    }
}

/// `start` moved so that `length` from it stays between `low` and `high`; what does not fit starts at `low`.
fn pushed_inside(start: Pixels, length: Pixels, low: Pixels, high: Pixels) -> Pixels {
    start.min(high - length).max(low)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{px, size};

    fn area() -> Bounds<Pixels> {
        Bounds::new(point(px(0.), px(0.)), size(px(800.), px(600.)))
    }

    fn button(x: f32, y: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(100.), px(24.)))
    }

    fn beside(side: Side, align: Align) -> Placement {
        Placement::Beside(Beside {
            side,
            align,
            gap: px(2.),
        })
    }

    #[test]
    fn a_drop_down_opens_below_its_button_when_there_is_room() {
        let origin = beside(Side::Below, Align::Start).origin(
            button(50., 100.),
            size(px(200.), px(300.)),
            area(),
        );
        assert_eq!(origin, point(px(50.), px(126.)));
    }

    #[test]
    fn a_drop_down_at_the_bottom_opens_above_its_button() {
        let origin = beside(Side::Below, Align::Start).origin(
            button(50., 500.),
            size(px(200.), px(300.)),
            area(),
        );
        assert_eq!(origin, point(px(50.), px(198.)));
    }

    #[test]
    fn without_room_on_either_side_the_side_with_more_room_wins_and_the_popup_is_pushed_inside() {
        let origin = beside(Side::Below, Align::Start).origin(
            button(50., 400.),
            size(px(200.), px(500.)),
            area(),
        );
        // Above has 398 px, below 174 px: above wins, and the popup is pushed down to the area's top.
        assert_eq!(origin, point(px(50.), px(0.)));
    }

    #[test]
    fn a_submenu_opens_left_of_its_row_at_the_right_edge() {
        let row = Bounds::new(point(px(600.), px(40.)), size(px(150.), px(28.)));
        let origin =
            beside(Side::Right, Align::Start).origin(row, size(px(200.), px(100.)), area());
        assert_eq!(origin, point(px(398.), px(40.)));
    }

    #[test]
    fn alignment_lines_the_popup_up_along_the_side() {
        let trigger = button(300., 100.);
        let popup = size(px(60.), px(50.));
        let x = |align| beside(Side::Below, align).origin(trigger, popup, area()).x;
        assert_eq!(x(Align::Start), px(300.));
        assert_eq!(x(Align::Center), px(320.));
        assert_eq!(x(Align::End), px(340.));
    }

    #[test]
    fn alignment_is_pushed_inside_the_area() {
        let origin = beside(Side::Below, Align::End).origin(
            button(10., 100.),
            size(px(300.), px(50.)),
            area(),
        );
        assert_eq!(origin.x, px(0.));
    }

    #[test]
    fn a_context_menu_is_only_pushed_inside() {
        let menu = size(px(200.), px(300.));
        let at = |x: f32, y: f32| {
            Placement::At(point(px(x), px(y))).origin(button(0., 0.), menu, area())
        };
        assert_eq!(at(100., 100.), point(px(100.), px(100.)));
        assert_eq!(at(700., 500.), point(px(600.), px(300.)));
    }

    #[test]
    fn a_popup_larger_than_the_area_starts_at_its_top_left() {
        let origin = Placement::At(point(px(100.), px(100.))).origin(
            button(0., 0.),
            size(px(900.), px(700.)),
            area(),
        );
        assert_eq!(origin, point(px(0.), px(0.)));
    }
}
