//! maynard: The buttons that close, minimize and maximize a window, as the system shows them:
//! which there are, on which side and in which order ([`SystemWindowButtons`], asked with
//! `App::window_buttons`), and the manner they are drawn in ([`WindowButtonManner`]).
//! [`window_button`] draws one of them for an application that draws its own title bar, or for a
//! dialog inside its window; [`window_button_row`] holds several. What a press does and what a
//! tooltip says is the application's.

use crate::{
    Bounds, Div, Hsla, InteractiveElement as _, ParentElement as _, PathBuilder, Pixels, Point,
    Size, Stateful, StatefulInteractiveElement as _, Styled as _, Window, WindowButton,
    WindowButtonLayout, WindowControlArea, canvas, div, fill, point, px, quad, rgb, size,
    transparent_black, white,
};

/// The buttons a system gives its windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemWindowButtons {
    /// How they are drawn.
    pub manner: WindowButtonManner,
    /// Which stand on which side of the title bar, in which order.
    pub layout: WindowButtonLayout,
}

impl SystemWindowButtons {
    /// Windows: symbols on fields at the right, closing last.
    pub const WINDOWS: Self = Self {
        manner: WindowButtonManner::Fields,
        layout: WindowButtonLayout {
            left: [None; 3],
            right: [
                Some(WindowButton::Minimize),
                Some(WindowButton::Maximize),
                Some(WindowButton::Close),
            ],
        },
    };

    /// macOS: lights at the left, closing first.
    pub const MACOS: Self = Self {
        manner: WindowButtonManner::Lights,
        layout: WindowButtonLayout {
            left: [
                Some(WindowButton::Close),
                Some(WindowButton::Minimize),
                Some(WindowButton::Maximize),
            ],
            right: [None; 3],
        },
    };

    /// Where a dialog inside a window has `wanted` of the buttons: in the corner where windows are
    /// closed (the right one where they have no button for it), in the order windows have them
    /// there. A button windows have elsewhere or not at all stands further inside than the others.
    pub fn in_dialog(&self, wanted: &[WindowButton]) -> WindowButtonCorner {
        let side = self
            .layout
            .side_of(WindowButton::Close)
            .unwrap_or(WindowButtonSide::Right);
        let there = self.layout.on(side);
        let known = there.iter().copied().filter(|b| wanted.contains(b));
        let others = wanted.iter().copied().filter(|b| !there.contains(b));
        let buttons = match side {
            WindowButtonSide::Left => known.chain(others).collect(),
            WindowButtonSide::Right => others.chain(known).collect(),
        };
        WindowButtonCorner { side, buttons }
    }
}

impl WindowButtonLayout {
    /// The buttons on `side` of a window's title bar, from left to right.
    pub fn on(&self, side: WindowButtonSide) -> Vec<WindowButton> {
        let buttons = match side {
            WindowButtonSide::Left => &self.left,
            WindowButtonSide::Right => &self.right,
        };
        buttons.iter().flatten().copied().collect()
    }

    /// The side `button` stands on, if windows have it.
    pub fn side_of(&self, button: WindowButton) -> Option<WindowButtonSide> {
        [WindowButtonSide::Left, WindowButtonSide::Right]
            .into_iter()
            .find(|side| self.on(*side).contains(&button))
    }
}

/// A side of a title bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowButtonSide {
    /// Where the title bar begins.
    Left,
    /// Where it ends.
    Right,
}

/// The buttons in an upper corner of a dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowButtonCorner {
    /// The corner they stand in.
    pub side: WindowButtonSide,
    /// From left to right.
    pub buttons: Vec<WindowButton>,
}

/// How a system draws the buttons of its windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowButtonManner {
    /// macOS: small round lights in red, yellow and green, whose symbols show under the pointer.
    Lights,
    /// Windows 11: thin symbols on fields as high as the title bar, the closing one red under the
    /// pointer.
    Fields,
    /// Linux desktops in the manner of GNOME: symbols on round discs.
    Discs,
}

/// Sizes of the buttons of one manner in a bar of a certain height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowButtonMetrics {
    /// One button.
    pub button: Size<Pixels>,
    /// Space between two buttons.
    pub gap: Pixels,
    /// Space between the outermost button and the edge of the window or dialog.
    pub edge: Pixels,
}

impl WindowButtonMetrics {
    /// What `count` buttons take of a bar's length, with their distance from the edge; nothing
    /// for none.
    pub fn row(&self, count: usize) -> Pixels {
        if count == 0 {
            return px(0.);
        }
        let count = count as f32;
        self.edge + self.button.width * count + self.gap * (count - 1.)
    }
}

