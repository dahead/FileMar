//! The green landscape outside the window: a meadow with flowers and a few trees that rises to hills, with woods and
//! mountains behind ([`Land`]). It is painted once; the light of the day only changes how bright and warm it is.

use super::outside::{Dome, Scatter, aside, color, texture};
use crate::model::Daylight;
use gpui::space::glam::{Vec2, Vec3};
use gpui::space::{LinearRgb, Object};
use gpui::{App, Global};

/// The picture's size in pixels: half the way around, and from above the mountains to straight below.
const WIDTH: usize = 2880;
const HEIGHT: usize = 1100;
/// How high (degrees) over the horizon the picture begins; it ends straight below.
const TOP: f32 = 8.0;
/// Near the horizon the picture's rows are this much closer to each other than on average.
const DENSER: f32 = 0.42;
/// How high (meters) the eyes are over the meadow.
const EYES: f32 = 3.4;

/// The painted landscape, the same for all windows. Cloning shares it.
#[derive(Clone)]
pub(super) struct Land(Object);

impl Global for Land {}

impl Land {
    /// The landscape as far as it is painted. That takes a while and is done once by a worker; until then it is seen
    /// roughly, and the windows are painted again when it is there.
    pub(super) fn painted(cx: &mut App) -> Land {
        /// How many times fewer pixels a rough picture is wide and high.
        const ROUGHER: usize = 12;
        if let Some(land) = cx.try_global::<Land>() {
            return land.clone();
        }
        let rough = Land::paint(WIDTH / ROUGHER, HEIGHT / ROUGHER);
        cx.set_global(rough.clone());
        filemar_ui_base::worker::run_app(
            cx,
            "office-meadow",
            || Land::paint(WIDTH, HEIGHT),
            |land, cx| {
                if let Some(land) = land {
                    cx.set_global(land);
                    cx.refresh_windows();
                }
            },
        );
        rough
    }

    fn paint(width: usize, height: usize) -> Land {
        let dome = Dome {
            radius: 80.0,
            columns: 120,
            rows: 10,
            up: |share| up(share).to_radians(),
            top: |aside| share(mountains(aside.to_degrees())),
        };
        Land(dome.object(texture(width, &painted(width, height))))
    }

    pub(super) fn is(&self, other: &Land) -> bool {
        self.0.mesh.id() == other.0.mesh.id()
    }

    pub(super) fn lit(&self, daylight: Daylight) -> Object {
        let mut land = self.0.clone();
        land.material.glow = shine(daylight);
        land
    }
}

/// How much of its colors is seen.
fn shine(daylight: Daylight) -> LinearRgb {
    const NIGHT: Vec3 = Vec3::new(0.02, 0.028, 0.06);
    const DUSK: Vec3 = Vec3::new(1.0, 0.66, 0.46);
    let light = NIGHT.lerp(Vec3::ONE, daylight.day()) * Vec3::ONE.lerp(DUSK, daylight.dusk() * 0.8);
    LinearRgb::new(light.x, light.y, light.z)
}

/// How high (degrees) over the horizon the picture is at a share of its height.
fn up(share: f32) -> f32 {
    TOP - (TOP + 90.0) * share * (DENSER + (1.0 - DENSER) * share)
}

/// The share of the picture's height that is `up` degrees over the horizon.
fn share(up: f32) -> f32 {
    let (rest, down) = (1.0 - DENSER, (TOP - up) / (TOP + 90.0));
    ((DENSER * DENSER + 4.0 * rest * down).sqrt() - DENSER) / (2.0 * rest)
}

/// The upper edges (degrees over the horizon) of what lies behind each other, `aside` degrees to the right.
fn mountains(aside: f32) -> f32 {
    4.6 + 1.3 * (aside * 0.071 + 0.6).sin() + 0.7 * (aside * 0.173).sin() + 0.25 * (aside * 0.41 + 2.0).sin()
}

fn woods(aside: f32) -> f32 {
    let crowns = noise(Vec2::new(aside * 2.6, 3.0)) * 0.5 + noise(Vec2::new(aside * 6.1, 9.0)) * 0.22;
    2.3 + 0.8 * (aside * 0.053 + 2.2).sin() + 0.35 * (aside * 0.12).sin() + crowns
}

fn hills(aside: f32) -> f32 {
    1.2 + 0.9 * (aside * 0.047 - 0.7).sin() + 0.3 * (aside * 0.11 + 1.0).sin()
}

fn crest(aside: f32) -> f32 {
    -1.1 + 0.5 * (aside * 0.06 + 1.9).sin()
}

