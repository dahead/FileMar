//! The landscape's ground: sky (with its stars) and ground, the grid out to the draw distance and the lines between
//! the platforms, fogged with the distance in a few bands (one path per band: GPUI's cost is per primitive), the
//! lit trail over them, the road under the pointer lit and the chosen road in front of the others. Every line is a
//! quad of two triangles (no stroke tessellation), clipped to the viewport by the projector.

use crate::model;
use crate::model::Camera;
use crate::model::{Link, RoadId, Scene};
use crate::model::{P2, Projector};
use crate::model::{Vec3, vec3};
use crate::theme::{self as sm, ScapeColors};
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Painter, faded};
use filemar_ui_base::theme::mix;
use gpui::{Path, Pixels, Rgba, Window, linear_color_stop, linear_gradient, point, px};

/// One path per fog band, nearest first.
type Bands = [Option<Path<Pixels>>; sm::FOG_BANDS];

/// The fog band of distance `dist`.
fn band(dist: f32) -> usize {
    (sm::fog_amount(dist) * (sm::FOG_BANDS - 1) as f32).round() as usize
}

/// Paints each band in `color` fogged as far as the band.
fn paint_bands(window: &mut Window, bands: Bands, color: Rgba, c: &ScapeColors) {
    for (k, path) in bands.into_iter().enumerate() {
        paint(window, path, mix(color, c.horizon, k as f32 / (sm::FOG_BANDS - 1) as f32));
    }
}

/// The ground, with the sky above the horizon and a haze where they meet.
pub(super) fn sky_and_ground(pt: &mut Painter, pr: &Projector, camera: &Camera, area: Rect, c: &ScapeColors) {
    pt.rect(area, 0.0, c.ground);
    let far = camera.pos + camera.flat_forward() * 10_000.0;
    let Some(h) = pr.point(far) else { return };
    let y = h[1].clamp(area.top(), area.bottom());
    let haze = Rect::from_min_max(v2(area.left(), y), v2(area.right(), (y + area.height() * 0.35).min(area.bottom())));
    if haze.height() > 0.5 {
        let g = linear_gradient(180.0, linear_color_stop(c.horizon, 0.0), linear_color_stop(c.ground, 1.0));
        pt.window.paint_quad(gpui::fill(haze.bounds(), g));
    }
    if y > area.top() + 0.5 {
        let sky = Rect::from_min_max(area.min, v2(area.right(), y));
        let g = linear_gradient(180.0, linear_color_stop(c.sky_top, 0.0), linear_color_stop(c.horizon, 1.0));
        pt.window.paint_quad(gpui::fill(sky.bounds(), g));
        stars(pt, pr, camera, sky, c);
    }
}

/// The stars in the sky rectangle `sky`: fixed directions, so they keep their place while the camera walks and
/// turn with the view; fainter towards the horizon's haze.
fn stars(pt: &mut Painter, pr: &Projector, camera: &Camera, sky: Rect, c: &ScapeColors) {
    if c.stars <= 0.0 {
        return;
    }
    for i in 0..sm::STARS {
        let (dir, size, bright) = model::star(i);
        let Some(p) = pr.point(camera.pos + dir * 1000.0) else { continue };
        let at = v2(p[0], p[1]);
        if !sky.contains(at) {
            continue;
        }
        let haze = ((sky.bottom() - at.y) / (sky.height() * 0.4).max(1.0)).clamp(0.0, 1.0);
        let radius = 0.45 + size * size * size * 1.15;
        let alpha = (0.22 + bright * 0.7) * c.stars * haze;
        pt.circle_filled(at, radius, faded(c.star, alpha));
    }
}

