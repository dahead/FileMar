//! The level drawn into a small image on the CPU: the sky (or a cave's rock) in bands, two background layers moving
//! slower than the camera (parallax, still with reduced motion), the ground with the tunnels under it (`ground`), the
//! folders' openings in the tunnels' walls (`openings`), the lifts and springs (`lifts`), the platforms
//! (`platforms`), the secret areas, the ways at both ends, the objects with their looks (a flag on tagged ones, a
//! checkered one on the file opened last, an outline on the one the character stands at, sparkles on new ones,
//! weathered old ones, see-through hidden ones, copies behind a stack), the search dog, the character, and the
//! closing circle of a door's transition. Nothing here allocates once the image has its size.

use super::art::{self, CRITTER_KEY, CharacterFrame, Theme, Tiles, WAY_H, WAY_W};
use super::finds::FindMark;
use crate::model::{Exhibit, Facing, FileProblem, Level, LevelEnd, Secret, Span, Spot, TILE_PX};
use filemar_fs::listing::ItemIx;
use filemar_ui_base::geom::{V2, v2};
use filemar_view::art::{ACCENT_KEY, Tex, mix, noise, scale};
use filemar_view::file_age::FileAge;
use filemar_view::icon::{Entrance, Thumbnail};

const T: f32 = TILE_PX as f32;
/// How high a secret alcove rises over the ground of its hidden files (tiles).
const SECRET_H: f32 = 2.2;

/// The image the level is drawn into.
pub(super) type Canvas = filemar_view::explore::pixel_canvas::PixelCanvas;

impl Exhibit {
    /// How tall an object showing this is drawn (level pixels).
    pub(super) fn height(self) -> f32 {
        match self {
            Exhibit::Problem(_) => 16.0 * crate::theme::CRITTER_SCALE,
            Exhibit::File(_) => super::sprites::SIZE as f32,
            Exhibit::Folder(_) => super::openings::TALL,
        }
    }
}

impl FileProblem {
    /// The color of the critter standing for a file with this problem.
    pub(super) fn color(self) -> u32 {
        match self {
            FileProblem::EmptyFile => 0xFFD8DCE8,
            FileProblem::BrokenLink => 0xFFA070E0,
            FileProblem::Duplicate => 0xFFF09040,
        }
    }
}

/// How an object looks besides what it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ObjLook {
    /// Selected: a flag beside it.
    pub(crate) tagged: bool,
    /// The character stands at it: an outline.
    pub(crate) at: bool,
    /// A hidden file: see-through.
    pub(crate) hidden: bool,
    /// A stack of related files: copies of the front file's look show behind it.
    pub(crate) stack: bool,
    /// Recently changed files sparkle, old ones are weathered.
    pub(crate) age: FileAge,
    /// The filter's search: a beam over a match, a miss fades.
    pub(crate) find: FindMark,
    /// The file opened last in the folder: a checkered flag.
    pub(crate) opened_last: bool,
}

impl ObjLook {
    /// A file with nothing to show about it.
    pub(crate) const PLAIN: ObjLook = ObjLook {
        tagged: false,
        at: false,
        hidden: false,
        stack: false,
        age: FileAge::Normal,
        find: FindMark::Plain,
        opened_last: false,
    };
}

/// An object as drawn this frame (image pixels relative to the level, not to the camera).
#[derive(Clone, Copy)]
pub(super) struct ObjDraw {
    pub(crate) item: ItemIx,
    pub(crate) exhibit: Exhibit,
    /// The middle and the bottom (the floor it stands on, or above it while dropping in).
    pub(crate) x: f32,
    pub(crate) y: f32,
    /// The floor over it, where a beam over it starts (`None`: the open sky).
    pub(crate) ceiling: Option<f32>,
    pub(crate) look: ObjLook,
    pub(crate) alpha: f32,
    /// A number that stays with the item (where its sparkles are).
    pub(crate) seed: u32,
}

