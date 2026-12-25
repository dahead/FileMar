//! What controls are made of. A control names its [`Role`] (a button on a bar, a text field, a dialog); the palette's
//! [`Material`] turns role and [`State`] into the finished [`Surface`], and [`Surfaced`] puts that on an element. No
//! control asks which material is in use. Marks inside controls (dots, tracks, focus lines, dividers) and the
//! highlight of drop targets are no surfaces: they take their color from the palette.

mod body;
mod elevation;
mod flat;
mod hovering;
mod role;

pub use elevation::Elevation;
pub use flat::Flat;
pub(crate) use hovering::material as floating;
pub use role::{Entry, Ground, Latch, Pick, Role, State};

use crate::theme::Palette;
use gpui::{
    Background, BoxShadow, InteractiveElement, Pixels, Rgba, StatefulInteractiveElement, StyleRefinement, Styled,
};

/// What the interface is made of: gives every control its look in a palette's colors.
pub trait Material: Sync {
    fn surface(&self, p: &Palette, role: Role, state: State) -> Surface;

    /// What is laid over the window's ground below everything else, the lowest first.
    fn washes(&self, p: &Palette) -> Vec<Background>;

    /// The gap around the panes (sidebar, list, preview) in points.
    fn gap(&self) -> f32;
}

/// What a face is filled with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    Plain(Rgba),
    /// From the top edge to the bottom edge.
    Sheen {
        top: Rgba,
        bottom: Rgba,
    },
}

impl Fill {
    pub fn background(self) -> Background {
        match self {
            Fill::Plain(color) => gpui::Hsla::from(color).into(),
            Fill::Sheen { top, bottom } => {
                gpui::linear_gradient(180.0, gpui::linear_color_stop(top, 0.0), gpui::linear_color_stop(bottom, 1.0))
            }
        }
    }

    /// The one color that stands for the face: its middle.
    pub fn color(self) -> Rgba {
        match self {
            Fill::Plain(color) => color,
            Fill::Sheen { top, bottom } => Rgba { a: (top.a + bottom.a) / 2.0, ..crate::theme::mix(top, bottom, 0.5) },
        }
    }
}

/// The finished look of a control in one state. What is `None` the element keeps as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    fill: Option<Fill>,
    /// The color of the element's border; how wide it is, and on which sides, belongs to the control's layout.
    edge: Option<Rgba>,
    shadows: Vec<BoxShadow>,
    radius: Option<Pixels>,
}

impl Surface {
    /// The color of the face lying on the opaque `ground`: for what is painted in one color, or fades into it.
    pub fn color_on(&self, ground: Rgba) -> Rgba {
        self.fill.map_or(ground, |fill| {
            let color = fill.color();
            crate::theme::mix(ground, color, color.a)
        })
    }

    pub fn fill(&self) -> Option<Fill> {
        self.fill
    }

    pub fn shadows(&self) -> &[BoxShadow] {
        &self.shadows
    }

    pub fn radius(&self) -> Option<Pixels> {
        self.radius
    }

    pub fn edge(&self) -> Option<Rgba> {
        self.edge
    }

    /// `style` with this look's fill, edge and shadows. The shape stays: a control does not change it with its state.
    pub fn tint<S: Styled>(self, mut style: S) -> S {
        if let Some(fill) = self.fill {
            style = style.bg(fill.background());
        }
        if let Some(edge) = self.edge {
            style = style.border_color(edge);
        }
        if !self.shadows.is_empty() {
            style = style.shadow(self.shadows);
        }
        style
    }

    /// `element` with the whole look, its shape included.
    fn dress<S: Styled>(self, mut element: S) -> S {
        if let Some(radius) = self.radius {
            element = element.rounded(radius);
        }
        self.tint(element)
    }
}

/// Puts the look of a role on an element.
pub trait Surfaced: Styled + Sized {
    /// The look at rest: for what does not answer the pointer.
    fn surface(self, role: Role, p: &Palette) -> Self {
        p.surface(role, State::Rest).dress(self)
    }

    /// The look of a control that cannot be used now.
    fn unavailable(self, role: Role, p: &Palette) -> Self {
        p.surface(role, State::Unavailable).dress(self)
    }

    /// The look at rest and under the pointer.
    fn hovering(self, role: Role, p: &Palette) -> Self
    where
        Self: InteractiveElement,
    {
        let hovered = p.surface(role, State::Hovered);
        self.surface(role, p).hover(move |s: StyleRefinement| hovered.tint(s))
    }

    /// The look at rest, under the pointer and pressed.
    fn pressable(self, role: Role, p: &Palette) -> Self
    where
        Self: StatefulInteractiveElement,
    {
        let pressed = p.surface(role, State::Pressed);
        self.hovering(role, p).active(move |s: StyleRefinement| pressed.tint(s))
    }
}

impl<E: Styled> Surfaced for E {}
