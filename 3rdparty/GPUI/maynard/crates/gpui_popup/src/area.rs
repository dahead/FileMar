//! The part of the window popups may cover ([`PopupArea`]): the window less the frame it draws itself (client
//! decorations: a transparent shadow on every edge that is not tiled), less [`EDGE_MARGIN`] all around.

use gpui::{Bounds, Decorations, Edges, Pixels, Point, Size, Window, px};

/// Room kept free between a popup and the window's edges.
pub const EDGE_MARGIN: Pixels = px(8.);

/// The part of the window popups may cover, in window coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopupArea(Bounds<Pixels>);

impl PopupArea {
    /// The area of `window` as it is now.
    pub fn of(window: &Window) -> PopupArea {
        let frame = match window.window_decorations() {
            Decorations::Server => Edges::default(),
            Decorations::Client { tiling } => {
                let inset = window.client_inset().unwrap_or_default();
                let edge = |tiled: bool| if tiled { Pixels::ZERO } else { inset };
                Edges {
                    top: edge(tiling.top),
                    right: edge(tiling.right),
                    bottom: edge(tiling.bottom),
                    left: edge(tiling.left),
                }
            }
        };
        PopupArea::within(window.viewport_size(), frame)
    }

    /// The area of a window `viewport` big that draws a frame `frame` wide on each edge.
    fn within(viewport: Size<Pixels>, frame: Edges<Pixels>) -> PopupArea {
        let window = Bounds::new(Point::default(), viewport);
        let inside = Bounds::from_corners(
            window.origin
                + Point::new(frame.left, frame.top)
                + Point::new(EDGE_MARGIN, EDGE_MARGIN),
            window.bottom_right()
                - Point::new(frame.right, frame.bottom)
                - Point::new(EDGE_MARGIN, EDGE_MARGIN),
        );
        PopupArea(inside)
    }

    /// The area's bounds in window coordinates.
    pub(crate) fn bounds(self) -> Bounds<Pixels> {
        self.0
    }

    /// The tallest a popup may be.
    pub fn height(self) -> Pixels {
        self.0.size.height
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    #[test]
    fn the_area_keeps_the_margin_from_every_edge() {
        let area = PopupArea::within(size(px(800.), px(600.)), Edges::default());
        assert_eq!(
            area.bounds(),
            Bounds::from_corners(point(px(8.), px(8.)), point(px(792.), px(592.)))
        );
    }

    #[test]
    fn the_frame_a_window_draws_itself_is_left_out() {
        let frame = Edges {
            top: px(10.),
            right: Pixels::ZERO,
            bottom: px(10.),
            left: Pixels::ZERO,
        };
        let area = PopupArea::within(size(px(800.), px(600.)), frame);
        assert_eq!(
            area.bounds(),
            Bounds::from_corners(point(px(8.), px(18.)), point(px(792.), px(582.)))
        );
    }
}