/// The grid on the ground out to the draw distance: square rings around the camera, each in the fog color of its
/// middle and the far ones with fewer lines (chosen by their absolute index, so they do not flicker while walking).
pub(super) fn grid(window: &mut Window, pr: &Projector, camera: &Camera, c: &ScapeColors) {
    let s = sm::GRID_SPACING;
    let (ix, iz) = ((camera.pos.x / s).round() as i32, (camera.pos.z / s).round() as i32);
    let (cx, cz) = (ix as f32 * s, iz as f32 * s);
    let h2 = camera.pos.y * camera.pos.y;
    let mut bands = Bands::default();
    let mut r0 = 0.0f32;
    for (r1, stride) in sm::GRID_RINGS {
        if (r0 * r0 + h2).sqrt() > sm::DRAW_DISTANCE {
            break;
        }
        let mid = (r0 + r1) * 0.5;
        let path = &mut bands[band((mid * mid + h2).sqrt())];
        let steps = (r1 / s) as i32;
        for i in -steps..=steps {
            let o = i as f32 * s;
            // The part of the line inside the ring: all of it outside the inner square, else its two ends.
            let spans = if o.abs() > r0 { [(-r1, r1), (0.0, 0.0)] } else { [(-r1, -r0), (r0, r1)] };
            for (along_x, index) in [(false, ix + i), (true, iz + i)] {
                if index.rem_euclid(stride) != 0 {
                    continue;
                }
                for (t0, t1) in spans.into_iter().filter(|(t0, t1)| t0 < t1) {
                    let (a, b) = if along_x {
                        (vec3(cx + t0, 0.0, cz + o), vec3(cx + t1, 0.0, cz + o))
                    } else {
                        (vec3(cx + o, 0.0, cz + t0), vec3(cx + o, 0.0, cz + t1))
                    };
                    if let Some((sa, sb)) = pr.segment(a, b) {
                        line_quad(path, sa, sb, sm::GRID_WIDTH);
                    }
                }
            }
        }
        r0 = r1;
    }
    paint_bands(window, bands, c.grid, c);
}

/// The lines between the platforms (dashed to a link or another file system) and the pruned folders' cut stubs,
/// fogged like the blocks and left out beyond the draw distance; the lit `trail` over them with a soft glow, the FSN view's wires to its search's matches
/// (`found`) in the beams' light, the road `hovered` (or the FSN view's wire `way` under the pointer) lit and wider,
/// the road `chosen` whole, widest and in front.
pub(super) fn links(window: &mut Window, pr: &Projector, scene: &Scene, lit: Lit<'_>, c: &ScapeColors) {
    let Lit { hovered, chosen, trail, found, way } = lit;
    let eye = pr.eye();
    let mut bands = Bands::default();
    let (mut hover, mut road) = (None, None);
    for l in scene.links() {
        if Some(l.road) == chosen {
            for (a, b) in dashes(l) {
                if let Some((a, b)) = pr.segment(a, b) {
                    line_quad(&mut road, a, b, sm::ROAD_WIDTH);
                }
            }
            continue;
        }
        let near = eye.distance_to_segment(l.a, l.b);
        if near > sm::DRAW_DISTANCE {
            continue;
        }
        let lit = Some(l.road) == hovered;
        let width = if lit { sm::ROAD_HOVER_WIDTH } else { sm::LINK_WIDTH };
        if l.dashed {
            for (a, b) in dashes(l) {
                let Some((sa, sb)) = pr.segment(a, b) else { continue };
                let path = if lit { &mut hover } else { &mut bands[band(a.lerp(b, 0.5).distance(eye))] };
                line_quad(path, sa, sb, width);
            }
            continue;
        }
        let far = l.a.distance(eye).max(l.b.distance(eye));
        // A line within one fog band is one piece; a long one is cut so each piece gets its own band.
        let pieces = if band(near) == band(far) { 1.0 } else { (l.a.distance(l.b) / sm::LINK_PIECE).ceil().max(1.0) };
        for i in 0..pieces as u32 {
            let (a, b) = (l.a.lerp(l.b, i as f32 / pieces), l.a.lerp(l.b, (i + 1) as f32 / pieces));
            let Some((sa, sb)) = pr.segment(a, b) else { continue };
            let path = if lit { &mut hover } else { &mut bands[band(a.lerp(b, 0.5).distance(eye))] };
            line_quad(path, sa, sb, width);
        }
    }
    for s in scene.stubs() {
        let dist = eye.distance_to_segment(s.a, s.b);
        if dist <= sm::DRAW_DISTANCE
            && let Some((sa, sb)) = pr.segment(s.a, s.b)
        {
            line_quad(&mut bands[band(dist)], sa, sb, sm::LINK_WIDTH);
        }
    }
    paint_bands(window, bands, c.link, c);
    for w in way.windows(2) {
        if let Some((sa, sb)) = pr.segment(w[0], w[1]) {
            line_quad(&mut hover, sa, sb, sm::ROAD_HOVER_WIDTH);
        }
    }
    for (lines, color, glow_color) in [(trail, c.trail, c.trail_glow), (found, c.beam, c.beam_glow)] {
        let (mut glow, mut lit) = (None, None);
        for &(a, b) in lines {
            if eye.distance_to_segment(a, b) > sm::DRAW_DISTANCE {
                continue;
            }
            if let Some((sa, sb)) = pr.segment(a, b) {
                line_quad(&mut glow, sa, sb, sm::TRAIL_WIDTH * sm::TRAIL_GLOW);
                line_quad(&mut lit, sa, sb, sm::TRAIL_WIDTH);
            }
        }
        paint(window, glow, glow_color);
        paint(window, lit, color);
    }
    paint(window, hover, c.road_hover);
    paint(window, road, c.road);
}