pub(super) struct Scene<'a> {
    /// How visible the paintings' pictures are; `None`: they show none, only their placeholders.
    pub(crate) entrance: Option<Entrance>,
    pub(crate) level: &'a Level,
    pub(crate) theme: Theme,
    pub(crate) tiles: &'a Tiles,
    /// The level pixel at the image's top left.
    pub(crate) cam: V2,
    /// 1: the background layers move slower than the camera; 0: they stand still.
    pub(crate) parallax: f32,
    pub(crate) seed: u32,
    pub(crate) objects: &'a [ObjDraw],
    pub(crate) openings: &'a [super::openings::OpeningDraw],
    pub(crate) platforms: &'a [super::platforms::PlatformDraw],
    /// Where the lifts' cabins are.
    pub(crate) cabins: &'a super::lifts::Cabins,
    /// The paintings' pictures by item (`thumbs`).
    pub(crate) thumbs: &'a std::collections::HashMap<ItemIx, super::thumbs::Painting>,
    /// The character: feet (level pixels), frame, the way it faces, carrying.
    pub(crate) player: V2,
    pub(crate) frame: CharacterFrame,
    pub(crate) facing: Facing,
    pub(crate) carrying: bool,
    /// Its width and height as shares of its own (it is squashed when it lands).
    pub(crate) squash: V2,
    /// A spring is throwing it up.
    pub(crate) launched: bool,
    pub(crate) dog: Option<super::search_dog::DogDraw>,
    pub(crate) puffs: &'a super::puffs::Puffs,
    /// The door transition's circle (1: open, 0: closed), around the character.
    pub(crate) iris: Option<f32>,
    pub(crate) accent: u32,
    /// Seconds, for the sparkles (they stand still while nothing moves).
    pub(crate) time: f32,
}

/// How a texture is put down.
#[derive(Clone, Copy)]
pub(super) struct Ink {
    pub(crate) alpha: f32,
    pub(crate) flip: bool,
    /// Every pixel in this color (an outline).
    pub(crate) solid: Option<u32>,
    pub(crate) weathered: bool,
    pub(crate) accent: u32,
    pub(crate) critter: u32,
}

impl Ink {
    pub(crate) fn new(accent: u32) -> Ink {
        Ink { alpha: 1.0, flip: false, solid: None, weathered: false, accent, critter: 0 }
    }
}

pub(super) fn render(c: &mut Canvas, s: &Scene, buffers: &mut super::backdrop::BackdropBuffers) {
    super::backdrop::paint(c, s, buffers);
    let cam = v2(s.cam.x.round(), s.cam.y.round());
    let (cx, cy) = (cam.x, cam.y);
    super::ground::ground(c, s, cam);
    for o in s.openings {
        super::openings::paint(c, o, cam, s.accent, s.time);
        if o.find == FindMark::Match {
            let (top, bottom) = (o.ceiling - cy, o.floor - super::openings::TALL - cy);
            beam(c, o.x - cx, (Some(top), bottom), super::openings::TALL / 2.0, s.accent);
        }
        if o.tagged {
            let half = super::openings::TALL / 2.0;
            flag(c, o.x - cx + half + 1.0, o.floor - cy, 2.0 * half, s.accent, s.time);
        }
    }
    super::lifts::paint(c, s, cam);
    for p in s.platforms {
        super::platforms::paint(c, s, p, cam);
    }
    let dark = mix(s.theme.fill, 0xFF000000, 0.55);
    for &Secret { span: Span { x0, x1 }, floor } in &s.level.secrets {
        let (a, b) = (x0 * T - cx, x1 * T - cx);
        let top = (floor - SECRET_H) * T - cy;
        fill(c, a as i32, top as i32, b as i32, (floor * T - cy) as i32, |x, y| {
            if noise(x, y, 41) > 0.93 { scale(dark, 1.3) } else { dark }
        });
    }
    super::ground::fan_rim(c, s, cam);
    let a = art::art();
    let ink = Ink::new(s.accent);
    for floor in s.level.long_floors() {
        way(c, &a.way_up, s.level.way(LevelEnd::Start, floor), cam, ink);
        way(c, &a.way_on, s.level.way(LevelEnd::End, floor), cam, ink);
    }
    for o in s.objects.iter().filter(|o| o.look.find == FindMark::Match) {
        let half = object_size(o).0 / 2.0;
        beam(c, o.x - cx, (o.ceiling.map(|y| y - cy), o.y - cy - object_size(o).1), half, s.accent);
    }
    for o in s.objects {
        object(c, o, cam, s);
    }
    if let Some(dog) = &s.dog {
        super::search_dog::paint(c, dog, cam, s.accent);
    }
    player(c, s, cam);
    s.puffs.paint(c, cam);
    if let Some(k) = s.iris {
        iris(c, v2(s.player.x - cx, s.player.y - cy - T / 2.0), k);
    }
}

