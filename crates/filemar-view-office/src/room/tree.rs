//! Painted trees ([`Tree`]): a trunk that forks into branches, and over them the balls of leaves or blossoms the season
//! gives them ([`Foliage`]).

use super::outside::{Scatter, color};
use gpui::space::glam::{Vec2, Vec3};
use std::f32::consts::TAU;

/// The colors of a tree's crown.
#[derive(Clone, Copy, Debug)]
pub(super) struct Foliage {
    pub(super) shaded: Vec3,
    pub(super) lit: Vec3,
    /// The color some of the lit ones have instead.
    pub(super) other: Vec3,
    /// How large its balls are, 1 for a dense crown; between smaller ones the branches are seen.
    pub(super) dense: f32,
}

/// How a tree looks in a season.
#[derive(Clone, Copy, Debug)]
pub(super) struct Dress {
    pub(super) trunk: Vec3,
    /// The thinnest branches.
    pub(super) twigs: Vec3,
    /// `None` for a bare tree.
    pub(super) foliage: Option<Foliage>,
}

/// How closely one looks at a tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Detail {
    /// It stands far away.
    Far,
    /// It fills a picture.
    Near,
}

impl Detail {
    /// The balls of a crown.
    fn balls(self) -> usize {
        match self {
            Detail::Far => 46,
            Detail::Near => 620,
        }
    }

    /// The least radius of a ball, and how much larger some are.
    fn ball_radius(self) -> (f32, f32) {
        match self {
            Detail::Far => (0.09, 0.05),
            Detail::Near => (0.02, 0.026),
        }
    }

    /// How often the trunk forks.
    fn forks(self) -> usize {
        match self {
            Detail::Far => 4,
            Detail::Near => 6,
        }
    }

    /// How soft an edge is.
    fn edge(self) -> f32 {
        match self {
            Detail::Far => 0.02,
            Detail::Near => 0.004,
        }
    }
}

/// A piece of the trunk or of a branch, half as wide as `wide` says at its ends.
#[derive(Clone, Copy, Debug)]
struct Branch {
    from: Vec2,
    to: Vec2,
    wide: (f32, f32),
    color: Vec3,
}

#[derive(Clone, Copy, Debug)]
struct Ball {
    middle: Vec2,
    radius: f32,
    color: Vec3,
}

/// A tree whose parts are measured in shares of its height from its foot, x to the right and y up.
pub(super) struct Tree {
    /// Where it stands and how high it is, in the units of the picture.
    foot: Vec2,
    height: f32,
    edge: f32,
    branches: Vec<Branch>,
    crown: Vec<Ball>,
}

impl Tree {
    pub(super) fn grown(foot: Vec2, height: f32, detail: Detail, dress: Dress, scatter: &mut Scatter) -> Tree {
        /// The trunk up to where it forks.
        const TRUNK: Vec2 = Vec2::new(0.0, 0.34);
        const WIDE: f32 = 0.032;
        const NARROWER: f32 = 0.72;
        let fork = WIDE * NARROWER;
        let trunk = Branch { from: Vec2::ZERO, to: TRUNK, wide: (WIDE, fork), color: dress.trunk };
        let mut branches = vec![trunk];
        let mut ends = vec![(TRUNK, 0.0_f32, 0.2_f32, fork)];
        for level in 1..=detail.forks() {
            let color = dress.trunk.lerp(dress.twigs, level as f32 / detail.forks() as f32);
            let mut next = Vec::new();
            for (from, leaning, long, wide) in ends {
                for side in [-1.0, 0.0, 1.0] {
                    // The middle one is missing now and then.
                    if side == 0.0 && scatter.next() < 0.45 {
                        continue;
                    }
                    let leaning = leaning + side * (0.34 + 0.3 * scatter.next()) + (scatter.next() - 0.5) * 0.25;
                    let length = long * (0.75 + 0.4 * scatter.next());
                    let to = from + Vec2::new(leaning.sin(), leaning.cos()) * length;
                    let end = wide * NARROWER * 0.8;
                    branches.push(Branch { from, to, wide: (wide * 0.85, end), color });
                    next.push((to, leaning, long * NARROWER, end));
                }
            }
            ends = next;
        }
        // The thin ones are behind.
        branches.reverse();
        let crown = dress.foliage.map(|foliage| foliage.crown(detail, scatter)).unwrap_or_default();
        Tree { foot, height, edge: detail.edge(), branches, crown }
    }

    /// The color at a place of the picture, where `below` is seen without the tree.
    pub(super) fn over(&self, below: Vec3, at: Vec2) -> Vec3 {
        let at = (at - self.foot) / self.height;
        if at.x.abs() > 0.6 || !(-0.08..1.15).contains(&at.y) {
            return below;
        }
        let cover = |inside: f32| (inside / self.edge + 0.5).clamp(0.0, 1.0);
        let shadow = 1.0 - (at / Vec2::new(0.4, 0.06)).length();
        // Bare branches let the light through.
        let dark = if self.crown.is_empty() { 0.14 } else { 0.35 };
        let mut seen = below * (1.0 - dark * (shadow * 3.0).clamp(0.0, 1.0));
        for branch in &self.branches {
            let way = branch.to - branch.from;
            let along = ((at - branch.from).dot(way) / way.length_squared()).clamp(0.0, 1.0);
            let wide = branch.wide.0 + (branch.wide.1 - branch.wide.0) * along;
            seen = seen.lerp(branch.color, cover(wide - at.distance(branch.from + way * along)));
        }
        for ball in &self.crown {
            seen = seen.lerp(ball.color, cover(ball.radius - at.distance(ball.middle)));
        }
        seen
    }
}

impl Foliage {
    fn crown(self, detail: Detail, scatter: &mut Scatter) -> Vec<Ball> {
        /// How many of the balls have the other color.
        const OTHERS: f32 = 0.3;
        let (least, more) = detail.ball_radius();
        let mut ball = |_| {
            let turn = scatter.next() * TAU;
            let out = scatter.next().sqrt();
            let middle = Vec2::new(turn.cos() * 0.43, turn.sin() * 0.3) * out + Vec2::Y * 0.65;
            // Light from above and from the left.
            let light = 0.5 + (middle.y - 0.65) * 1.1 - middle.x * 0.4 + (scatter.next() - 0.5) * 0.35;
            let lit = if scatter.next() < OTHERS { self.other } else { self.lit };
            let light = light.clamp(0.0, 1.0);
            let radius = (least + more * scatter.next()) * self.dense;
            (light, Ball { middle, radius, color: self.shaded.lerp(lit, light) })
        };
        let mut crown: Vec<(f32, Ball)> = (0..detail.balls()).map(&mut ball).collect();
        // The dark ones are behind.
        crown.sort_by(|one, other| one.0.total_cmp(&other.0));
        crown.into_iter().map(|(_, ball)| ball).collect()
    }
}

/// A fir as it stands in the distance: `at` in shares of its height from its foot; `None` beside it.
pub(super) fn fir(at: Vec2, green: Vec3, tips: Vec3) -> Option<Vec3> {
    const LAYERS: f32 = 6.0;
    if (0.0..0.12).contains(&at.y) && at.x.abs() < 0.025 {
        return Some(color(0x6b4a30));
    }
    let up = (at.y - 0.1) / 0.9;
    let within = (up * LAYERS).fract();
    let wide = (1.0 - up) * 0.27 * (1.15 - 0.45 * within);
    ((0.0..1.0).contains(&up) && at.x.abs() < wide).then(|| green.lerp(tips, 1.0 - within))
}