/// A field of Windows in a title bar of its usual height.
const FIELD: Size<Pixels> = size(px(46.), px(32.));
/// The red a field that closes has under the pointer.
const FIELD_CLOSE: u32 = 0xC42B1C;
/// Side of the box a field's symbol is drawn in.
const FIELD_SYMBOL: f32 = 10.;
/// Largest side of a disc.
const DISC: f32 = 24.;
/// What a disc leaves of a bar's height above and below itself together, at least.
const DISC_CLEAR: f32 = 4.;
/// The part of a disc's side its symbol takes.
const DISC_SYMBOL: f32 = 0.4;
/// Side of a light.
const LIGHT: f32 = 12.;
/// Space between two lights.
const LIGHT_GAP: f32 = 8.;
/// The lights that close, minimize and maximize.
const LIGHTS: [u32; 3] = [0xFF5F57, 0xFEBC2E, 0x28C840];
/// How strong the symbol on a light is.
const LIGHT_SYMBOL: f32 = 0.55;
/// How strong symbols are in a window that is not the active one.
const INACTIVE: f32 = 0.5;

impl WindowButtonManner {
    /// The sizes of its buttons in a bar `height` high.
    pub fn metrics(self, height: Pixels) -> WindowButtonMetrics {
        let height = f32::from(height);
        match self {
            WindowButtonManner::Fields => {
                let width = f32::from(FIELD.width);
                let usual = f32::from(FIELD.height);
                let width = if height >= usual {
                    width
                } else {
                    (width * height / usual).round()
                };
                WindowButtonMetrics {
                    button: size(px(width), px(height)),
                    gap: px(0.),
                    edge: px(0.),
                }
            }
            WindowButtonManner::Discs => {
                let side = DISC.min((height - DISC_CLEAR).max(0.));
                WindowButtonMetrics {
                    button: size(px(side), px(side)),
                    gap: px((side / 2.).round()),
                    edge: px(((height - side) / 2.).max(0.)),
                }
            }
            WindowButtonManner::Lights => {
                let side = LIGHT.min(height);
                WindowButtonMetrics {
                    button: size(px(side), px(side)),
                    gap: px(LIGHT_GAP),
                    edge: px(((height - side) / 2.).max(0.)),
                }
            }
        }
    }

    /// `base` with the ground of `button`, at rest, under the pointer and pressed.
    fn dressed(
        self,
        base: Stateful<Div>,
        button: WindowButton,
        look: &WindowButtonLook,
    ) -> Stateful<Div> {
        let ink = look.ink;
        let symbol = if look.active {
            ink
        } else {
            ink.opacity(INACTIVE)
        };
        match self {
            WindowButtonManner::Fields if button == WindowButton::Close => {
                let red: Hsla = rgb(FIELD_CLOSE).into();
                rounded_with(base, look.in_corner)
                    .text_color(symbol)
                    .hover(move |s| s.bg(red).text_color(white()))
                    .active(move |s| s.bg(red.opacity(0.9)).text_color(white()))
            }
            WindowButtonManner::Fields => rounded_with(base, look.in_corner)
                .text_color(symbol)
                .hover(move |s| s.bg(ink.opacity(0.08)))
                .active(move |s| s.bg(ink.opacity(0.05))),
            WindowButtonManner::Discs => base
                .rounded_full()
                .text_color(symbol)
                .bg(ink.opacity(0.1))
                .hover(move |s| s.bg(ink.opacity(0.15)))
                .active(move |s| s.bg(ink.opacity(0.3))),
            WindowButtonManner::Lights => {
                let light: Hsla = if look.active {
                    rgb(LIGHTS[light_index(button)]).into()
                } else {
                    ink.opacity(0.2)
                };
                let pressed = Hsla {
                    l: light.l * 0.8,
                    ..light
                };
                base.rounded_full().bg(light).active(move |s| s.bg(pressed))
            }
        }
    }