/// Soft noise from 0 to 1 that changes once per unit.
fn noise(at: Vec2) -> f32 {
    let cell = at.floor();
    let within = at - cell;
    let soft = within * within * (3.0 - 2.0 * within);
    let corner = |x: f32, y: f32| scattered(cell + Vec2::new(x, y));
    let mix = |from: f32, to: f32, part: f32| from + (to - from) * part;
    mix(mix(corner(0.0, 0.0), corner(1.0, 0.0), soft.x), mix(corner(0.0, 1.0), corner(1.0, 1.0), soft.x), soft.y)
}

/// A number from 0 to 1 that is always the same for a cell and looks random.
fn scattered(cell: Vec2) -> f32 {
    let (x, y) = (cell.x as i32 as u32, cell.y as i32 as u32);
    let mut hash = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    hash = (hash ^ (hash >> 15)).wrapping_mul(0x2C1B_3C6D);
    hash = (hash ^ (hash >> 12)).wrapping_mul(0x297A_2D39);
    (hash ^ (hash >> 15)) as f32 / u32::MAX as f32
}

/// The pixels of a picture of this size, row by row from the top.
fn painted(width: usize, height: usize) -> Vec<Vec3> {
    /// Painters that share the work.
    const PAINTERS: usize = 4;
    let trees = trees();
    let mut pixels = vec![Vec3::ZERO; width * height];
    let band = height.div_ceil(PAINTERS);
    std::thread::scope(|scope| {
        for (index, rows) in pixels.chunks_mut(band * width).enumerate() {
            let trees = &trees;
            scope.spawn(move || {
                for (offset, pixel) in rows.iter_mut().enumerate() {
                    let (x, y) = (offset % width, index * band + offset / width);
                    let at = Vec2::new((x as f32 + 0.5) / width as f32, (y as f32 + 0.5) / height as f32);
                    let (aside, up) = (aside(at.x).to_degrees(), up(at.y));
                    let land = land(aside, up);
                    *pixel = trees.iter().fold(land, |below, tree| tree.over(below, aside, up)).min(Vec3::ONE);
                }
            });
        }
    });
    pixels
}

/// The color of the land without its trees.
fn land(aside: f32, up: f32) -> Vec3 {
    /// How soft (degrees) an edge is.
    const EDGE: f32 = 0.06;
    let below = |edge: f32| ((edge - up) / EDGE + 0.5).clamp(0.0, 1.0);
    let mut seen = color(0x9db7cf).lerp(color(0xb9ccd9), ((mountains(aside) - up) / 5.0).clamp(0.0, 1.0));
    let in_woods = below(woods(aside));
    if in_woods > 0.0 {
        let light = noise(Vec2::new(aside * 3.4, up * 5.0)) * 0.6 + noise(Vec2::new(aside * 9.0, up * 14.0)) * 0.4;
        let wood = color(0x4f7a62).lerp(color(0x7fa487), light);
        seen = seen.lerp(wood, in_woods);
    }
    let on_hills = below(hills(aside));
    if on_hills > 0.0 {
        // Fields of different greens.
        let field = noise(Vec2::new(aside * 0.16, up * 0.9 + aside * 0.02));
        let hill =
            color(0x86b368).lerp(color(0xb4cc7c), field) * (0.95 + 0.08 * noise(Vec2::new(aside * 5.0, up * 9.0)));
        seen = seen.lerp(hill, on_hills);
    }
    let on_meadow = below(crest(aside));
    if on_meadow > 0.0 { seen.lerp(grass(aside, up), on_meadow) } else { seen }
}

/// The meadow `aside` degrees to the right and `up` over the horizon, where that is below its crest.
fn grass(aside: f32, up: f32) -> Vec3 {
    let far = EYES / (-up).max(0.4).to_radians().tan().max(0.001);
    let (sin, cos) = aside.to_radians().sin_cos();
    let at = Vec2::new(far * sin, far * cos);
    // What is smaller than a few pixels there would only flicker.
    let seen = |size: f32| (size * 28.0 / far.max(1.0)).clamp(0.0, 1.0);
    let patches = noise(at / 7.0) * 0.6 + noise(at / 2.3 + 40.0) * 0.4;
    let tufts = (noise(at / 0.45) - 0.5) * seen(0.45);
    // Blades stand upright: they are seen as strokes away from the viewer.
    let blades = (noise(Vec2::new(aside * 5.5, far * 5.0 + noise(at * 3.0) * 4.0)) - 0.5) * seen(0.6);
    let green = color(0x4f8f36).lerp(color(0x86bb4c), patches);
    let green = green * (1.0 + 0.22 * tufts + 0.3 * blades);
    let haze = (far / 190.0).min(1.0) * 0.45;
    flowers(at, seen(0.35)).unwrap_or(green).lerp(color(0xa9c987), haze)
}

