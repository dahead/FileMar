//! How the towers stack their segments in the [`Room`] they have on screen. Narrow towers are plain stacks with a unit
//! of height as tall in one as in the other, so their heights compare. A wide tower makes what its segments show as
//! large as its room allows: it stacks them in columns side by side, a wall of pictures instead of a pile of thin
//! slices, with a unit of its own ([`Stacking`]).

use super::ix::{Ix, PosVec, SkyPos, Span};
use super::pitch::Pitch;

/// How one tower stacks its segments.
#[derive(Clone, Copy, Debug)]
pub(super) struct Stacking {
    /// Its columns, at most.
    columns: usize,
    /// How tall its unit of height is at most, as a share of the skyline's common one, and at least: a tower that is
    /// still too tall then is cut.
    scale: f32,
    least: f32,
}

impl Stacking {
    /// One column with the common unit.
    pub(super) const PLAIN: Stacking = Stacking { columns: 1, scale: 1.0, least: 1.0 };

    /// The positions of the tower cut into its columns, the first ones first, each column about as tall as the others
    /// and none empty; `weight` is each segment's height in units.
    pub(super) fn split(self, positions: Span<SkyPos>, weight: &PosVec<f32>) -> impl Iterator<Item = Span<SkyPos>> {
        let count = self.columns.min(positions.len());
        let total: f32 = weight.of(positions).iter().sum();
        let (mut at, mut below) = (positions.start(), 0.0);
        (1..=count).map(move |k| {
            let start = at;
            // Each column after this one keeps a segment at least.
            let limit = SkyPos::new(positions.end().as_usize() - (count - k));
            let goal = total * k as f32 / count as f32;
            while at < limit && (k == count || at == start || below + weight[at] / 2.0 <= goal) {
                below += weight[at];
                at = at.forward(1);
            }
            Span::new(start, at)
        })
    }

    /// The share of the common unit its segments get where its tallest column is `tallest` units tall and `fitting`
    /// common units fill the sky.
    pub(super) fn scale(self, tallest: f32, fitting: f32) -> f32 {
        (fitting / tallest.max(f32::EPSILON)).min(self.scale).max(self.least)
    }
}

/// The room the towers have on screen, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Room {
    /// A tower's width along the axis.
    pub bar: f32,
    /// The height of the sky, away from the axis.
    pub sky: f32,
    /// The shape that suits a segment: its width along the axis per pixel of its height.
    pub shape: f32,
    /// The widest segment a picture fills: pictures get no larger.
    pub picture: f32,
}

impl Room {
    /// Towers up to this width are plain stacks.
    const PLAIN_BAR: f32 = Pitch::SPREAD.bar();
    /// The least width of a column: it has room for a thumbnail.
    const COLUMN_MIN: f32 = 30.0;
    /// Pixels per unit of height at most in a plain stack.
    const UNIT_MAX: f32 = 16.0;
    /// A width this share of another counts as the same.
    const NEARLY: f32 = 0.999;

    /// Whether the towers are wide enough to stack their segments each in its own way.
    pub(super) fn is_wide(self) -> bool {
        self.bar > Self::PLAIN_BAR
    }

    /// Pixels per unit of height common to all towers, for plain stacks up to `height` units tall.
    pub(super) fn unit(self, height: f32) -> f32 {
        (self.sky / height.max(1.0)).min(Self::UNIT_MAX)
    }

    /// How a wide tower stacks its `count` segments, `units` tall together: in the columns that show them largest while
    /// all of them fit the sky. Where they would show less than in a plain stack it keeps them as large as there, and
    /// is cut. `common` is the common unit in pixels, which the tower's own departs from the more the wider the towers
    /// are, so zooming in changes no height at once.
    pub(super) fn stacking(self, count: usize, units: f32, common: f32) -> Stacking {
        let (units, growth) = (units.max(f32::EPSILON), self.bar / Self::PLAIN_BAR);
        let segment = units / count.max(1) as f32;
        let most = common * growth * growth;
        // How wide what a segment shows gets with `unit` pixels per unit in a column `column` wide.
        let shown = |unit: f32, column: f32| column.min(segment * unit * self.shape);
        let fitting = |columns: usize| {
            let column = self.bar / columns as f32;
            let unit = (self.sky * columns as f32 / units).min(self.unit_max(column, segment)).min(most);
            (columns, unit, shown(unit, column))
        };
        let mut best = fitting(1);
        for columns in 2..=count.min((self.bar / Self::COLUMN_MIN) as usize) {
            let next = fitting(columns);
            if next.2 > best.2 {
                best = next;
            }
        }
        let plain = shown(most.min(Self::UNIT_MAX), Self::PLAIN_BAR);
        if best.2 < plain * Self::NEARLY {
            let scale = plain / (segment * self.shape) / common;
            return Stacking { columns: (self.bar / Self::PLAIN_BAR) as usize, scale, least: scale };
        }
        Stacking { columns: best.0, scale: best.1 / common, least: 0.0 }
    }

    /// Pixels per unit of height at most in a wide tower's column `column` wide with segments `segment` units tall on
    /// average: they get their shape, coming from the height they have in a plain stack, but light ones grow no more
    /// than the column does.
    fn unit_max(self, column: f32, segment: f32) -> f32 {
        let shaped = column.min(self.picture) / (self.shape * segment);
        let plain = Self::UNIT_MAX * Self::PLAIN_BAR / self.bar;
        shaped.max(plain).min(Self::UNIT_MAX * column / Self::PLAIN_BAR)
    }
}
