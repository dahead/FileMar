//! The papers of a project on the desk ([`LyingPaper`]): its description and its files, of which many of one
//! [`DocumentKind`] lie as one pile. Where the user put them is their [`DeskSpot`], kept with the project
//! ([`DeskSpots`]).

use super::join::{self, Record};
use super::project::Project;
use super::project_file::{Presence, ProjectFile};
use filemar_fs::listing::Ext;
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

/// A paper the user put somewhere.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PutPaper {
    pub(super) paper: DeskPaper,
    pub(super) spot: DeskSpot,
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

    fn of(&self, paper: &DeskPaper, case: PathCase) -> Option<DeskSpot> {
        let key = paper.key(case);
        self.0.iter().find(|put| put.key(case) == key).map(|put| put.spot)
    }

    pub fn put(&mut self, paper: DeskPaper, spot: DeskSpot, case: PathCase) {
        let key = paper.key(case);
        self.0.retain(|put| put.key(case) != key);
        self.0.push(PutPaper { paper, spot });
    }

    /// Points the papers of files `moves` moved to where these are now.
    pub(super) fn follow(&mut self, moves: &[Move<ItemPath>], case: PathCase) {
        for put in std::mem::take(&mut self.0) {
            let paper = match put.paper {
                DeskPaper::File(path) => DeskPaper::File(Move::follow(moves, &path, case).unwrap_or(path)),
                paper @ (DeskPaper::About | DeskPaper::Pile(_)) => paper,
            };
            self.put(paper, put.spot, case);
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

/// A paper of a project as it lies on the desk.
#[derive(Clone, Debug, PartialEq)]
pub struct LyingPaper<'a> {
    pub contents: PaperContents<'a>,
    pub spot: DeskSpot,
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
    /// The papers it has on the desk, the description first. Where there are too many files, those of the most
    /// frequent kinds lie in piles.
    pub fn papers(&self, case: PathCase) -> Vec<LyingPaper<'_>> {
        /// More papers would hide each other.
        const MOST: usize = 8;
        let mut files: Vec<PaperContents<'_>> = self.files.iter().map(PaperContents::File).collect();
        while files.len() + 1 > MOST {
            let Some(kind) = most_frequent(&files) else { break };
            let is_of_kind = |paper: &PaperContents<'_>| match paper {
                PaperContents::File(file) => DocumentKind::of(file) == kind,
                PaperContents::About | PaperContents::Pile(..) => false,
            };
            let first = files.iter().position(is_of_kind).unwrap_or_default();
            let pile: Vec<&ProjectFile> = self.files.iter().filter(|file| DocumentKind::of(file) == kind).collect();
            files.retain(|paper| !is_of_kind(paper));
            files.insert(first, PaperContents::Pile(kind, pile));
        }
        let sizes: Vec<PaperSize> = files.iter().map(PaperContents::size).collect();
        let row = DeskSpot::in_row(&sizes);
        let papers = [PaperContents::About].into_iter().chain(files).zip([DeskSpot::ABOUT].into_iter().chain(row));
        papers
            .map(|(contents, usual)| {
                let spot = self.desk.of(&contents.paper(), case).unwrap_or(usual);
                LyingPaper { contents, spot }
            })
            .collect()
    }
}

/// The kind of which most files lie on their own, two at least; the one that comes first of several.
fn most_frequent(papers: &[PaperContents<'_>]) -> Option<DocumentKind> {
    let kinds: Vec<DocumentKind> = papers
        .iter()
        .filter_map(|paper| match paper {
            PaperContents::File(file) => Some(DocumentKind::of(file)),
            PaperContents::About | PaperContents::Pile(..) => None,
        })
        .collect();
    let count = |kind: DocumentKind| kinds.iter().filter(|other| **other == kind).count();
    // `max_by_key` takes the last one of several.
    kinds.iter().rev().copied().max_by_key(|kind| count(*kind)).filter(|kind| count(*kind) > 1)
}