/// Straight lines on the ground.
type Lines<'a> = &'a [(Vec3, Vec3)];

/// What is lit on the ground.
pub(super) struct Lit<'a> {
    /// The road under the pointer and the chosen one.
    pub(super) hovered: Option<RoadId>,
    pub(super) chosen: Option<RoadId>,
    /// The lit trail and the FSN view's wires to its search's matches.
    pub(super) trail: Lines<'a>,
    pub(super) found: Lines<'a>,
    /// The way of the FSN view's wire under the pointer.
    pub(super) way: &'a [Vec3],
}

/// The pieces of `l` to draw: its dashes when it is dashed, else all of it.
fn dashes(l: &Link) -> impl Iterator<Item = (Vec3, Vec3)> {
    let len = l.a.distance(l.b);
    let n = if l.dashed && len > 0.0 { (len / sm::DASH_PERIOD).ceil() as u32 } else { 1 };
    (0..n).map(move |i| {
        if !l.dashed {
            return (l.a, l.b);
        }
        let t = i as f32 * sm::DASH_PERIOD / len;
        (l.a.lerp(l.b, t), l.a.lerp(l.b, (t + sm::DASH / len).min(1.0)))
    })
}

fn pp(p: P2) -> gpui::Point<Pixels> {
    point(px(p[0]), px(p[1]))
}

/// Adds the line `a`–`b` of `width` pixels to `path` as two triangles (no stroke tessellation), its ends reaching
/// half the width beyond `a` and `b` so lines meeting at a corner or a junction leave no notch.
pub(super) fn line_quad(path: &mut Option<Path<Pixels>>, a: P2, b: P2, width: f32) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.01 {
        return;
    }
    let half = width * 0.5;
    let (ux, uy) = (dx / len * half, dy / len * half);
    let (nx, ny) = (-uy, ux);
    let (a, b) = ([a[0] - ux, a[1] - uy], [b[0] + ux, b[1] + uy]);
    let c = [[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]].map(pp);
    let path = path.get_or_insert_with(|| Path::new(c[0]));
    let solid = (point(0.0, 1.0), point(0.0, 1.0), point(0.0, 1.0));
    path.push_triangle((c[0], c[1], c[2]), solid);
    path.push_triangle((c[0], c[2], c[3]), solid);
}

pub(super) fn paint(window: &mut Window, path: Option<Path<Pixels>>, color: Rgba) {
    if let Some(path) = path {
        window.paint_path(path, color);
    }
}
