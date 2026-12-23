//! The storeys of a level: the ground, the platforms' storeys above it and the tunnels below it, one as high as the
//! other. How many a level has follows from the height the view shows ([`Storeys`]); they are shared out between
//! tunnels (folders) and the ground with the platforms (files) so that the level gets as short as possible.

/// The top of the level's ground (tiles).
pub(crate) const GROUND: f32 = 11.0;
/// How far a storey's floor lies above the one below it (tiles).
pub(crate) const STOREY_H: f32 = 3.25;
/// How far apart two heights count as the same (tiles).
pub(super) const SAME_HEIGHT: f32 = 0.01;
/// How much room (tiles) the topmost storey needs above its floor: half a tile a platform may be raised, a file and
/// its zone's sign.
pub(crate) const TOP_ROOM: f32 = 2.8;

/// A storey, counted from the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Storey(i8);

impl Storey {
    pub(crate) const GROUND: Storey = Storey(0);

    /// The storey `n` above the ground (0: the ground itself).
    pub(crate) fn above(n: usize) -> Storey {
        Storey(n as i8)
    }

    /// The tunnel `n` storeys under the ground (0: the ground itself).
    pub(crate) fn below(n: usize) -> Storey {
        Storey(-(n as i8))
    }

    /// The storey whose floor, or a platform raised a little above it, is at height `y`.
    pub(super) fn at(y: f32) -> Storey {
        Storey(((GROUND - y) / STOREY_H).round() as i8)
    }

    /// How many storeys lie between it and `other`, counting one of them.
    pub(super) fn apart(self, other: Storey) -> u8 {
        self.0.abs_diff(other.0)
    }

    /// The height of its floor (tiles, growing downwards).
    pub(crate) fn floor(self) -> f32 {
        GROUND - f32::from(self.0) * STOREY_H
    }
}

/// How many storeys a level has, tunnels, ground and platforms together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Storeys(usize);

impl Default for Storeys {
    fn default() -> Self {
        Storeys(5)
    }
}

/// How the storeys are shared out: the tunnels, the storeys for files (the ground and those above it), and the
/// sections the level gets that way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shares {
    pub(super) tunnels: usize,
    pub(super) above: usize,
    pub(super) sections: usize,
}

impl Storeys {
    const MIN: usize = 3;
    const MAX: usize = 6;

    /// As many as fit `height` tiles between the lowest floor and the bar over the level.
    pub(crate) fn fitting(height: f32) -> Storeys {
        let above_lowest = ((height - TOP_ROOM) / STOREY_H).floor().max(0.0) as usize;
        Storeys((above_lowest + 1).clamp(Self::MIN, Self::MAX))
    }

    /// Shares them out between `folder_rows` rows of folders and the rows of files so that the level gets as few
    /// sections as possible, with as few tunnels as that takes; the ground is always there. `file_rows` says how many
    /// rows the files take with so many storeys for them.
    pub(super) fn shared(self, folder_rows: usize, file_rows: impl Fn(usize) -> usize) -> Shares {
        let with = |tunnels: usize| {
            let above = self.0 - tunnels;
            let sections = folder_rows.div_ceil(tunnels.max(1)).max(file_rows(above).div_ceil(above)).max(1);
            Shares { tunnels, above, sections }
        };
        if folder_rows == 0 {
            return with(0);
        }
        (1..self.0).map(with).min_by_key(|s| s.sections).unwrap_or(with(1))
    }
}

/// Which way the items fill the storeys: from the ground away (files upwards, folders downwards), or from the far
/// end towards the ground.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Direction {
    #[default]
    FromGround,
    TowardsGround,
}

impl Direction {
    /// The other way round.
    pub(crate) fn turned(self) -> Direction {
        match self {
            Direction::FromGround => Direction::TowardsGround,
            Direction::TowardsGround => Direction::FromGround,
        }
    }

    /// How many storeys from the one nearest the ground row `k` of `rows` rows in a section lies.
    pub(super) fn storey_of(self, k: usize, rows: usize) -> usize {
        match self {
            Direction::FromGround => k,
            Direction::TowardsGround => rows - 1 - k,
        }
    }
}
