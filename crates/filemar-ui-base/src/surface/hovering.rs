//! The floating materials: a [`Finish`] (glass, neon, plastic) on the bodies of the controls, at the height, glow,
//! see-through and rounding the user chose. While the interface rises, they are on their way from the flat look.

use super::body::{self, Body};
use super::{Fill, Flat, Material, Movement, Rise, Role, State, Surface};
use crate::color::Brightness;
use crate::theme::{Palette, mix};
use filemar_core::settings::{Floating, FloatingMaterial};
use gpui::{Background, BoxShadow, Rgba, linear_color_stop, linear_gradient, px};

/// The material for `floating`, whose strengths it keeps, risen to `rise`; the one place that knows every finish.
pub(crate) fn material(floating: Floating, rise: Rise) -> Box<dyn Material> {
    match floating.material {
        FloatingMaterial::Glass => Box::new(Hovering { finish: Glass, floating, rise }),
        FloatingMaterial::Neon => Box::new(Hovering { finish: Neon, floating, rise }),
        FloatingMaterial::Plastic => Box::new(Hovering { finish: Plastic, floating, rise }),
    }
}

/// How a floating material shines.
trait Finish: Sync {
    /// The face of `body` in `color`.
    fn face(&self, color: Rgba, see_through: f32, light: &Light) -> Fill;

    /// The color of the line along the edge.
    fn rim(&self, light: &Light) -> Rgba;

    /// What lies around and along the edges of something `height` points above the ground.
    fn shadows(&self, height: f32, glow: f32, light: &Light) -> Vec<BoxShadow>;
}

/// The light in a theme.
struct Light {
    /// The color of what glows.
    accent: Rgba,
    /// The color of shadows: black, in light themes the dark text tinted with the accent.
    shade: Rgba,
}

impl Light {
    fn of(p: &Palette) -> Light {
        let shade = match p.brightness {
            Brightness::Dark => gpui::black().into(),
            Brightness::Light => mix(p.accent, p.text, 0.75),
        };
        Light { accent: p.accent, shade }
    }
}

const SHINE: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

fn faded(color: Rgba, alpha: f32) -> Rgba {
    Rgba { a: color.a * alpha.clamp(0.0, 1.0), ..color }
}

/// `top` laid over `below`, both see-through.
fn over(top: Rgba, below: Rgba) -> Rgba {
    let a = top.a + below.a * (1.0 - top.a);
    if a <= 0.0 {
        return below;
    }
    let channel = |t: f32, b: f32| (t * top.a + b * below.a * (1.0 - top.a)) / a;
    Rgba { r: channel(top.r, below.r), g: channel(top.g, below.g), b: channel(top.b, below.b), a }
}

/// A soft shadow `drop` points below its element.
fn soft(drop: f32, blur: f32, color: Rgba) -> BoxShadow {
    BoxShadow::new(px(0.0), px(drop), color.into()).blur_radius(px(blur))
}

/// A line of `color` along the whole edge, inside it.
fn ring(color: Rgba) -> BoxShadow {
    BoxShadow::new(px(0.0), px(0.0), color.into()).spread_radius(px(1.0)).inset()
}

/// Clear glass: a light upper edge, a sheen from the top and the accent shimmering at the bottom.
struct Glass;

impl Finish for Glass {
    fn rim(&self, _: &Light) -> Rgba {
        faded(SHINE, 0.14)
    }

    fn face(&self, color: Rgba, see_through: f32, light: &Light) -> Fill {
        let pane = faded(color, 1.0 - see_through);
        Fill::Sheen { top: over(faded(SHINE, 0.14), pane), bottom: over(faded(light.accent, 0.08), pane) }
    }

    fn shadows(&self, height: f32, glow: f32, light: &Light) -> Vec<BoxShadow> {
        vec![
            soft(height * 1.5, height * 3.2, faded(light.shade, 0.26)),
            soft(height * 0.8, height * 5.0, faded(light.accent, glow * 0.4)),
            ring(self.rim(light)),
            BoxShadow::new(px(0.0), px(1.0), faded(SHINE, 0.45).into()).inset(),
        ]
    }
}

/// Neon tubes: every edge shines in the accent color, inwards and outwards.
struct Neon;

impl Finish for Neon {
    fn rim(&self, light: &Light) -> Rgba {
        mix(SHINE, light.accent, 0.8)
    }

    fn face(&self, color: Rgba, see_through: f32, _: &Light) -> Fill {
        Fill::Plain(faded(color, 1.0 - see_through * 0.8))
    }

    fn shadows(&self, height: f32, glow: f32, light: &Light) -> Vec<BoxShadow> {
        vec![
            soft(height * 1.6, height * 3.0, faded(light.shade, 0.35)),
            soft(0.0, 2.0 + glow * height * 4.0, faded(light.accent, glow * 0.8)),
            BoxShadow::new(px(0.0), px(0.0), faded(light.accent, 0.4).into()).blur_radius(px(glow * 12.0)).inset(),
            ring(self.rim(light)),
        ]
    }
}

