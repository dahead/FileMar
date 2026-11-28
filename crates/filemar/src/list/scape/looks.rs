//! The FSN view's states of its objects, where the original is silent, drawn by shape and material instead of text:
//! a cut item is only its wireframe, a link only its edges, a hidden object glass; a pedestal without access is dark
//! with a red rim around its closed top, one of another file system has its own material, the sides of a colored
//! folder's pedestal take its color, a pedestal with more entries than placed has a ragged row of stubs at its back,
//! and every tag lies as a ring in its color around the foot of what carries it.

use super::Scape;
use super::ground::{self, line_quad};
use super::paint::{fill, outline};
use crate::list::view_cx::ViewRead;
use crate::theme::scape::{self as sm, ScapeColors};
use crate::widgets::controls::rgb;
use filemar_core::scape::math::{Aabb, vec3};
use filemar_core::scape::project::{Poly, Projector, faces};
use filemar_core::scape::scan::flags;
use filemar_core::scape::scene::Block;
use filemar_core::tags::TagMask;
use gpui::{BorderStyle, Bounds, Edges, Pixels, Rgba, Window, px};

/// How an object's body is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Body {
    Solid,
    /// Hidden: translucent, with its edges.
    Glass,
    /// A link: its edges without fill.
    Shell,
    /// Cut: all twelve edges, also those behind.
    Wire,
}

/// What an object shows beyond its size and age.
#[derive(Clone, Copy)]
pub(super) struct State {
    pub(super) body: Body,
    /// A pedestal's material instead of its color (no access, another file system).
    pub(super) material: Option<Rgba>,
    /// The color of a pedestal's sides (the folder's color).
    pub(super) sides: Option<Rgba>,
    pub(super) tags: TagMask,
    pub(super) denied: bool,
}

impl State {
    /// The landscape's objects: none of the FSN view's states.
    pub(super) const PLAIN: State = State { body: Body::Solid, material: None, sides: None, tags: 0, denied: false };
}

impl Scape {
    /// The state of `block` in the FSN view.
    pub(super) fn state(&self, vcx: &ViewRead<'_>, block: &Block, c: &ScapeColors) -> State {
        let f = block.flags;
        let body = if self.cut(vcx, block.owner) {
            Body::Wire
        } else if f & flags::LINK != 0 {
            Body::Shell
        } else if f & flags::HIDDEN != 0 {
            Body::Glass
        } else {
            Body::Solid
        };
        let denied = f & flags::DENIED != 0;
        let material = if denied {
            Some(c.denied)
        } else if f & flags::FOREIGN != 0 {
            Some(c.foreign)
        } else {
            None
        };
        let sides = if block.is_platform() { self.folder_color(vcx, block.owner).map(rgb) } else { None };
        State { body, material, sides, tags: self.tags(vcx, block.owner), denied }
    }

    /// The tag rings around the foot of `aabb` (a pedestal or a box standing on one), nearest tag inside, left out
    /// where the object is too small on the screen to tell them apart.
    #[allow(
        clippy::too_many_arguments,
        reason = "a paint helper gets each value it draws with; a struct for one call site would add nothing"
    )]
    pub(super) fn paint_rings(
        &self,
        vcx: &ViewRead<'_>,
        window: &mut Window,
        pr: &Projector,
        aabb: &Aabb,
        pedestal: bool,
        mask: TagMask,
        dist: f32,
        c: &ScapeColors,
        poly: &mut Poly,
    ) {
        if mask == 0 || pr.pixels(aabb.radius() * 2.0, dist) < sm::DETAIL_PIXELS {
            return;
        }
        let (gap, step) =
            if pedestal { (sm::PEDESTAL_RING_GAP, sm::PEDESTAL_RING_STEP) } else { (sm::RING_GAP, sm::RING_STEP) };
        let (lo, hi, y) = (aabb.min, aabb.max, aabb.min.y + sm::RING_LIFT);
        let colors = vcx.tag_colors();
        let mut rest = mask;
        for k in 0..sm::MAX_RINGS {
            if rest == 0 {
                break;
            }
            let pos = rest.trailing_zeros() as usize;
            rest &= rest - 1;
            let Some(&color) = colors.get(pos) else { continue };
            let o = gap + step * k as f32;
            let ring = [
                vec3(lo.x - o, y, lo.z - o),
                vec3(hi.x + o, y, lo.z - o),
                vec3(hi.x + o, y, hi.z + o),
                vec3(lo.x - o, y, hi.z + o),
            ];
            if pr.polygon(&ring, poly) {
                outline(window, poly.points(), sm::RING_WIDTH, sm::fog(color, c.horizon, dist));
            }
        }
    }

    /// The ragged row of stubs at the back of pedestal `b` when its folder has more entries than placed: uneven
    /// heights, the same in every frame, left out while the pedestal is small on the screen.
    #[allow(
        clippy::too_many_arguments,
        reason = "a paint helper gets each value it draws with; a struct for one call site would add nothing"
    )]
    pub(super) fn paint_ragged(
        &self,
        window: &mut Window,
        pr: &Projector,
        b: u32,
        aabb: &Aabb,
        dist: f32,
        c: &ScapeColors,
        poly: &mut Poly,
    ) {
        let group = self.scene.group_of(b).filter(|g| g.first == b);
        let width = aabb.max.x - aabb.min.x;
        if group.is_none_or(|g| g.more == 0) || pr.pixels(width, dist) < sm::RAGGED_MIN_PIXELS {
            return;
        }
        let room = width - 2.0 * sm::RAGGED_INSET;
        let n = ((room / sm::RAGGED_PITCH).floor() as usize).clamp(1, sm::RAGGED_MAX);
        let pitch = room / n as f32;
        let (y, z, half) = (aabb.max.y, aabb.min.z + sm::RAGGED_BACK, sm::RAGGED_SIZE / 2.0);
        for i in 0..n {
            let x = aabb.min.x + sm::RAGGED_INSET + pitch * (i as f32 + 0.5);
            let h = sm::RAGGED_LOW + (sm::RAGGED_HIGH - sm::RAGGED_LOW) * ((i * 7 + 3) % 5) as f32 / 4.0;
            let stub = Aabb { min: vec3(x - half, y, z), max: vec3(x + half, y + h, z + sm::RAGGED_SIZE) };
            faces(&stub, pr.eye(), |quad, side| {
                if pr.polygon(&quad, poly) {
                    let color = sm::fog(sm::shade(c.ragged, sm::side_light(side)), c.horizon, dist);
                    fill(window, poly.points(), color);
                }
            });
        }
    }
}

