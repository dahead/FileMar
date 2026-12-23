//! The worlds by depth: the deeper a folder lies, the deeper its world lies. Levels are counted from the home folder,
//! outside of it from the folder's drive or server: the start and the first level are meadow, the second is mushroom
//! forest, from the third on it is cave, which gets darker with each further level for a few levels.

/// The deepest level that is meadow, and the one that is mushroom forest.
const MEADOW_TO: usize = 1;
const FOREST_AT: usize = 2;

/// How dark a cave is: the first one not at all, each level below it a step darker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Darkness(u8);

impl Darkness {
    /// How many steps darker a cave can get.
    const STEPS: u8 = 3;

    /// The darkness `levels` levels below the first cave.
    fn below_first(levels: usize) -> Darkness {
        Darkness(levels.min(usize::from(Self::STEPS)) as u8)
    }

    /// How much of the greatest darkness it is (0 to 1).
    pub(crate) fn share(self) -> f32 {
        f32::from(self.0) / f32::from(Self::STEPS)
    }
}

/// The world a folder lies in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum World {
    #[default]
    Meadow,
    MushroomForest,
    Cave(Darkness),
}

impl World {
    /// The world `levels` levels below where depth is counted from.
    pub(crate) fn at_depth(levels: usize) -> World {
        match levels {
            0..=MEADOW_TO => World::Meadow,
            FOREST_AT => World::MushroomForest,
            deeper => World::Cave(Darkness::below_first(deeper - FOREST_AT - 1)),
        }
    }
}
