//! What controls are made of. A control names its [`Role`] (a button on a bar, a text field, a dialog); the palette's
//! [`Material`] turns role and [`State`] into the finished [`Surface`], and [`Surfaced`] puts that on an element. No
//! control asks which material is in use. Marks inside controls (dots, tracks, focus lines, dividers) and the
//! highlight of drop targets are no surfaces: they take their color from the palette.

mod body;
mod elevation;
mod flat;
mod hovering;
mod lean;
mod movement;
mod rise;
mod role;

pub use elevation::Elevation;
pub use flat::Flat;
pub(crate) use hovering::material as floating;
pub use lean::follow_pointer;
pub use movement::{Movement, clipped, sway_ground};
pub(crate) use rise::Rise;
pub use rise::follow_floating;
pub use role::{Entry, Ground, Latch, Pick, Role, State};

use crate::theme::Palette;
use gpui::{
    Background, BoxShadow, InteractiveElement, Pixels, Rgba, StatefulInteractiveElement, StyleRefinement, Styled,
};
use movement::Answer;

/// What the interface is made of: gives every control its look in a palette's colors.
pub trait Material: Sync {
    fn surface(&self, p: &Palette, role: Role, state: State) -> Surface;

    /// What is laid over the window's ground below everything else, the lowest first.
    fn washes(&self, p: &Palette) -> Vec<Background>;

    /// The gap around the panes (sidebar, list, preview) in points.
    fn gap(&self) -> f32;

    /// How controls move; `None` when they keep still and change their look at once.
    fn movement(&self) -> Option<Movement>;
}

/// The color at `t` (0..1) on the way from `a` to `b`; what is see-through counts less.
fn blend(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let alpha = a.a + (b.a - a.a) * t;
    if alpha <= 0.0 {
        return Rgba { a: 0.0, ..b };
    }
    let channel = |x: f32, y: f32| (x * a.a * (1.0 - t) + y * b.a * t) / alpha;
    Rgba { r: channel(a.r, b.r), g: channel(a.g, b.g), b: channel(a.b, b.b), a: alpha }
}

/// The color at `t` between two that may be missing: a missing one is the other, see-through.
fn blend_either(a: Option<Rgba>, b: Option<Rgba>, t: f32) -> Option<Rgba> {
    let clear = |color: Rgba| Rgba { a: 0.0, ..color };
    match (a, b) {
        (None, None) => None,
        (Some(a), None) => Some(blend(a, clear(a), t)),
        (None, Some(b)) => Some(blend(clear(b), b, t)),
        (Some(a), Some(b)) => Some(blend(a, b, t)),
    }
}

fn blend_lengths(a: Pixels, b: Pixels, t: f32) -> Pixels {
    a + (b - a) * t
}

/// The shadows at `t` on the way from `a` to `b`: each turns into its counterpart, or the ones fade out while the
/// others fade in when they do not match.
fn blend_shadows(a: &[BoxShadow], b: &[BoxShadow], t: f32) -> Vec<BoxShadow> {
    if a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.inset == b.inset) {
        let between = |(a, b): (&BoxShadow, &BoxShadow)| BoxShadow {
            color: blend(a.color.into(), b.color.into(), t).into(),
            offset: gpui::point(blend_lengths(a.offset.x, b.offset.x, t), blend_lengths(a.offset.y, b.offset.y, t)),
            blur_radius: blend_lengths(a.blur_radius, b.blur_radius, t),
            spread_radius: blend_lengths(a.spread_radius, b.spread_radius, t),
            inset: a.inset,
        };
        return a.iter().zip(b).map(between).collect();
    }
    let faded = |shadow: &BoxShadow, share: f32| {
        let mut shadow = shadow.clone();
        shadow.color.a *= share;
        shadow
    };
    a.iter().map(|s| faded(s, 1.0 - t)).chain(b.iter().map(|s| faded(s, t))).collect()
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
    /// The colors at the top and the bottom edge.
    fn edges(self) -> (Rgba, Rgba) {
        match self {
            Fill::Plain(color) => (color, color),
            Fill::Sheen { top, bottom } => (top, bottom),
        }
    }

    /// The fill at `t` between two that may be missing.
    fn between(a: Option<Fill>, b: Option<Fill>, t: f32) -> Option<Fill> {
        let (a, b) = (a.map(Fill::edges), b.map(Fill::edges));
        let top = blend_either(a.map(|a| a.0), b.map(|b| b.0), t)?;
        let bottom = blend_either(a.map(|a| a.1), b.map(|b| b.1), t)?;
        Some(if top == bottom { Fill::Plain(top) } else { Fill::Sheen { top, bottom } })
    }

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
    /// The look at `t` (0..1) on the way from `a` to `b`.
    fn between(a: &Surface, b: &Surface, t: f32) -> Surface {
        Surface {
            fill: Fill::between(a.fill, b.fill, t),
            edge: blend_either(a.edge, b.edge, t),
            shadows: blend_shadows(&a.shadows, &b.shadows, t),
            radius: match (a.radius, b.radius) {
                (Some(a), Some(b)) => Some(blend_lengths(a, b, t)),
                (a, b) => b.or(a),
            },
        }
    }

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
pub trait Surfaced: Styled + InteractiveElement {
    /// The look at rest: for what does not answer the pointer.
    fn surface(self, role: Role, p: &Palette) -> Self {
        let element = p.surface(role, State::Rest).dress(self);
        match p.material.movement() {
            None => element,
            Some(movement) => movement::moving(element, movement, role, Answer::Still, p),
        }
    }

    /// The look of a control that cannot be used now.
    fn unavailable(self, role: Role, p: &Palette) -> Self {
        let element = p.surface(role, State::Unavailable).dress(self);
        match p.material.movement() {
            None => element,
            // It sways with the controls beside it.
            Some(movement) => movement::moving(element, movement, role, Answer::Still, p),
        }
    }

    /// The look at rest and under the pointer.
    fn hovering(self, role: Role, p: &Palette) -> Self {
        let element = p.surface(role, State::Rest).dress(self);
        match p.material.movement() {
            None => element.hover(|s: StyleRefinement| p.surface(role, State::Hovered).tint(s)),
            Some(movement) => movement::moving(element, movement, role, Answer::Hover, p),
        }
    }

    /// The look at rest, under the pointer and pressed.
    fn pressable(self, role: Role, p: &Palette) -> Self
    where
        Self: StatefulInteractiveElement,
    {
        match p.material.movement() {
            None => self.hovering(role, p).active(|s: StyleRefinement| p.surface(role, State::Pressed).tint(s)),
            Some(movement) => {
                let element = p.surface(role, State::Rest).dress(self);
                movement::moving(element, movement, role, Answer::HoverAndPress, p)
            }
        }
    }
}

impl<E: Styled + InteractiveElement> Surfaced for E {}