/// One visible side of an object (screen polygon `pts`, already lit and fogged) as its body draws it.
pub(super) fn face(window: &mut Window, pts: &[[f32; 2]], color: Rgba, body: Body) {
    match body {
        Body::Solid => fill(window, pts, color),
        Body::Glass => {
            fill(window, pts, Rgba { a: color.a * sm::GLASS, ..color });
            outline(window, pts, 1.0, Rgba { a: sm::GLASS_EDGE, ..color });
        }
        Body::Shell => outline(window, pts, sm::SHELL_WIDTH, color),
        Body::Wire => {}
    }
}

/// A small far object as one rectangle `bounds` (its sides `side`, its top the upper border `top_h` in `top`): glass
/// translucent, a shell or a wireframe only a thin frame.
pub(super) fn small(window: &mut Window, bounds: Bounds<Pixels>, top_h: f32, side: Rgba, top: Rgba, body: Body) {
    let quad = match body {
        Body::Solid => {
            gpui::quad(bounds, px(0.0), side, Edges { top: px(top_h), ..Edges::default() }, top, BorderStyle::Solid)
        }
        Body::Glass => {
            let edges = Edges { top: px(top_h), ..Edges::default() };
            gpui::quad(
                bounds,
                px(0.0),
                Rgba { a: sm::GLASS, ..side },
                edges,
                Rgba { a: sm::GLASS_EDGE, ..top },
                BorderStyle::Solid,
            )
        }
        Body::Shell | Body::Wire => {
            gpui::quad(bounds, px(0.0), Rgba { a: 0.0, ..side }, Edges::all(px(1.0)), side, BorderStyle::Solid)
        }
    };
    window.paint_quad(quad);
}

/// All twelve edges of `aabb` (a cut object's wireframe).
pub(super) fn wire(window: &mut Window, pr: &Projector, aabb: &Aabb, color: Rgba) {
    let (lo, hi) = (aabb.min, aabb.max);
    let corner = |i: usize| {
        let pick = |bit: usize, a: f32, b: f32| if i & bit != 0 { b } else { a };
        vec3(pick(1, lo.x, hi.x), pick(2, lo.y, hi.y), pick(4, lo.z, hi.z))
    };
    let mut path = None;
    for i in 0..8 {
        for bit in [1, 2, 4] {
            if i & bit == 0
                && let Some((a, b)) = pr.segment(corner(i), corner(i | bit))
            {
                line_quad(&mut path, a, b, sm::WIRE_WIDTH);
            }
        }
    }
    ground::paint(window, path, color);
}

/// The red rim around the closed top of a pedestal without access.
pub(super) fn rim(window: &mut Window, pr: &Projector, aabb: &Aabb, dist: f32, c: &ScapeColors, poly: &mut Poly) {
    let (lo, hi) = (aabb.min, aabb.max);
    if pr.eye().y <= hi.y {
        return;
    }
    let top = [vec3(lo.x, hi.y, lo.z), vec3(hi.x, hi.y, lo.z), vec3(hi.x, hi.y, hi.z), vec3(lo.x, hi.y, hi.z)];
    if pr.polygon(&top, poly) {
        outline(window, poly.points(), sm::RIM_WIDTH, sm::fog(c.denied_rim, c.horizon, dist));
    }
}
