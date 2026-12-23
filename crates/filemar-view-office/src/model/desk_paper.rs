//! The papers of a project on the desk ([`LyingPaper`]): its description and its files, of which many of one
//! [`DocumentKind`] lie as one pile, except those the user put somewhere themselves. Where that is is their [`DeskSpot`],
//! kept with the project ([`DeskSpots`]).

use super::join::{self, Record};
use super::project::Project;
use super::project_file::{Presence, ProjectFile};
use filemar_fs::listing::{Ext, ItemKind};
use filemar_fs::path::{ItemKey, ItemPath, PathCase};
use filemar_fs::transfer::Move;
use filemar_fs::tree::FileClass;
use serde::{Deserialize, Serialize};

/// What a file looks like as a paper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    Text,
    Table,
    Plan,
    Photo,
    Folder,
    /// Nothing one could print, such as music or an archive.
    Other,
}

/// The size of a paper in meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaperSize {
    pub width: f32,
    pub height: f32,
}

impl PaperSize {
    /// The description, a little wider than the documents.
    const ABOUT: PaperSize = PaperSize { width: 0.215, height: 0.297 };
    const A4: PaperSize = PaperSize { width: 0.21, height: 0.297 };
    const A3_ACROSS: PaperSize = PaperSize { width: 0.42, height: 0.297 };
    const PHOTO: PaperSize = PaperSize { width: 0.2, height: 0.15 };
    const FOLDER: PaperSize = PaperSize { width: 0.23, height: 0.3 };
}

impl DocumentKind {
    pub fn of(file: &ProjectFile) -> DocumentKind {
        if file.kind().is_folder() {
            return DocumentKind::Folder;
        }
        let ext = file.path().name().and_then(|name| Ext::of_name(&name));
        match ext.as_ref().map(Ext::as_str) {
            Some("xls" | "xlsx" | "xlsm" | "ods" | "csv" | "tsv" | "numbers") => return DocumentKind::Table,
            Some("dwg" | "dxf" | "odg" | "vsd" | "vsdx" | "drawio" | "skp") => return DocumentKind::Plan,
            Some(_) | None => {}
        }
        match FileClass::of(ext.as_ref()) {
            FileClass::Document | FileClass::Code => DocumentKind::Text,
            FileClass::Image | FileClass::Video => DocumentKind::Photo,
            FileClass::Audio | FileClass::Archive | FileClass::Binary | FileClass::Other => DocumentKind::Other,
        }
    }

    pub fn size(self) -> PaperSize {
        match self {
            DocumentKind::Text | DocumentKind::Table | DocumentKind::Other => PaperSize::A4,
            DocumentKind::Plan => PaperSize::A3_ACROSS,
            DocumentKind::Photo => PaperSize::PHOTO,
            DocumentKind::Folder => PaperSize::FOLDER,
        }
    }
}

/// One of the papers a project has on the desk.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeskPaper {
    /// Its description.
    About,
    File(ItemPath),
    /// All its files of a kind.
    Pile(DocumentKind),
}

/// Two names of one paper have one key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PaperKey {
    About,
    File(ItemKey),
    Pile(DocumentKind),
}

impl DeskPaper {
    pub fn key(&self, case: PathCase) -> PaperKey {
        match self {
            DeskPaper::About => PaperKey::About,
            DeskPaper::File(path) => PaperKey::File(path.key(case)),
            DeskPaper::Pile(kind) => PaperKey::Pile(*kind),
        }
    }
}

/// Where the middle of a paper lies on the desk, in meters as the room is, and how far (radians) it is turned to the
/// left.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredDeskSpot")]
pub struct DeskSpot {
    x: f32,
    z: f32,
    turn: f32,
}

/// A spot as a file holds it, wherever its numbers lie.
#[derive(Default, Deserialize)]
#[serde(default)]
struct StoredDeskSpot {
    x: f32,
    z: f32,
    turn: f32,
}

