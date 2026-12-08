//! What kind of folder a level shows, which picks its theme family: a code repository (it holds `.git`) is a
//! factory on a circuit board, the user's Downloads folder a warehouse, a folder mostly of images a gallery, one
//! mostly of audio a stage, anything else the outdoor default. A folder is a gallery when more than [`ENTER`] of
//! its files are images. The kind is worked out from the content alone, every time; nothing is remembered.

/// The share of a kind's files a folder needs to be that kind.
pub(super) const ENTER: f32 = 0.6;
/// The fewest files a folder needs to be judged by its content.
pub(crate) const MIN_FILES: u32 = 3;

/// A theme family.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Family {
    #[default]
    Outdoor,
    Gallery,
    Stage,
    Warehouse,
    Factory,
}

/// One theme: a family and which of its variants. Made by [`ThemeId::pick`] only, so the variant always exists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct ThemeId {
    family: Family,
    variant: usize,
}

impl ThemeId {
    /// The theme of a folder of `family` whose path hashes to `seed`, among the family's `variants` themes: the
    /// hash picks the variant, so two folders of one kind still look apart.
    pub(crate) fn pick(family: Family, seed: u32, variants: usize) -> ThemeId {
        ThemeId { family, variant: seed as usize % variants.max(1) }
    }

    pub(crate) fn family(self) -> Family {
        self.family
    }

    /// Which of the family's themes, counted from the first.
    pub(crate) fn variant(self) -> usize {
        self.variant
    }
}

/// Where a level lies: folders deep below their drive are caves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Ground {
    #[default]
    Surface,
    Cave,
}

/// What a folder holds, as far as its kind goes.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Content {
    pub files: u32,
    pub images: u32,
    pub audio: u32,
    /// It holds a `.git` folder or file.
    pub repository: bool,
    /// It is the user's Downloads folder.
    pub downloads: bool,
}

/// The family of a folder with `content`.
pub(crate) fn classify(content: &Content) -> Family {
    if content.repository {
        return Family::Factory;
    }
    if content.downloads {
        return Family::Warehouse;
    }
    let share = |n: u32| if content.files == 0 { 0.0 } else { n as f32 / content.files as f32 };
    if content.files >= MIN_FILES {
        for (family, n) in [(Family::Gallery, content.images), (Family::Stage, content.audio)] {
            if share(n) > ENTER {
                return family;
            }
        }
    }
    Family::Outdoor
}