/// Molded plastic: opaque, lit from above, dark along the lower edge.
struct Plastic;

impl Finish for Plastic {
    fn rim(&self, _: &Light) -> Rgba {
        faded(SHINE, 0.1)
    }

    fn face(&self, color: Rgba, _: f32, _: &Light) -> Fill {
        Fill::Sheen { top: mix(color, SHINE, 0.16), bottom: mix(color, gpui::black().into(), 0.14) }
    }

    fn shadows(&self, height: f32, glow: f32, light: &Light) -> Vec<BoxShadow> {
        vec![
            soft(height * 0.6, height * 5.0, faded(light.accent, glow * 0.3)),
            soft(height * 1.6, height * 2.4, faded(light.shade, 0.45)),
            BoxShadow::new(px(0.0), px(-2.0), faded(light.shade, 0.3).into()).blur_radius(px(2.0)).inset(),
            BoxShadow::new(px(0.0), px(1.5), faded(SHINE, 0.4).into()).blur_radius(px(1.0)).inset(),
        ]
    }
}

/// The interface made of `F`.
struct Hovering<F> {
    finish: F,
    floating: Floating,
    rise: Rise,
}

/// The most that shows through a face, so the text on it stays legible in every theme: of a pane, a control, a tinted
/// control (it keeps its color), and a menu or dialog (what lies below would shine through sharply).
const PANE_SEE_THROUGH: f32 = 0.55;
const CONTROL_SEE_THROUGH: f32 = 0.65;
const LIT_SEE_THROUGH: f32 = 0.45;
const COVER_SEE_THROUGH: f32 = 0.08;

/// `shadows` as a face of `opacity` casts them: GPUI paints a drop shadow below its element too, where it would
/// darken a see-through face from behind.
fn cast(mut shadows: Vec<BoxShadow>, opacity: f32) -> Vec<BoxShadow> {
    for shadow in shadows.iter_mut().filter(|shadow| !shadow.inset) {
        shadow.color.a *= opacity;
    }
    shadows
}

/// The gap between the panes in points.
const GAP: f32 = 10.0;

impl<F: Finish> Hovering<F> {
    /// The look when the interface has risen.
    fn risen(&self, p: &Palette, role: Role, state: State) -> Surface {
        let light = Light::of(p);
        let through = self.floating.see_through.share();
        let height = role.elevation(state).points(self.floating.height.factor());
        let face = |color: Rgba, most: f32| self.finish.face(color, through * most, &light);
        let clear = Rgba::from(gpui::transparent_black());
        let (fill, rim) = match Body::of(role, state, p) {
            // The place of an edge is kept, so nothing moves when one appears.
            Body::Clear => return Surface { edge: Some(clear), ..Surface::default() },
            Body::Ground(color) => return Surface { fill: Some(Fill::Plain(color)), ..Surface::default() },
            // A large face stays plain: a sheen over the whole list would lie behind every row differently.
            Body::Pane(color) => (Fill::Plain(face(color, PANE_SEE_THROUGH).color()), clear),
            Body::Raised(color) => (face(color, CONTROL_SEE_THROUGH), clear),
            Body::Lit(color) => (face(color, LIT_SEE_THROUGH), clear),
            Body::Cover(color) => {
                (Fill::Plain(faded(color, 1.0 - through * COVER_SEE_THROUGH)), self.finish.rim(&light))
            }
        };
        Surface {
            fill: Some(fill),
            edge: Some(body::telling_edge(role, p).unwrap_or(rim)),
            shadows: cast(self.finish.shadows(height, self.floating.glow.share(), &light), fill.color().a),
            radius: body::corners(role, self.floating.rounding.get() as f32),
        }
    }
}

impl<F: Finish> Material for Hovering<F> {
    fn surface(&self, p: &Palette, role: Role, state: State) -> Surface {
        let risen = self.risen(p, role, state);
        if self.rise == Rise::UP {
            return risen;
        }
        Surface::between(&Flat.surface(p, role, state), &risen, self.rise.share())
    }

    /// Three soft veils in the theme's colors, so there is something to see through the glass.
    fn washes(&self, p: &Palette) -> Vec<Background> {
        let veil = |angle: f32, color: Rgba, strength: f32, reach: f32| {
            linear_gradient(
                angle,
                linear_color_stop(faded(color, strength * self.rise.share()), 0.0),
                linear_color_stop(faded(color, 0.0), reach),
            )
        };
        vec![veil(135.0, p.accent, 0.34, 0.55), veil(250.0, p.text_secondary, 0.2, 0.5), veil(0.0, p.accent, 0.2, 0.6)]
    }

    fn gap(&self) -> f32 {
        GAP * self.rise.share()
    }

    fn movement(&self) -> Option<Movement> {
        Some(Movement::of(self.floating))
    }
}