    /// The symbol of `button` on a button of size `button_size`.
    fn symbol(self, button: WindowButton, maximized: bool, button_size: Size<Pixels>) -> Div {
        let side = match self {
            WindowButtonManner::Fields => px(FIELD_SYMBOL),
            WindowButtonManner::Discs => px((f32::from(button_size.width) * DISC_SYMBOL).round()),
            WindowButtonManner::Lights => button_size.width,
        };
        let drawn = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let color = match self {
                    WindowButtonManner::Fields | WindowButtonManner::Discs => {
                        window.text_style().color
                    }
                    WindowButtonManner::Lights => Hsla::black().opacity(LIGHT_SYMBOL),
                };
                let pen = Pen::new(bounds, color);
                match self {
                    WindowButtonManner::Fields => pen.thin(button, maximized, window),
                    WindowButtonManner::Discs => pen.bold(button, maximized, window),
                    WindowButtonManner::Lights => pen.on_light(button, window),
                }
            },
        )
        .size(side);
        let holder = div().flex().flex_none().child(drawn);
        match self {
            WindowButtonManner::Fields | WindowButtonManner::Discs => holder,
            // The symbols of all lights show while the pointer is over one of them.
            WindowButtonManner::Lights => holder.invisible().group_hover(ROW, |s| s.visible()),
        }
    }
}

/// `base` with the rounding of the `corner` it lies in.
fn rounded_with(base: Stateful<Div>, corner: Option<(WindowButtonSide, Pixels)>) -> Stateful<Div> {
    match corner {
        None => base,
        Some((WindowButtonSide::Left, radius)) => base.rounded_tl(radius),
        Some((WindowButtonSide::Right, radius)) => base.rounded_tr(radius),
    }
}

/// The place of `button`'s color in [`LIGHTS`].
fn light_index(button: WindowButton) -> usize {
    match button {
        WindowButton::Close => 0,
        WindowButton::Minimize => 1,
        WindowButton::Maximize => 2,
    }
}

impl WindowButton {
    /// The area of a window's title bar its button is for the system, which on Windows shows the
    /// snap layouts over the one that maximizes.
    pub fn control_area(self) -> WindowControlArea {
        match self {
            WindowButton::Minimize => WindowControlArea::Min,
            WindowButton::Maximize => WindowControlArea::Max,
            WindowButton::Close => WindowControlArea::Close,
        }
    }
}

/// What a button is drawn with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowButtonLook {
    /// The color of text on the bar the button stands on.
    pub ink: Hsla,
    /// Height of that bar.
    pub height: Pixels,
    /// Whether what the button belongs to is as large as it gets, so maximizing would bring it
    /// back.
    pub maximized: bool,
    /// Whether the window is the active one.
    pub active: bool,
    /// The rounded upper corner of a dialog the button lies in, with the corner's radius: a
    /// button that fills its place to the edge is rounded with it.
    pub in_corner: Option<(WindowButtonSide, Pixels)>,
}

/// The group the buttons of a row belong to.
const ROW: &str = "window-buttons";

/// A row for the buttons [`window_button`] draws in `manner` on a bar `height` high: side by side
/// at the manner's distance. The application gives it its place.
pub fn window_button_row(manner: WindowButtonManner, height: Pixels) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(manner.metrics(height).gap)
        .group(ROW)
}

/// `button` drawn in `manner`: its ground with how it answers the pointer, and its symbol. The
/// application adds what a click does and, for a window's own buttons, the
/// [`WindowButton::control_area`].
pub fn window_button(
    button: WindowButton,
    manner: WindowButtonManner,
    look: WindowButtonLook,
) -> Stateful<Div> {
    let metrics = manner.metrics(look.height);
    let base = div()
        .id(button.id())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(metrics.button.width)
        .h(metrics.button.height);
    manner
        .dressed(base, button, &look)
        .child(manner.symbol(button, look.maximized, metrics.button))
}

/// Draws symbols into a square box, in a color.
struct Pen {
    origin: Point<Pixels>,
    side: f32,
    color: Hsla,
}

impl Pen {
    /// A pen for the box `bounds`, whose corner is moved onto a whole pixel so that thin lines
    /// stay sharp.
    fn new(bounds: Bounds<Pixels>, color: Hsla) -> Self {
        let origin = point(
            px(f32::from(bounds.origin.x).round()),
            px(f32::from(bounds.origin.y).round()),
        );
        Pen {
            origin,
            side: f32::from(bounds.size.width),
            color,
        }
    }

    fn bounds(&self, x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(
            self.origin + point(px(x), px(y)),
            size(px(width), px(height)),
        )
    }

    fn bar(&self, x: f32, y: f32, width: f32, height: f32, window: &mut Window) {
        window.paint_quad(fill(self.bounds(x, y, width, height), self.color));
    }

    /// The outline of a square with its corner at `at`, `stroke` thick.
    fn frame(&self, at: f32, offset_y: f32, side: f32, stroke: f32, window: &mut Window) {
        window.paint_quad(quad(
            self.bounds(at, offset_y, side, side),
            px(1.),
            transparent_black(),
            px(stroke),
            self.color,
            Default::default(),
        ));
    }