impl From<StoredDeskSpot> for DeskSpot {
    fn from(stored: StoredDeskSpot) -> DeskSpot {
        DeskSpot::new(stored.x, stored.z, stored.turn)
    }
}

impl DeskSpot {
    /// The part of the desk papers lie on.
    const ACROSS: (f32, f32) = (-0.9, 1.45);
    const NEAR: (f32, f32) = (0.14, 0.8);
    /// Where the description lies until the user puts it elsewhere.
    const ABOUT: DeskSpot = DeskSpot { x: -0.37, z: 0.62, turn: 0.03 };

    /// The spot moved onto that part of the desk where it lies beside it.
    pub fn new(x: f32, z: f32, turn: f32) -> DeskSpot {
        // A value that is no number passes `clamp`, but is no place.
        let within = |value: f32, (low, high): (f32, f32)| {
            if value.is_nan() { (low + high) / 2.0 } else { value.clamp(low, high) }
        };
        let turn = if turn.is_finite() { turn } else { 0.0 };
        DeskSpot { x: within(x, Self::ACROSS), z: within(z, Self::NEAR), turn }
    }

    /// The spot around `x` and `z` for a paper laid down straight; `None` beside the part of the desk papers lie on.
    pub fn on_desk(x: f32, z: f32) -> Option<DeskSpot> {
        let within = |value: f32, (low, high): (f32, f32)| (low..=high).contains(&value);
        (within(x, Self::ACROSS) && within(z, Self::NEAR)).then(|| DeskSpot::new(x, z, 0.0))
    }

    pub fn x(self) -> f32 {
        self.x
    }

    pub fn z(self) -> f32 {
        self.z
    }

    pub fn turn(self) -> f32 {
        self.turn
    }

    /// The spot with its middle at `x` and `z`.
    #[must_use]
    pub fn at(self, x: f32, z: f32) -> DeskSpot {
        DeskSpot::new(x, z, self.turn)
    }

    /// Where the papers lie that are laid down here together, the first one lowest: each a bit further to the side, so
    /// that all are seen.
    fn fanned(self) -> impl Iterator<Item = DeskSpot> {
        const APART: (f32, f32) = (0.07, 0.015);
        const TURNS: [f32; 4] = [0.03, -0.04, 0.05, -0.02];
        TURNS.into_iter().cycle().enumerate().map(move |(index, turn)| {
            let index = index as f32;
            DeskSpot::new(self.x + index * APART.0, self.z + index * APART.1, self.turn + turn)
        })
    }

    /// Where papers of `sizes` lie beside the description until the user puts them elsewhere: next to each other, as
    /// casually as one lays them down.
    fn in_row(sizes: &[PaperSize]) -> Vec<DeskSpot> {
        /// From the left edge of the first one to the right edge of the last one.
        const ROW: (f32, f32) = (-0.24, 1.08);
        const NEAR: [f32; 5] = [0.6, 0.64, 0.58, 0.62, 0.66];
        const TURNS: [f32; 6] = [-0.05, 0.02, 0.07, -0.08, 0.035, -0.03];
        let wide: f32 = sizes.iter().map(|size| size.width).sum();
        // Where there is little room, they cover each other.
        let mut left = ROW.0;
        let spots = sizes.iter().enumerate().map(|(index, size)| {
            let share = (ROW.1 - ROW.0) * size.width / wide;
            let x = left + share / 2.0;
            left += share;
            DeskSpot::new(x, NEAR[index % NEAR.len()], TURNS[index % TURNS.len()])
        });
        spots.collect()
    }
}

/// Where a paper that the user put somewhere was before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum TakenFrom {
    /// The row in which papers come to lie by themselves: its gap there stays, so that the others do not move.
    #[default]
    Row,
    /// Not on the desk, or in a pile: the row never had a place for it.
    Elsewhere,
}

/// A paper the user put somewhere.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PutPaper {
    pub(super) paper: DeskPaper,
    pub(super) spot: DeskSpot,
    pub(super) taken_from: TakenFrom,
}

impl Record for PutPaper {
    type Key = PaperKey;