/// The pipe `tex` of a way standing at `at`.
fn way(c: &mut Canvas, tex: &Tex, at: Spot, cam: V2, ink: Ink) {
    blit(c, tex, at.x * T - cam.x - WAY_W as f32 / 2.0, at.y * T - cam.y - WAY_H as f32, 1.0, ink);
}

/// Fills the image rectangle `x0..x1`, `y0..y1` (clipped) with `f(x, y)`.
pub(super) fn fill(c: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, f: impl Fn(usize, usize) -> u32) {
    let (x0, x1) = (x0.max(0) as usize, (x1.max(0) as usize).min(c.w));
    let (y0, y1) = (y0.max(0) as usize, (y1.max(0) as usize).min(c.h));
    for y in y0..y1 {
        for x in x0..x1 {
            c.px[y * c.w + x] = f(x, y);
        }
    }
}

/// `tex` at `scale_by` with its top left at `(x, y)`, nearest-neighbor.
pub(super) fn blit(c: &mut Canvas, tex: &Tex, x: f32, y: f32, scale_by: f32, ink: Ink) {
    blit_stretched(c, tex, v2(x, y), v2(scale_by, scale_by), ink);
}

/// `tex` stretched by `by` in width and height with its top left at `(x, y)`, nearest-neighbor.
fn blit_stretched(c: &mut Canvas, tex: &Tex, V2 { x, y }: V2, by: V2, ink: Ink) {
    let (dw, dh) = ((tex.w as f32 * by.x).round() as i32, (tex.h as f32 * by.y).round() as i32);
    let (x0, y0) = (x.round() as i32, y.round() as i32);
    for dy in 0..dh {
        let py = y0 + dy;
        if py < 0 || py >= c.h as i32 {
            continue;
        }
        let sy = ((dy as f32 / by.y) as usize).min(tex.h - 1);
        for dx in 0..dw {
            let px = x0 + dx;
            if px < 0 || px >= c.w as i32 {
                continue;
            }
            let mut sx = ((dx as f32 / by.x) as usize).min(tex.w - 1);
            if ink.flip {
                sx = tex.w - 1 - sx;
            }
            let mut p = tex.px[sy * tex.w + sx];
            if p >> 24 == 0 {
                continue;
            }
            p = match p {
                ACCENT_KEY => ink.accent,
                CRITTER_KEY => scale(ink.critter, 0.85 + (sy as f32 / tex.h as f32) * 0.3),
                _ => p,
            };
            if let Some(solid) = ink.solid {
                p = solid;
            } else if ink.weathered {
                p = scale(mix(p, 0xFF8A8478, 0.45), 0.8);
            }
            let i = py as usize * c.w + px as usize;
            c.px[i] = if ink.alpha >= 1.0 { p } else { mix(c.px[i], p, ink.alpha.max(0.0)) };
        }
    }
}

/// Pixels `px` (rows `w` wide) with their top left at `(x, y)`, `alpha` of the way over what is there.
fn paste(c: &mut Canvas, px: &[u32], w: usize, (x, y): (i32, i32), alpha: f32) {
    for (row, line) in px.chunks_exact(w).enumerate() {
        let py = y + row as i32;
        if py < 0 || py >= c.h as i32 {
            continue;
        }
        for (col, &p) in line.iter().enumerate() {
            let qx = x + col as i32;
            if qx >= 0 && qx < c.w as i32 {
                let i = py as usize * c.w + qx as usize;
                c.px[i] = if alpha >= 1.0 { p } else { mix(c.px[i], p, alpha.max(0.0)) };
            }
        }
    }
}

