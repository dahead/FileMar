//! The finished skin of a part and how elements put it on.

use super::{Bevel, Part, State};
use crate::theme::Palette;
use gpui::{
    App, Bounds, BoxShadow, Corners, Edges, Fill, Hsla, Pixels, Rgba, StatefulInteractiveElement, Style, Styled,
    TextShadow, Window, point, px,
};

/// Which corners of a surface are round, with their radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rounding {
    All(f32),
    /// The upper ones: it stands on what is below it.
    Top(f32),
    /// The lower ones: it hangs from what is above it.
    Bottom(f32),
    /// Those at the left: something is joined to its right side.
    Left(f32),
    /// Those at the right.
    Right(f32),
}

impl Rounding {
    fn corners(self) -> Corners<Pixels> {
        let [top_left, top_right, bottom_right, bottom_left] = match self {
            Rounding::All(radius) => [radius; 4],
            Rounding::Top(radius) => [radius, radius, 0.0, 0.0],
            Rounding::Bottom(radius) => [0.0, 0.0, radius, radius],
            Rounding::Left(radius) => [radius, 0.0, 0.0, radius],
            Rounding::Right(radius) => [0.0, radius, radius, 0.0],
        }
        .map(px);
        Corners { top_left, top_right, bottom_right, bottom_left }
    }
}

/// How a part looks in one state.
#[derive(Clone, Default)]
pub struct Surface {
    pub fill: Fill,
    /// The color of the border, for parts that have one.
    pub border: Rgba,
    /// Outside and inside; they take no room.
    pub shadows: Vec<BoxShadow>,
    /// The round corners; `None`: as the element has them.
    pub corners: Option<Rounding>,
    /// The color of the text; `None`: as around it.
    pub ink: Option<Rgba>,
    /// The color of the icon or check mark; `None`: as the text.
    pub mark: Option<Rgba>,
    /// The line of light or shade that makes the text look engraved.
    pub engraving: Option<Rgba>,
    /// The light and shade of what is drawn as lines on it, and along edges that are not straight.
    pub bevel: Option<Bevel>,
}

impl Surface {
    pub(super) fn filled(fill: impl Into<Fill>) -> Surface {
        Surface { fill: fill.into(), ..Surface::default() }
    }

    pub(super) fn bordered(self, border: Rgba) -> Surface {
        Surface { border, ..self }
    }

    pub(super) fn inked(self, ink: Rgba) -> Surface {
        Surface { ink: Some(ink), ..self }
    }

    pub(super) fn marked(self, mark: Rgba) -> Surface {
        Surface { mark: Some(mark), ..self }
    }

    pub(super) fn rounded(self, radius: f32) -> Surface {
        Surface { corners: Some(Rounding::All(radius)), ..self }
    }

    pub(super) fn rounded_above(self, radius: f32) -> Surface {
        self.cornered(Rounding::Top(radius))
    }

    pub(super) fn cornered(self, corners: Rounding) -> Surface {
        Surface { corners: Some(corners), ..self }
    }

    pub(super) fn engraved(self, engraving: Rgba) -> Surface {
        Surface { engraving: Some(engraving), ..self }
    }

    pub(super) fn beveled(self, light: Rgba, shade: Rgba) -> Surface {
        Surface { bevel: Some(Bevel { light, shade }), ..self }
    }

    pub(super) fn shaded(mut self, shadows: impl IntoIterator<Item = BoxShadow>) -> Surface {
        self.shadows.extend(shadows);
        self
    }

    /// Its fill as one color, for what cannot paint more; `around` where it has none.
    pub fn solid_or(&self, around: Rgba) -> Hsla {
        self.fill.color().and_then(|color| color.as_solid()).unwrap_or_else(|| around.into())
    }

    /// The color for text on it, `around` where it has none of its own.
    pub fn ink_or(&self, around: Rgba) -> Rgba {
        self.ink.unwrap_or(around)
    }

    /// The color for an icon on it, `around` where it has none of its own.
    pub fn mark_or(&self, around: Rgba) -> Rgba {
        self.mark.or(self.ink).unwrap_or(around)
    }

    /// The radius of its round corners in a box `height` high, `around` where it has none of its own.
    pub fn radius_in(&self, height: f32, around: f32) -> f32 {
        match self.corners {
            Some(
                Rounding::All(r) | Rounding::Top(r) | Rounding::Bottom(r) | Rounding::Left(r) | Rounding::Right(r),
            ) => r.min(height / 2.0),
            None => around,
        }
    }

    /// Paints it into `bounds` with corners of `radius` unless it has its own, and a border of `border` pixels.
    pub fn paint(&self, bounds: Bounds<Pixels>, radius: f32, border: f32, window: &mut Window, cx: &mut App) {
        let corners = self.corners.unwrap_or(Rounding::All(radius)).corners();
        let style = Style {
            background: Some(self.fill.clone()),
            border_color: Some(self.border.into()),
            border_widths: Edges::all(px(border).into()),
            box_shadow: self.shadows.clone(),
            corner_radii: corners.map(|&radius| radius.into()),
            ..Style::default()
        };
        style.paint(bounds, window, cx, |_, _| {});
    }
}

/// An element that wears a [`Surface`].
pub trait Dress: Styled + Sized {
    /// Puts on `surface`: fill, shadows, corners, the colors of border and text. An element with a border sets its
    /// width itself.
    fn dress(self, surface: &Surface) -> Self {
        let engraving = TextShadow {
            color: surface.engraving.map_or_else(gpui::transparent_black, Hsla::from),
            offset: point(px(0.0), px(1.0)),
        };
        let mut dressed = self
            .bg(surface.fill.clone())
            .border_color(surface.border)
            .shadow(surface.shadows.clone())
            .text_shadow(engraving);
        if let Some(rounding) = surface.corners {
            let Corners { top_left, top_right, bottom_right, bottom_left } = rounding.corners();
            dressed =
                dressed.rounded_tl(top_left).rounded_tr(top_right).rounded_br(bottom_right).rounded_bl(bottom_left);
        }
        match surface.ink {
            Some(ink) => dressed.text_color(ink),
            None => dressed,
        }
    }
}

impl<E: Styled> Dress for E {}

/// A control that wears the surfaces of its [`Part`].
pub trait DressControl: StatefulInteractiveElement + Styled + Sized {
    /// Puts on the surfaces of `part` in `state`, and those under the pointer and pressed unless it is disabled.
    fn dress_as(self, part: Part, state: State, p: &Palette) -> Self {
        let rest = self.dress(&p.surface(part, state));
        let hovered = match state {
            State::Disabled => return rest,
            State::Chosen | State::ChosenHovered => p.surface(part, State::ChosenHovered),
            State::Rest | State::Hovered | State::Pressed | State::Focused => p.surface(part, State::Hovered),
        };
        let pressed = p.surface(part, State::Pressed);
        rest.hover(move |s| s.dress(&hovered)).active(move |s| s.dress(&pressed))
    }
}

impl<E: StatefulInteractiveElement + Styled> DressControl for E {}
