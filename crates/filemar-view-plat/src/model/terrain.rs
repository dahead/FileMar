//! The ground of a level as a height map: floors side by side from the left end to the right, each flat, with
//! nothing above or below them (no overhangs, no pits). A file's pedestal is as high as its size class, in tiles
//! above the baseline, with the same fixed thresholds in every folder, so two files of one class always stand at
//! one height. Neighbors more than a tile apart get steps in between, each a tile up or down and as narrow as the
//! character can still stand on, so every floor is reached with a single small jump.
//!
//! The vertical budget, in tiles above the baseline: the highest pedestal (4), a file on it (up to 2), the bell
//! above a file (its bottom 5 and its top 5.75 tiles over the file's floor, so 9.75 on the highest pedestal), the
//! character's highest reach (9.3 there), the houses on their terrace 4 tiles up (up to 6 tall, so 10 tiles) and
//! a label over the tallest roof: 165 pixels, and one tile of ground below the baseline. With the bars over and
//! under the level (54 window pixels) it needs 208 image lines where the image is shown at twice its size and
//! fewer where it is shown larger; 180 lines did not fit, so the largest pixels are 216 lines (`PlatPixels`).

/// A file's size class, smallest first; its pedestal is as many tiles high as the class's place in this order.
/// The bounds are in the units the app shows sizes in (1 KB = 1024 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SizeClass {
    /// Below 100 KB.
    Tiny,
    /// Below 1 MB.
    Small,
    /// Below 10 MB.
    Medium,
    /// Below 1 GB.
    Large,
    /// 1 GB or more.
    Huge,
}

impl SizeClass {
    pub(crate) const ALL: [SizeClass; 5] =
        [SizeClass::Tiny, SizeClass::Small, SizeClass::Medium, SizeClass::Large, SizeClass::Huge];

    /// The class of a file of `bytes` bytes.
    pub(crate) fn of(bytes: u64) -> SizeClass {
        Self::ALL.into_iter().find(|c| c.upper_bound().is_none_or(|end| bytes < end)).unwrap_or(SizeClass::Huge)
    }

    /// Where the class ends (`None`: the top class has no end).
    pub(crate) fn upper_bound(self) -> Option<u64> {
        match self {
            SizeClass::Tiny => Some(100 << 10),
            SizeClass::Small => Some(1 << 20),
            SizeClass::Medium => Some(10 << 20),
            SizeClass::Large => Some(1 << 30),
            SizeClass::Huge => None,
        }
    }

    /// Where the class starts.
    pub(crate) fn lower_bound(self) -> u64 {
        let below = Self::ALL.into_iter().take_while(|&c| c != self).last();
        below.and_then(SizeClass::upper_bound).unwrap_or(0)
    }

    /// The height of a pedestal of this class, in tiles.
    pub(crate) fn pedestal_height(self) -> f32 {
        self as u8 as f32
    }
}
/// A stretch of the level along `x`, from `x0` up to `x1` (tiles).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Span {
    pub x0: f32,
    pub x1: f32,
}

impl Span {
    /// Whether `x` lies in the stretch.
    pub(crate) fn contains(self, x: f32) -> bool {
        x >= self.x0 && x < self.x1
    }
}

/// The most a floor differs from its neighbor (tiles), and the width of a step between two floors.
pub(crate) const MAX_RISE: f32 = 1.0;
pub(crate) const STEP_W: f32 = 0.75;
/// Heights closer than this count as the same.
pub(crate) const EPS: f32 = 0.01;

/// What a floor is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FloorKind {
    /// The plain ground at either end.
    Ground,
    /// A file's pedestal.
    Pedestal,
    /// A step between two floors.
    Step,
    /// The gap where a sort group starts (its signpost stands there).
    Gap,
}

/// A flat floor: its top (`y` grows downwards) over `x0..x1`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Floor {
    pub x0: f32,
    pub x1: f32,
    pub y: f32,
    pub kind: FloorKind,
}

/// The floors of a level, built from left to right without gaps.
#[derive(Clone, Debug, Default)]
pub(crate) struct Terrain {
    floors: Vec<Floor>,
}

impl Terrain {
    /// The floors from left to right.
    pub(crate) fn floors(&self) -> &[Floor] {
        &self.floors
    }

    /// Where the next floor starts.
    pub(crate) fn end(&self) -> f32 {
        self.floors.last().map_or(0.0, |f| f.x1)
    }

    /// The top of the last floor (`baseline` before any).
    fn last_y(&self, baseline: f32) -> f32 {
        self.floors.last().map_or(baseline, |f| f.y)
    }

    /// Adds a floor `w` wide at height `y`, with the steps it needs before it.
    pub(crate) fn push(&mut self, w: f32, y: f32, kind: FloorKind, baseline: f32) {
        let mut at = self.last_y(baseline);
        while (y - at).abs() > MAX_RISE + EPS {
            at += MAX_RISE * (y - at).signum();
            self.push_flat(STEP_W, at, FloorKind::Step);
        }
        self.push_flat(w, y, kind);
    }

    fn push_flat(&mut self, w: f32, y: f32, kind: FloorKind) {
        let x0 = self.end();
        match self.floors.last_mut() {
            Some(last) if last.kind == kind && kind != FloorKind::Pedestal && (last.y - y).abs() < EPS => {
                last.x1 = x0 + w
            }
            _ => self.floors.push(Floor { x0, x1: x0 + w, y, kind }),
        }
    }

    /// The highest top (smallest `y`) of the floors under `x0..=x1`; `fallback` outside every floor.
    pub(crate) fn top(&self, x0: f32, x1: f32, fallback: f32) -> f32 {
        let first = self.floors.partition_point(|f| f.x1 <= x0);
        self.floors[first..].iter().take_while(|f| f.x0 <= x1).map(|f| f.y).fold(fallback, f32::min)
    }

    /// The floor under `x`.
    pub(crate) fn at(&self, x: f32) -> Option<&Floor> {
        let k = self.floors.partition_point(|f| f.x1 <= x);
        self.floors.get(k).filter(|f| f.x0 <= x)
    }

    /// The x a body `half` wide moving from `x` by `dx` stops at when terrain higher than `feet` (by more than
    /// [`EPS`]) stands in its way; `None` when nothing does.
    pub(crate) fn wall(&self, x: f32, dx: f32, half: f32, feet: f32) -> Option<f32> {
        let (lo, hi) = if dx >= 0.0 { (x - half, x + dx + half) } else { (x + dx - half, x + half) };
        let first = self.floors.partition_point(|f| f.x1 <= lo);
        let mut walls = self.floors[first..].iter().take_while(|f| f.x0 <= hi).filter(|f| f.y < feet - EPS);
        if dx >= 0.0 {
            walls.find(|f| f.x0 >= x).map(|f| f.x0 - half - 1e-4)
        } else {
            walls.filter(|f| f.x1 <= x).last().map(|f| f.x1 + half + 1e-4)
        }
    }
}