/// The texture of object `o` and the scale it is drawn at (`None`: a folder's opening, drawn on its own).
fn object_tex(o: &ObjDraw) -> Option<(&'static Tex, f32)> {
    match o.exhibit {
        Exhibit::File(class) => Some((super::sprites::sprites().of(class), 1.0)),
        Exhibit::Problem(_) => Some((&art::art().critter, crate::theme::CRITTER_SCALE)),
        Exhibit::Folder(_) => None,
    }
}

/// The width and height object `o` is drawn at (image pixels).
fn object_size(o: &ObjDraw) -> (f32, f32) {
    object_tex(o).map_or((0.0, 0.0), |(tex, k)| (tex.w as f32 * k, tex.h as f32 * k))
}

/// A beam of light in the accent color standing over a match of the filter's search: from `top` (the floor over it,
/// or the image's top) down to `bottom` (the match's top), `half` wide on each side of `x`, fading out upwards,
/// brightest along its middle.
fn beam(c: &mut Canvas, x: f32, (top, bottom): (Option<f32>, f32), half: f32, accent: u32) {
    let (x0, x1, bottom) = ((x - half).round() as i32, (x + half).round() as i32, bottom.round() as i32);
    let top = top.map_or(0, |y| y.round() as i32);
    let (lo, hi) = (x0.max(0), x1.min(c.w as i32));
    let height = (bottom - top).max(1) as f32;
    for py in top.max(0)..bottom.min(c.h as i32) {
        let rise = (py - top) as f32 / height;
        for px in lo..hi {
            let side = 1.0 - ((px as f32 - x).abs() / half.max(1.0)).min(1.0);
            let a = crate::theme::BEAM_ALPHA * rise * (0.35 + 0.65 * side);
            let i = py as usize * c.w + px as usize;
            c.px[i] = mix(c.px[i], accent, a);
        }
    }
}

fn object(c: &mut Canvas, o: &ObjDraw, cam: V2, s: &Scene) {
    let (cx, cy) = (cam.x, cam.y);
    let Some((tex, scale_by)) = object_tex(o) else { return };
    let (w, h) = (tex.w as f32 * scale_by, tex.h as f32 * scale_by);
    let (x, y) = (o.x - cx - w / 2.0, o.y - cy - h);
    if x + w < -8.0 || x > c.w as f32 + 8.0 {
        return;
    }
    let mut ink = Ink::new(s.accent);
    ink.alpha = o.alpha * if o.look.hidden { 0.6 } else { 1.0 } * o.look.find.opacity();
    if let Exhibit::Problem(problem) = o.exhibit {
        ink.critter = problem.color();
    }
    if o.look.at {
        let outline = Ink { solid: Some(s.accent), ..ink };
        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
            blit(c, tex, x + dx, y + dy, scale_by, outline);
        }
    }
    ink.weathered = o.look.age == FileAge::Old;
    if o.look.stack {
        let back = Ink { alpha: ink.alpha * 0.75, ..ink };
        for k in [2.0, 1.0] {
            let off = k * crate::theme::STACK_OFFSET;
            blit(c, tex, x - off, y - off, scale_by, Ink { weathered: true, ..back });
        }
    }
    blit(c, tex, x, y, scale_by, ink);
    if let (Some(entrance), Some(area)) = (s.entrance, super::thumbs::picture_area(o.exhibit)) {
        let at = ((x + area.left as f32).round() as i32, (y + area.top as f32).round() as i32);
        let painting = s.thumbs.get(&o.item);
        // The bright placeholder comes into view like the picture, out of a dark canvas.
        let placeholder = match painting {
            Some(painting) => entrance.under(painting.arrived, None),
            None => entrance.stand_in(&Thumbnail::Unasked),
        };
        if placeholder < 1.0 {
            let dark = vec![crate::theme::DARK_CANVAS; area.w * area.h];
            paste(c, &dark, area.w, at, ink.alpha * (1.0 - placeholder));
        }
        if let Some(painting) = painting {
            paste(c, &painting.pixels, area.w, at, ink.alpha * entrance.image(painting.arrived));
        }
    }
    if o.look.age == FileAge::Recent {
        for k in 0..3u32 {
            let seed = o.seed.wrapping_add(k * 7919);
            let sx = x + noise(seed as usize, 1, 61) * w;
            let sy = y - 2.0 + noise(seed as usize, 2, 61) * h * 0.6;
            let phase = ((s.time * 2.5 + noise(seed as usize, 3, 61) * 3.0) as u32) % 3;
            sparkle(c, sx, sy, phase);
        }
    }
    if o.look.opened_last {
        super::last_opened::flag(c, x, o.y - cy, h, s.time);
    }
    if o.look.tagged {
        flag(c, x + w + 1.0, o.y - cy, h.max(16.0), s.accent, s.time);
    }
}

