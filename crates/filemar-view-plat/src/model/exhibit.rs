//! What an item of the level is shown as: a file by its class, a problem file of the cleanup mode (a harmless
//! critter), or a subfolder's opening by its kind. The level's parts ask this one value instead of the item's
//! picture: whether an opening takes files, which hint a file gets, which mark it has in the overview.

use filemar_fs::tree::FileClass;

/// What an item shows in the level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Exhibit {
    /// A file: the object of its class.
    File(FileClass),
    /// A problem file in the cleanup mode: a critter.
    Problem(FileProblem),
    /// A subfolder: an opening in a tunnel's wall.
    Folder(OpeningKind),
}

/// What is wrong with a file the cleanup mode points out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileProblem {
    EmptyFile,
    BrokenLink,
    /// A duplicate of a comparison.
    Duplicate,
}

/// What kind of opening a folder has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpeningKind {
    /// A folder that can be entered.
    Pipe,
    /// A folder that denies access: a grate before it.
    Gate,
    /// A link to a folder.
    Portal,
    /// A link that leads back to a folder above.
    Loop,
}

impl OpeningKind {
    /// Whether the folder can be entered (and so shows what it holds).
    pub(crate) fn can_enter(self) -> bool {
        match self {
            OpeningKind::Pipe | OpeningKind::Portal | OpeningKind::Loop => true,
            OpeningKind::Gate => false,
        }
    }

    /// Whether files can be dropped into it (a barred one takes none).
    pub(crate) fn takes_files(self) -> bool {
        match self {
            OpeningKind::Pipe | OpeningKind::Portal | OpeningKind::Loop => true,
            OpeningKind::Gate => false,
        }
    }
}

/// The shape of a file's mark in the overview: it tells the kind beside the color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkShape {
    Square,
    Circle,
    Diamond,
}

impl MarkShape {
    /// The shape of files of `class`: texts are squares, media circles, packed and binary files diamonds.
    pub(crate) fn of(class: FileClass) -> MarkShape {
        match class {
            FileClass::Document | FileClass::Code | FileClass::Other => MarkShape::Square,
            FileClass::Image | FileClass::Audio | FileClass::Video => MarkShape::Circle,
            FileClass::Archive | FileClass::Binary => MarkShape::Diamond,
        }
    }
}
