//! Canvases in the Rust SDK (API 0.9, [`crate::abi::canvas`]): what a canvas surface shows, built as a
//! [`DisplayList`] and handed over with [`crate::Host::canvas_present`].
//!
//! ```
//! use filemar_plugin_api::canvas::{DisplayList, Hit, Paint, Point, Rect, Rectangle, Text, ThemeColor};
//!
//! let mut list = DisplayList::default();
//! list.transform("view", 10.0, 10.0, 1.0, |list| {
//!     let block = Rectangle { rect: Rect::new(0.0, 0.0, 80.0, 40.0), fill: ThemeColor::Accent.into(), ..Rectangle::default() };
//!     list.push_hit(block, Hit { id: 1, tooltip: "A block".into(), ..Hit::default() });
//!     list.push(Text { at: Point { x: 40.0, y: 44.0 }, text: "block".into(), ..Text::centered() });
//! });
//! assert_eq!(list.items.len(), 3);
//! ```

mod raw;

use crate::Color;
use crate::abi::{self, FmColorRef, FmRect};

/// A color of the theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ThemeColor {
    #[default]
    Text,
    TextSecondary,
    Accent,
    /// The background of selected items.
    Selection,
    /// The content's background.
    Background,
    Divider,
    Error,
    Warning,
    Success,
}

impl ThemeColor {
    /// Every color of the theme, in the order of their `COLOR_*` numbers.
    pub const ALL: [ThemeColor; 9] = [
        ThemeColor::Text,
        ThemeColor::TextSecondary,
        ThemeColor::Accent,
        ThemeColor::Selection,
        ThemeColor::Background,
        ThemeColor::Divider,
        ThemeColor::Error,
        ThemeColor::Warning,
        ThemeColor::Success,
    ];

    /// Its `COLOR_*` number.
    pub fn to_abi(self) -> FmColorRef {
        abi::COLOR_TEXT + Self::ALL.iter().position(|c| *c == self).unwrap_or(0) as u32
    }

    /// The color of a `COLOR_*` number of the theme; `None` for any other number.
    pub fn from_abi(color: FmColorRef) -> Option<ThemeColor> {
        let index = color.checked_sub(abi::COLOR_TEXT)?;
        Self::ALL.get(usize::try_from(index).ok()?).copied()
    }
}

/// How something is colored: not at all, in a color of the plugin's, or in a color of the theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Paint {
    #[default]
    None,
    /// For light and dark themes; [`Color::TEXT`] is the theme's text color.
    Color(Color),
    Theme(ThemeColor),
}

impl From<Color> for Paint {
    fn from(color: Color) -> Paint {
        Paint::Color(color)
    }
}

impl From<ThemeColor> for Paint {
    fn from(color: ThemeColor) -> Paint {
        Paint::Theme(color)
    }
}

/// A point in logical pixels. The same layout as [`abi::FmPoint`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

/// A rectangle: its top left corner and its size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect { x, y, width, height }
    }

    fn to_abi(self) -> FmRect {
        FmRect { x: self.x, y: self.y, width: self.width, height: self.height }
    }
}

/// A rectangle, filled and / or bordered ([`abi::FmCanvasRect`]).
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Rectangle {
    pub rect: Rect,
    pub radius: f32,
    pub fill: Paint,
    /// Drawn inside the rectangle; `border_width` 0: none.
    pub border: Paint,
    pub border_width: f32,
}

/// A line through two or more points ([`abi::FmCanvasLine`]).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Line {
    pub points: Vec<Point>,
    pub width: f32,
    pub color: Paint,
}

impl Default for Line {
    fn default() -> Line {
        Line { points: Vec::new(), width: 1.0, color: ThemeColor::Text.into() }
    }
}

/// A filled polygon of three or more corners ([`abi::FmCanvasPolygon`]).
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Polygon {
    pub points: Vec<Point>,
    pub fill: Paint,
    pub border: Paint,
    pub border_width: f32,
}

/// Where a text is anchored ([`abi::FmCanvasText::align`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// The font of a text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Font {
    /// filemar's font.
    #[default]
    Ui,
    /// filemar's monospace font.
    Mono,
}

/// One line of text ([`abi::FmCanvasText`]): `at` is the top of the line at its left end, middle or right end.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Text {
    pub at: Point,
    pub text: String,
    /// 0: filemar's size of body text.
    pub font_size: f32,
    pub align: TextAlign,
    pub font: Font,
    pub color: Paint,
}

impl Default for Text {
    fn default() -> Text {
        Text {
            at: Point::default(),
            text: String::new(),
            font_size: 0.0,
            align: TextAlign::Left,
            font: Font::Ui,
            color: ThemeColor::Text.into(),
        }
    }
}