    /// A cross between `from` and `to` on both axes.
    fn cross(&self, from: f32, to: f32, stroke: f32, window: &mut Window) {
        for (start, end) in [((from, from), (to, to)), ((to, from), (from, to))] {
            let mut path = PathBuilder::stroke(px(stroke));
            path.move_to(self.origin + point(px(start.0), px(start.1)));
            path.line_to(self.origin + point(px(end.0), px(end.1)));
            if let Ok(path) = path.build() {
                window.paint_path(path, self.color);
            }
        }
    }

    /// A square with another one behind it, of which the upper and the right edge show: what
    /// brings a maximized window back. `stroke` thick, the squares `step` apart.
    fn pair(&self, step: f32, stroke: f32, window: &mut Window) {
        let side = self.side - step;
        self.frame(0., step, side, stroke, window);
        self.bar(step, 0., side, stroke, window);
        self.bar(self.side - stroke, 0., stroke, side, window);
    }

    /// The symbols of Windows: lines one pixel thin.
    fn thin(&self, button: WindowButton, maximized: bool, window: &mut Window) {
        const STROKE: f32 = 1.;
        match button {
            WindowButton::Minimize => {
                self.bar(0., (self.side / 2.).floor(), self.side, STROKE, window)
            }
            WindowButton::Maximize if maximized => self.pair(2., STROKE, window),
            WindowButton::Maximize => self.frame(0., 0., self.side, STROKE, window),
            WindowButton::Close => self.cross(0., self.side, STROKE, window),
        }
    }

    /// The symbols of GNOME: thicker lines, the minimizing one low in the box.
    fn bold(&self, button: WindowButton, maximized: bool, window: &mut Window) {
        const STROKE: f32 = 1.5;
        match button {
            WindowButton::Minimize => self.bar(0., self.side - STROKE, self.side, STROKE, window),
            WindowButton::Maximize if maximized => self.pair(2., STROKE, window),
            WindowButton::Maximize => self.frame(0., 0., self.side, STROKE, window),
            WindowButton::Close => self.cross(0., self.side, STROKE, window),
        }
    }

    /// The symbols on the lights of macOS: a cross, a line and two corners that point apart.
    fn on_light(&self, button: WindowButton, window: &mut Window) {
        const STROKE: f32 = 1.2;
        // Parts of the light's side.
        let at = |part: f32| self.side * part;
        match button {
            WindowButton::Close => self.cross(at(0.3), at(0.7), STROKE, window),
            WindowButton::Minimize => {
                self.bar(at(0.25), at(0.5) - STROKE / 2., at(0.5), STROKE, window)
            }
            WindowButton::Maximize => {
                let corners = [
                    [(0.27, 0.27), (0.6, 0.27), (0.27, 0.6)],
                    [(0.73, 0.73), (0.4, 0.73), (0.73, 0.4)],
                ];
                for corner in corners {
                    let points = corner.map(|(x, y)| self.origin + point(px(at(x)), px(at(y))));
                    let mut path = PathBuilder::fill();
                    path.add_polygon(&points, true);
                    if let Ok(path) = path.build() {
                        window.paint_path(path, self.color);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_buttons_stand_where_windows_are_closed() {
        let wanted = [WindowButton::Maximize, WindowButton::Close];
        let windows = SystemWindowButtons::WINDOWS.in_dialog(&wanted);
        assert_eq!(windows.side, WindowButtonSide::Right);
        assert_eq!(
            windows.buttons,
            [WindowButton::Maximize, WindowButton::Close]
        );
        let macos = SystemWindowButtons::MACOS.in_dialog(&wanted);
        assert_eq!(macos.side, WindowButtonSide::Left);
        assert_eq!(macos.buttons, [WindowButton::Close, WindowButton::Maximize]);
    }

    #[test]
    fn a_dialog_button_windows_lack_stands_inside() {
        let only_close = SystemWindowButtons {
            manner: WindowButtonManner::Discs,
            layout: WindowButtonLayout {
                left: [None; 3],
                right: [Some(WindowButton::Close), None, None],
            },
        };
        let corner = only_close.in_dialog(&[WindowButton::Close, WindowButton::Maximize]);
        assert_eq!(
            corner.buttons,
            [WindowButton::Maximize, WindowButton::Close]
        );
    }

    #[test]
    fn no_buttons_take_no_room() {
        let metrics = WindowButtonManner::Discs.metrics(px(40.));
        assert_eq!(metrics.row(0), px(0.));
        assert_eq!(metrics.row(3), px(8. + 3. * 24. + 2. * 12.));
    }
}