    fn key(&self, case: PathCase) -> PaperKey {
        self.paper.key(case)
    }

    fn joined(base: &Self, mine: &Self, theirs: &Self, _: PathCase) -> Self {
        PutPaper {
            paper: join::value(&base.paper, &mine.paper, &theirs.paper),
            spot: join::value(&base.spot, &mine.spot, &theirs.spot),
            taken_from: join::value(&base.taken_from, &mine.taken_from, &theirs.taken_from),
        }
    }
}

/// Where the user put a project's papers, each once. The others lie where they come to lie by themselves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeskSpots(Vec<PutPaper>);

impl DeskSpots {
    pub(super) fn iter(&self) -> std::slice::Iter<'_, PutPaper> {
        self.0.iter()
    }

    pub(super) fn joined(base: &DeskSpots, mine: &DeskSpots, theirs: &DeskSpots, case: PathCase) -> DeskSpots {
        DeskSpots(join::records(&base.0, &mine.0, &theirs.0, case))
    }

    fn of(&self, paper: &DeskPaper, case: PathCase) -> Option<&PutPaper> {
        let key = paper.key(case);
        self.0.iter().find(|put| put.key(case) == key)
    }

    /// Moves `paper`, which lies on the desk, to `spot`.
    pub fn put(&mut self, paper: DeskPaper, spot: DeskSpot, case: PathCase) {
        let taken_from = self.of(&paper, case).map(|put| put.taken_from).unwrap_or_default();
        self.add(PutPaper { paper, spot, taken_from }, case);
    }

    /// Adds `put` in place of where its paper was put before.
    pub(super) fn add(&mut self, put: PutPaper, case: PathCase) {
        let key = put.key(case);
        self.0.retain(|other| other.key(case) != key);
        self.0.push(put);
    }

    /// Points the papers of files `moves` moved to where these are now.
    pub(super) fn follow(&mut self, moves: &[Move<ItemPath>], case: PathCase) {
        for put in std::mem::take(&mut self.0) {
            let paper = match &put.paper {
                DeskPaper::File(path) => {
                    DeskPaper::File(Move::follow(moves, path, case).unwrap_or_else(|| path.clone()))
                }
                paper @ (DeskPaper::About | DeskPaper::Pile(_)) => paper.clone(),
            };
            self.add(PutPaper { paper, ..put }, case);
        }
    }
}

/// What a paper on the desk stands for.
#[derive(Clone, Debug, PartialEq)]
pub enum PaperContents<'a> {
    About,
    File(&'a ProjectFile),
    /// Two files at least.
    Pile(DocumentKind, Vec<&'a ProjectFile>),
}

/// Who chose where a paper lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaidBy {
    User,
    /// It came to lie there by itself.
    Nobody,
}

/// A paper of a project as it lies on the desk.
#[derive(Clone, Debug, PartialEq)]
pub struct LyingPaper<'a> {
    pub contents: PaperContents<'a>,
    pub spot: DeskSpot,
    pub laid_by: LaidBy,
}

impl<'a> PaperContents<'a> {
    pub fn paper(&self) -> DeskPaper {
        match self {
            PaperContents::About => DeskPaper::About,
            PaperContents::File(file) => DeskPaper::File(file.path().clone()),
            PaperContents::Pile(kind, _) => DeskPaper::Pile(*kind),
        }
    }

    pub fn size(&self) -> PaperSize {
        match self {
            PaperContents::About => PaperSize::ABOUT,
            PaperContents::File(file) => DocumentKind::of(file).size(),
            PaperContents::Pile(kind, _) => kind.size(),
        }
    }

    /// The file that is to be seen on it.
    pub fn uppermost(&self) -> Option<&'a ProjectFile> {
        match self {
            PaperContents::About => None,
            PaperContents::File(file) => Some(file),
            PaperContents::Pile(_, files) => {
                files.iter().find(|file| file.presence() == Presence::Present).or(files.first()).copied()
            }
        }
    }
}