impl Text {
    /// A text in the theme's text color, anchored at its middle.
    pub fn centered() -> Text {
        Text { align: TextAlign::Center, ..Text::default() }
    }
}

/// One of the plugin's icons, or one of filemar's (`filemar:…`), in a rectangle ([`abi::FmCanvasIcon`]).
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Icon {
    pub rect: Rect,
    pub icon: String,
}

/// An image of the canvas ([`crate::Host::canvas_image`]) in a rectangle ([`abi::FmCanvasImage`]).
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Image {
    pub rect: Rect,
    pub image: String,
}

/// The next `count` items are cut to `rect` ([`abi::FmCanvasClip`]); [`DisplayList::clip`] counts them.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Clip {
    pub rect: Rect,
    pub count: u32,
}

/// The next `count` items are scaled and moved ([`abi::FmCanvasTransform`]); [`DisplayList::transform`] counts
/// them.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Transform {
    /// For [`crate::Host::canvas_transform`]; empty: none.
    pub id: String,
    pub dx: f32,
    pub dy: f32,
    pub scale: f32,
    pub count: u32,
}

/// The next `count` items are translucent ([`abi::FmCanvasOpacity`]); [`DisplayList::opacity`] counts them.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Opacity {
    pub opacity: f32,
    pub count: u32,
}

/// One element of a display list.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Element {
    Rect(Rectangle),
    Line(Line),
    Polygon(Polygon),
    Text(Text),
    Icon(Icon),
    Image(Image),
    Clip(Clip),
    Transform(Transform),
    Opacity(Opacity),
}

macro_rules! element_from {
    ($($t:ident => $v:ident),*) => {
        $(impl From<$t> for Element {
            fn from(e: $t) -> Element {
                Element::$v(e)
            }
        })*
    };
}

element_from!(Rectangle => Rect, Line => Line, Polygon => Polygon, Text => Text, Icon => Icon, Image => Image);

/// The hit area of an item ([`abi::FmCanvasHit`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Hit {
    /// Reported in the pointer events; 0: none.
    pub id: u64,
    /// The path of a node ([`crate::Host::node_path`]) or of a real file or folder: filemar treats the item as that
    /// item; empty: none.
    pub target: String,
    /// Shown when the pointer rests on the item; empty: none.
    pub tooltip: String,
}

/// An element and its hit area.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Item {
    pub element: Element,
    pub hit: Option<Hit>,
}

/// What a canvas shows: items drawn in order on a background ([`abi::FmDisplayList`]).
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DisplayList {
    /// [`Paint::None`]: the theme's background.
    pub background: Paint,
    pub items: Vec<Item>,
}

impl DisplayList {
    /// Adds an element without a hit area.
    pub fn push(&mut self, element: impl Into<Element>) {
        self.items.push(Item { element: element.into(), hit: None });
    }

    /// Adds an element with a hit area.
    pub fn push_hit(&mut self, element: impl Into<Element>, hit: Hit) {
        self.items.push(Item { element: element.into(), hit: Some(hit) });
    }

    /// The items `f` adds are cut to `rect`.
    pub fn clip(&mut self, rect: Rect, f: impl FnOnce(&mut DisplayList)) {
        self.group(Element::Clip(Clip { rect, count: 0 }), f);
    }

    /// The items `f` adds are scaled by `scale` and moved by (`dx`, `dy`); `id` names the transform for
    /// [`crate::Host::canvas_transform`] (empty: none).
    pub fn transform(&mut self, id: &str, dx: f32, dy: f32, scale: f32, f: impl FnOnce(&mut DisplayList)) {
        self.group(Element::Transform(Transform { id: id.to_owned(), dx, dy, scale, count: 0 }), f);
    }

    /// The items `f` adds are drawn with `opacity` (0 to 1).
    pub fn opacity(&mut self, opacity: f32, f: impl FnOnce(&mut DisplayList)) {
        self.group(Element::Opacity(Opacity { opacity, count: 0 }), f);
    }

    fn group(&mut self, element: Element, f: impl FnOnce(&mut DisplayList)) {
        let at = self.items.len();
        self.push(element);
        f(self);
        let count = u32::try_from(self.items.len() - at - 1).unwrap_or(u32::MAX);
        match &mut self.items[at].element {
            Element::Clip(Clip { count: c, .. })
            | Element::Transform(Transform { count: c, .. })
            | Element::Opacity(Opacity { count: c, .. }) => *c = count,
            _ => {}
        }
    }
}