/// The flower that grows at a place (meters) of the meadow, if one does.
fn flowers(at: Vec2, seen: f32) -> Option<Vec3> {
    const CELL: f32 = 0.34;
    const COLORS: [u32; 4] = [0xfdfbf2, 0xffd93b, 0xfdfbf2, 0xe8608a];
    let cell = (at / CELL).floor();
    // They grow in groups.
    let grows = scattered(cell + 500.0) < 0.42 * noise(at / 3.1 + 90.0).powi(2) * 1.6;
    if !grows || seen < 0.2 {
        return None;
    }
    let middle = (cell + 0.25 + 0.5 * Vec2::new(scattered(cell + 11.0), scattered(cell + 77.0))) * CELL;
    let radius = 0.035 + 0.03 * scattered(cell + 131.0);
    let which = (scattered(cell + 211.0) * COLORS.len() as f32) as usize % COLORS.len();
    let away = at.distance(middle);
    (away < radius).then(|| if away < radius * 0.35 { color(0xe9b021) } else { color(COLORS[which]) })
}

/// A tree on the meadow, seen from the window; all in degrees.
struct Tree {
    aside: f32,
    /// Where it stands, and how high it is.
    foot: f32,
    height: f32,
    /// The balls of its crown as shares of its height from its foot, with their radius and how light they are.
    crown: Vec<(Vec2, f32, f32)>,
}

/// The farthest first.
fn trees() -> Vec<Tree> {
    /// Degrees to the right, the distance and the height in meters.
    const TREES: [(f32, f32, f32); 13] = [
        (-71.0, 120.0, 9.0),
        (-24.0, 115.0, 8.0),
        (-21.5, 112.0, 10.0),
        (-18.5, 110.0, 8.5),
        (36.0, 105.0, 9.0),
        (39.0, 102.0, 10.5),
        (8.0, 96.0, 8.0),
        (63.0, 90.0, 9.0),
        (-46.0, 78.0, 8.0),
        (-42.0, 74.0, 6.5),
        (22.0, 66.0, 7.0),
        (-8.0, 58.0, 5.5),
        (52.0, 52.0, 6.0),
    ];
    const BALLS: usize = 34;
    let mut scatter = Scatter(5);
    let tree = |(aside, far, meters): (f32, f32, f32)| {
        let mut ball = |_| {
            let turn = scatter.next() * std::f32::consts::TAU;
            let out = scatter.next().sqrt();
            let at = Vec2::new(turn.cos() * 0.3, turn.sin() * 0.27) * out + Vec2::Y * 0.64;
            // Light from above and from the left.
            let light = 0.5 + (at.y - 0.64) * 1.1 - at.x * 0.5 + (scatter.next() - 0.5) * 0.25;
            (at, 0.09 + 0.05 * scatter.next(), light.clamp(0.0, 1.0))
        };
        let mut crown: Vec<(Vec2, f32, f32)> = (0..BALLS).map(&mut ball).collect();
        // The dark ones are behind.
        crown.sort_by(|one, other| one.2.total_cmp(&other.2));
        let foot = -(EYES / far).atan().to_degrees();
        Tree { aside, foot, height: ((meters - EYES) / far).atan().to_degrees() - foot, crown }
    };
    TREES.into_iter().map(tree).collect()
}

impl Tree {
    /// The color `aside` degrees to the right and `up` over the horizon, where `below` is seen without the tree.
    fn over(&self, below: Vec3, aside: f32, up: f32) -> Vec3 {
        const TRUNK: f32 = 0.032;
        /// How soft an edge is, as a share of the height.
        const EDGE: f32 = 0.02;
        let at = Vec2::new(aside - self.aside, up - self.foot) / self.height;
        if at.x.abs() > 0.6 || !(-0.08..1.1).contains(&at.y) {
            return below;
        }
        let cover = |inside: f32| (inside / EDGE + 0.5).clamp(0.0, 1.0);
        let shadow = 1.0 - (at / Vec2::new(0.4, 0.06)).length();
        let mut seen = below * (1.0 - 0.35 * (shadow * 3.0).clamp(0.0, 1.0));
        if at.y > 0.0 && at.y < 0.6 {
            seen = seen.lerp(color(0x5c4630), cover(TRUNK - at.x.abs()));
        }
        for &(middle, radius, light) in &self.crown {
            let leaves = color(0x2f5f2c).lerp(color(0x7eab45), light);
            seen = seen.lerp(leaves, cover(radius - at.distance(middle)));
        }
        seen
    }
}