/// A four-pointed sparkle, small, large or off.
pub(super) fn sparkle(c: &mut Canvas, x: f32, y: f32, phase: u32) {
    let (x, y) = (x.round() as i32, y.round() as i32);
    let arm = match phase {
        0 => 1,
        1 => 2,
        _ => return,
    };
    for d in -arm..=arm {
        put(c, x + d, y, if d == 0 { 0xFFFFFFFF } else { 0xFFFFF0A0 });
        put(c, x, y + d, if d == 0 { 0xFFFFFFFF } else { 0xFFFFF0A0 });
    }
}

pub(super) fn put(c: &mut Canvas, x: i32, y: i32, p: u32) {
    if x >= 0 && y >= 0 && (x as usize) < c.w && (y as usize) < c.h {
        c.px[y as usize * c.w + x as usize] = p;
    }
}

/// The tag flag: a pole beside the object with a small flag in the accent color.
pub(super) fn flag(c: &mut Canvas, x: f32, floor: f32, height: f32, accent: u32, time: f32) {
    let (x, top, bottom) = (x.round() as i32, (floor - height - 6.0).round() as i32, floor.round() as i32);
    fill(c, x, top, x + 1, bottom, |_, _| 0xFF2A2A30);
    let wave = ((time * 4.0) as i32) & 1;
    for r in 0..5 {
        let len = 7 - (r - 2i32).abs() + if r % 2 == wave { 0 } else { -1 };
        fill(c, x + 1, top + r, x + 1 + len, top + r + 1, |_, _| accent);
    }
}

fn player(c: &mut Canvas, s: &Scene, cam: V2) {
    let a = art::art();
    let tex = a.frame(s.frame);
    let size = v2((tex.w as f32 * s.squash.x).round(), (tex.h as f32 * s.squash.y).round());
    let (x, y) = ((s.player.x - cam.x - size.x / 2.0).round(), (s.player.y - cam.y - size.y).round());
    let mut ink = Ink::new(s.accent);
    // The art faces right.
    ink.flip = s.facing == Facing::Left;
    if s.carrying {
        let px = if ink.flip { x + 12.0 } else { x - 1.0 };
        blit(c, &a.pack, px, y + 6.0, 1.0, ink);
    }
    blit_stretched(c, tex, v2(x, y), s.squash, ink);
}

/// Darkens everything outside a circle around `(x, y)` that is `k` of the way open.
fn iris(c: &mut Canvas, V2 { x, y }: V2, k: f32) {
    let r = k.clamp(0.0, 1.0) * ((c.w * c.w + c.h * c.h) as f32).sqrt();
    let r2 = r * r;
    for py in 0..c.h {
        for px in 0..c.w {
            let (dx, dy) = (px as f32 - x, py as f32 - y);
            if dx * dx + dy * dy > r2 {
                c.px[py * c.w + px] = 0xFF000000;
            }
        }
    }
}
