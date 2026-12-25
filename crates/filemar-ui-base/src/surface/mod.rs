//! What controls are made of. A control names its [`Role`] (a button on a bar, a text field, a dialog); the palette's
//! [`Material`] turns role and [`State`] into the finished [`Surface`], and [`Surfaced`] puts that on an element. No
//! control asks which material is in use. Marks inside controls (dots, tracks, focus lines, dividers) and the
//! highlight of drop targets are no surfaces: they take their color from the palette.

mod elevation;
mod flat;
mod role;

pub use elevation::Elevation;
pub use flat::Flat;
pub use role::{Entry, Ground, Latch, Pick, Role, State};

use crate::theme::Palette;
use gpui::{BoxShadow, InteractiveElement, Pixels, Rgba, StatefulInteractiveElement, StyleRefinement, Styled};

/// What the interface is made of: gives every control its look in a palette's colors.
pub trait Material: Sync {
    fn surface(&self, p: &Palette, role: Role, state: State) -> Surface;
}

/// The finished look of a control in one state. What is `None` the element keeps as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    fill: Option<Rgba>,
    /// The color of the element's border; how wide it is, and on which sides, belongs to the control's layout.
    edge: Option<Rgba>,
    shadows: Vec<BoxShadow>,
    radius: Option<Pixels>,
}

impl Surface {
    /// The fill where one color is needed whatever the state (a row painted on `ground`).
    pub fn fill_on(&self, ground: Rgba) -> Rgba {
        self.fill.unwrap_or(ground)
    }

    pub fn fill(&self) -> Option<Rgba> {
        self.fill
    }

    pub fn edge(&self) -> Option<Rgba> {
        self.edge
    }

    /// `style` with this look's fill, edge and shadows. The shape stays: a control does not change it with its state.
    pub fn tint<S: Styled>(self, mut style: S) -> S {
        if let Some(fill) = self.fill {
            style = style.bg(fill);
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