impl Project {
    /// Lays the `items`, which are there, on the desk around `spot`; those it did not have yet belong to it then. More
    /// than a handful come to lie by themselves, as they would hide the desk.
    pub fn lay_down(&mut self, items: &[(ItemPath, ItemKind)], spot: DeskSpot, case: PathCase) {
        const HANDFUL: usize = 5;
        let lying: Vec<PaperKey> = self.papers(case).iter().map(|lying| lying.contents.paper().key(case)).collect();
        for (path, kind) in items {
            self.files.add(path.clone(), *kind, case);
        }
        if items.len() > HANDFUL {
            return;
        }
        for ((path, _), spot) in items.iter().zip(spot.fanned()) {
            let paper = DeskPaper::File(path.clone());
            if lying.contains(&paper.key(case)) {
                self.desk.put(paper, spot, case);
            } else {
                self.desk.add(PutPaper { paper, spot, taken_from: TakenFrom::Elsewhere }, case);
            }
        }
    }

    /// The papers it has on the desk, the description first. Where there are too many files, those of the most
    /// frequent kinds lie in piles, without those the user put somewhere themselves.
    pub fn papers<'a>(&'a self, case: PathCase) -> Vec<LyingPaper<'a>> {
        /// More papers would hide each other.
        const MOST: usize = 8;
        let mut files: Vec<PaperContents<'_>> = self.files.iter().map(PaperContents::File).collect();
        while files.len() + 1 > MOST {
            let Some(kind) = most_frequent(files.iter().filter_map(|paper| self.for_a_pile(paper, case))) else {
                break;
            };
            let goes = |paper: &PaperContents<'_>| self.for_a_pile(paper, case) == Some(kind);
            let first = files.iter().position(goes).unwrap_or_default();
            let pile = files.iter().filter(|paper| goes(paper)).filter_map(PaperContents::uppermost).collect();
            files.retain(|paper| !goes(paper));
            files.insert(first, PaperContents::Pile(kind, pile));
        }
        let put = |contents: &PaperContents<'_>| self.desk.of(&contents.paper(), case);
        let has_place = |contents: &PaperContents<'_>| match put(contents).map(|put| put.taken_from) {
            Some(TakenFrom::Row) | None => true,
            Some(TakenFrom::Elsewhere) => false,
        };
        let sizes: Vec<PaperSize> =
            files.iter().filter(|contents| has_place(contents)).map(PaperContents::size).collect();
        let mut row = DeskSpot::in_row(&sizes).into_iter();
        let about = (PaperContents::About, Some(DeskSpot::ABOUT));
        let files = files.into_iter().map(|contents| {
            let place = if has_place(&contents) { row.next() } else { None };
            (contents, place)
        });
        let lay = |(contents, place): (PaperContents<'a>, Option<DeskSpot>)| {
            let (spot, laid_by) = match put(&contents) {
                Some(put) => (put.spot, LaidBy::User),
                None => (place?, LaidBy::Nobody),
            };
            Some(LyingPaper { contents, spot, laid_by })
        };
        std::iter::once(about).chain(files).filter_map(lay).collect()
    }

    /// The kind of pile `paper` can go into, if it can.
    fn for_a_pile(&self, paper: &PaperContents<'_>, case: PathCase) -> Option<DocumentKind> {
        match paper {
            PaperContents::File(file) if self.desk.of(&paper.paper(), case).is_none() => Some(DocumentKind::of(file)),
            PaperContents::File(_) | PaperContents::About | PaperContents::Pile(..) => None,
        }
    }
}

/// The kind that is most often among `kinds`, twice at least; the one that comes first of several.
fn most_frequent(kinds: impl Iterator<Item = DocumentKind>) -> Option<DocumentKind> {
    let kinds: Vec<DocumentKind> = kinds.collect();
    let count = |kind: DocumentKind| kinds.iter().filter(|other| **other == kind).count();
    // `max_by_key` takes the last one of several.
    kinds.iter().rev().copied().max_by_key(|kind| count(*kind)).filter(|kind| count(*kind) > 1)
}
