//! The papers of the project on the desk ([`Documents`]): its description and its files, which the user moves about,
//! takes into the hand and opens. [`sheet`] says what they look like. The [`pad`] below them says whose they are.

pub(crate) mod pad;
mod sheet;

use crate::board::{block, held_paper, placed_paper};
use crate::desk::{TABLE, seen_from, seen_place};
use crate::exchange::{Exchange, RATE, Route, Wave};
use crate::keeper::keeper;
use crate::model::{
    Base, Board, ChangeId, DeskPaper, DeskSpot, DocumentKind, LaidBy, LyingPaper, PaperContents, Project, ProjectId,
};
use crate::papers::{Content, Papers, Sheets};
use crate::print::Picture;
use crate::room::Thing;
use crate::thumbnails::{self, thumbnails};
use crate::viewer::{Turn, in_hand};
use filemar_core::tags::TagList;
use filemar_fs::path::{LocalPath, PathCase};
use filemar_i18n::{t, tr_mark};
use filemar_ui_base::anim::Motion;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_view::view_cx::ViewMut;
use filemar_view::view_host::{Icon, with_icons};
use gpui::App;
use gpui::space::glam::{Affine3A, Quat, Vec2, Vec3};
use gpui::space::{Camera, Object, Ray, Sheet};
use sheet::{DocumentSheet, FOLDER, Reading, extent};
use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;

/// How high over the table the lowest paper lies, on the desk pad, and how much higher each next one.
const LOWEST: f32 = 0.0062;
const STEP: f32 = 0.0009;
/// How much higher the uppermost sheet of a pile lies, and a paper that is moved.
const PILE_HEIGHT: f32 = 0.005;
const LIFT: f32 = 0.02;
/// The papers slide off the desk towards the user, and the new ones come from there.
static ROUTE: Route = Route {
    leaving: Wave { first: 0.0, step: 0.045 },
    end: |at| Vec3::new(at.x, at.y, 2.3),
    coming: Wave { first: 0.38, step: 0.09 },
    start: |at| Vec3::new(at.x, at.y, 2.4),
    takes: |thing| match thing {
        Thing::Document(_) => true,
        Thing::LightSwitch
        | Thing::Window
        | Thing::Standing(_)
        | Thing::WindingKey
        | Thing::TimerCard
        | Thing::Leaf(_)
        | Thing::Pinned(_)
        | Thing::Table => false,
    },
    left: Thing::Table,
};
/// Pixels of a paper's picture from top to bottom: about as large as it is seen in the hand.
const PIXELS_HIGH: f32 = 900.0;

/// What the description leads to while the user holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AboutLink {
    /// The sheet on which the project is described.
    Edit,
    /// The time worked on it.
    Times,
}

impl AboutLink {
    const ALL: [AboutLink; 2] = [AboutLink::Edit, AboutLink::Times];

    fn label(self) -> &'static str {
        t(match self {
            AboutLink::Edit => tr_mark!("office.about_edit"),
            AboutLink::Times => tr_mark!("office.about_times"),
        })
    }
}

/// What a click on the papers does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DocumentUse {
    /// Takes the paper into the hand.
    Take(DeskPaper),
    /// Puts back what is in the hand.
    PutBack,
    Follow(AboutLink),
}

/// Where a paper is in the room: its middle, and how it is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    middle: Vec3,
    turn: Quat,
}

impl Pose {
    /// Lying at `spot` with its face up, `height` over the table.
    fn lying(spot: DeskSpot, height: f32) -> Pose {
        let turn = Quat::from_rotation_y(spot.turn()) * Quat::from_rotation_x(-FRAC_PI_2);
        Pose { middle: Vec3::new(spot.x(), TABLE + height, spot.z()), turn }
    }

    fn of(placement: Affine3A) -> Pose {
        let (_, turn, middle) = placement.to_scale_rotation_translation();
        Pose { middle, turn }
    }

    fn placement(self) -> Affine3A {
        Affine3A::from_rotation_translation(self.turn, self.middle)
    }

    /// `part` of the way to `goal`, all of it where hardly any is left.
    fn towards(self, goal: Pose, part: f32) -> Pose {
        /// In meters and radians.
        const ARRIVED: f32 = 0.0004;
        let next = Pose { middle: self.middle.lerp(goal.middle, part), turn: self.turn.slerp(goal.turn, part) };
        let is_there =
            next.middle.distance(goal.middle) < ARRIVED && next.turn.angle_between(goal.turn).abs() < ARRIVED * 10.0;
        if is_there { goal } else { next }
    }
}

/// A paper the user moves over the desk.
#[derive(Clone, Debug)]
struct Dragged {
    paper: DeskPaper,
    /// Its middle as seen from the place of the hand.
    grip: Vec2,
    spot: DeskSpot,
}

/// All the look of the papers depends on, wherever they are.
#[derive(Clone, Debug, PartialEq)]
struct Look {
    /// The office's version.
    version: u64,
    project: Option<ProjectId>,
    held: Option<DeskPaper>,
    tags: TagList,
    scale: f32,
    pictures: Vec<(DeskPaper, Picture)>,
}

/// A paper with what is printed on it.
struct Printed {
    paper: DeskPaper,
    kind: Stack,
    size: V2,
    spot: DeskSpot,
    laid_by: LaidBy,
    /// `None` where no picture could be made.
    sheet: Option<Sheet>,
    printed: DocumentSheet,
    content: Rc<Content>,
}

/// What a paper consists of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stack {
    One,
    Pile,
    Folder,
}

impl Stack {
    fn of(contents: &PaperContents<'_>) -> Stack {
        match contents {
            PaperContents::About => Stack::One,
            PaperContents::File(file) if DocumentKind::of(file) == DocumentKind::Folder => Stack::Folder,
            PaperContents::File(_) => Stack::One,
            PaperContents::Pile(..) => Stack::Pile,
        }
    }

    /// How much higher than a single sheet it is.
    fn height(self) -> f32 {
        match self {
            Stack::One => 0.0,
            Stack::Pile => PILE_HEIGHT,
            Stack::Folder => FOLDER_HEIGHT,
        }
    }
}

/// How thick a folder is.
const FOLDER_HEIGHT: f32 = 0.003;

#[derive(Default)]
pub(crate) struct Documents {
    /// What is on the desk; `None` until the user has seen it.
    board: Option<Board>,
    /// The papers the user took or moved, the last one uppermost.
    raised: Vec<DeskPaper>,
    held: Option<DeskPaper>,
    dragged: Option<Dragged>,
    printed: Option<(Look, Vec<Printed>)>,
    sheets: Sheets<DeskPaper>,
    /// Where each paper is now, and the time (seconds of the animation clock) of that.
    poses: HashMap<DeskPaper, Pose>,
    since: f64,
    /// The papers in the room, with the poses they are made for.
    shown: Papers,
    shown_poses: Vec<Pose>,
    /// While the papers of another project come.
    exchange: Option<(Exchange, Papers)>,
    revision: u64,
}

/// Where the user is when the papers are looked at.
pub(crate) struct Onlooker<'a> {
    pub(crate) camera: Camera,
    /// The picture.
    pub(crate) area: Rect,
    /// Pixels per point.
    pub(crate) scale: f32,
    pub(crate) now: f64,
    pub(crate) motion: Motion,
    pub(crate) tags: &'a TagList,
}

impl Documents {
    /// The papers of what is on the desk as they lie now, and whether one still moves.
    pub(crate) fn lay(
        &mut self,
        board: Board,
        onlooker: &Onlooker<'_>,
        vcx: &mut ViewMut<'_>,
        cx: &mut App,
    ) -> (&Papers, bool) {
        if self.board != Some(board) {
            if self.board.is_some() && !onlooker.motion.transitions_off() {
                self.exchange = Some((Exchange::new(&ROUTE, &self.shown, onlooker.now), Papers::default()));
            }
            self.board = Some(board);
            // The papers that go keep their pictures.
            self.sheets.clear();
            (self.raised, self.held, self.dragged) = Default::default();
            self.poses.clear();
        }
        self.print(onlooker, vcx, cx);
        let is_moving = self.step(onlooker);
        if let Some((exchange, _)) = self.exchange.take() {
            self.revision += 1;
            let shown = exchange.shown(&self.shown, onlooker.now, self.revision);
            self.exchange = shown.map(|shown| (exchange, shown));
        }
        match &self.exchange {
            Some((_, shown)) => (shown, true),
            None => (&self.shown, is_moving),
        }
    }

    fn print(&mut self, onlooker: &Onlooker<'_>, vcx: &mut ViewMut<'_>, cx: &mut App) {
        let case = vcx.host().path_case();
        let files = self.project(cx).map(|project| shown_files(&project.papers(case))).unwrap_or_default();
        let look = Look {
            version: keeper(cx).version(cx),
            project: self.project_id(),
            held: self.held.clone(),
            tags: onlooker.tags.clone(),
            scale: onlooker.scale,
            pictures: pictures(&files, vcx, cx),
        };
        if self.printed.as_ref().is_some_and(|(printed, _)| *printed == look) {
            return;
        }
        let project = self.project(cx);
        let printed: Vec<Printed> = project
            .into_iter()
            .flat_map(|project| project.papers(case).into_iter().map(move |lying| (project, lying)))
            .map(|(project, lying)| self.print_one(project, &lying, &look))
            .collect();
        let is_there = |paper: &DeskPaper| printed.iter().any(|one| one.paper == *paper);
        self.poses.retain(|paper, _| is_there(paper));
        self.raised.retain(&is_there);
        self.held = self.held.take().filter(&is_there);
        self.dragged = self.dragged.take().filter(|dragged| is_there(&dragged.paper));
        if let Some((before, lying)) = self.printed.take()
            && before.project == look.project
        {
            let lay_so = |one: &Printed| lying.iter().any(|old| old.paper == one.paper && old.spot == one.spot);
            // What was just laid down is uppermost.
            for one in printed.iter().filter(|one| one.laid_by == LaidBy::User && !lay_so(one)) {
                self.raise(&one.paper);
            }
        }
        self.printed = Some((look, printed));
        // So that they are put together anew.
        self.shown_poses.clear();
    }

    fn print_one(&mut self, project: &Project, lying: &LyingPaper<'_>, look: &Look) -> Printed {
        let paper = lying.contents.paper();
        let size = extent(lying.contents.size());
        let reading = if look.held.as_ref() == Some(&paper) { Reading::InHand } else { Reading::Lying };
        let picture = look.pictures.iter().find(|(of, _)| *of == paper).map(|(_, picture)| picture.clone());
        let printed = DocumentSheet::of(&lying.contents, project, &look.tags, reading, picture);
        Printed {
            sheet: self.sheets.of(paper.clone(), size, PIXELS_HIGH / size.y, look.scale),
            kind: Stack::of(&lying.contents),
            spot: lying.spot,
            laid_by: lying.laid_by,
            content: Rc::new(Content { print: printed.print.clone(), width: size.x }),
            printed,
            size,
            paper,
        }
    }

    fn project<'a>(&self, cx: &'a App) -> Option<&'a Project> {
        keeper(cx).office(cx).project(self.project_id()?)
    }

    fn project_id(&self) -> Option<ProjectId> {
        self.board?.project()
    }

    fn all(&self) -> &[Printed] {
        self.printed.as_ref().map_or(&[], |(_, printed)| printed)
    }

    fn find(&self, paper: &DeskPaper) -> Option<&Printed> {
        self.all().iter().find(|one| one.paper == *paper)
    }

    /// Where every paper wants to be.
    fn goals(&self, onlooker: &Onlooker<'_>) -> Vec<Pose> {
        let rank = |paper: &DeskPaper| self.raised.iter().position(|raised| raised == paper);
        let mut order: Vec<usize> = (0..self.all().len()).collect();
        // Those never touched stay below, in the order of the project.
        order.sort_by_key(|&index| rank(&self.all()[index].paper));
        let height_of = |index: usize| order.iter().position(|&other| other == index).unwrap_or_default() as f32;
        let goal = |(index, one): (usize, &Printed)| {
            let height = LOWEST + height_of(index) * STEP + one.kind.height();
            if self.held.as_ref() == Some(&one.paper) {
                return Pose::of(in_hand(onlooker.camera, onlooker.area, one.size));
            }
            match &self.dragged {
                Some(dragged) if dragged.paper == one.paper => Pose::lying(dragged.spot, height + LIFT),
                Some(_) | None => Pose::lying(one.spot, height),
            }
        };
        self.all().iter().enumerate().map(goal).collect()
    }

    /// Moves the papers on until now and puts them into the room; returns whether one still moves.
    fn step(&mut self, onlooker: &Onlooker<'_>) -> bool {
        /// A longer pause between two frames counts as this long, so a hitch does not become a jump.
        const LONGEST_FRAME: f32 = 0.05;
        let seconds = ((onlooker.now - self.since) as f32).clamp(0.0, LONGEST_FRAME);
        self.since = onlooker.now;
        let part = if onlooker.motion.transitions_off() { 1.0 } else { 1.0 - (-seconds * RATE).exp() };
        let goals = self.goals(onlooker);
        let step = |(one, goal): (&Printed, &Pose)| {
            let from = self.poses.get(&one.paper).copied().unwrap_or(*goal);
            from.towards(*goal, part)
        };
        let poses: Vec<Pose> = self.all().iter().zip(&goals).map(step).collect();
        let is_moving = poses != goals;
        let at = self.all().iter().map(|one| one.paper.clone()).zip(poses.iter().copied()).collect();
        self.poses = at;
        if poses != self.shown_poses || self.shown.contents.len() != self.all().len() {
            self.show(&poses);
            self.shown_poses = poses;
        }
        is_moving
    }

    fn show(&mut self, poses: &[Pose]) {
        self.revision += 1;
        let mut papers = Papers { revision: self.revision, ..Papers::default() };
        for (one, pose) in self.all().iter().zip(poses) {
            let Some(sheet) = one.sheet else { continue };
            let placement = pose.placement();
            let thing = Thing::Document(one.paper.clone());
            let is_held = self.held.as_ref() == Some(&one.paper);
            let face = if is_held { held_paper } else { placed_paper };
            papers.parts.push((face(sheet, one.size, placement), thing.clone()));
            let below = match one.kind {
                Stack::One => Vec::new(),
                Stack::Pile => under_sheets(sheet, one.size, placement),
                Stack::Folder => cardboard(one.size, placement),
            };
            papers.parts.extend(below.into_iter().map(|object| (object, thing.clone())));
            papers.contents.push((sheet, one.content.clone()));
        }
        self.sheets.keep(&papers.contents);
        self.shown = papers;
    }

    pub(crate) fn is_held(&self) -> bool {
        self.held.is_some()
    }

    pub(crate) fn is_dragged(&self) -> bool {
        self.dragged.is_some()
    }

    /// What a click along `ray`, which meets `thing` first, does to a user who sits over the desk.
    pub(crate) fn use_along(&self, ray: Ray, thing: Option<&Thing>) -> Option<DocumentUse> {
        let paper = match thing {
            Some(Thing::Document(paper)) => Some(paper),
            Some(_) | None => None,
        };
        match (&self.held, paper) {
            (None, paper) => paper.cloned().map(DocumentUse::Take),
            (Some(held), Some(paper)) if held == paper => {
                Some(self.link_along(ray).map_or(DocumentUse::PutBack, DocumentUse::Follow))
            }
            (Some(_), _) => Some(DocumentUse::PutBack),
        }
    }

    /// The link on the held paper that `ray` meets.
    fn link_along(&self, ray: Ray) -> Option<AboutLink> {
        let one = self.find(self.held.as_ref()?)?;
        let ray = seen_from(ray, self.poses.get(&one.paper)?.placement());
        let far = -ray.origin.z / ray.direction.z;
        let at = ray.origin + ray.direction * far;
        let is_met = far > 0.0 && far.is_finite();
        is_met.then(|| one.printed.link_at(v2(at.x + one.size.x / 2.0, one.size.y / 2.0 - at.y))).flatten()
    }

    /// The middle of `paper` in the room.
    pub(crate) fn place_of(&self, paper: &DeskPaper) -> Option<Vec3> {
        self.poses.get(paper).map(|pose| pose.middle)
    }

    fn raise(&mut self, paper: &DeskPaper) {
        self.raised.retain(|raised| raised != paper);
        self.raised.push(paper.clone());
    }

    /// Takes `paper` into the hand.
    pub(crate) fn take(&mut self, paper: DeskPaper) {
        self.raise(&paper);
        self.held = Some(paper);
    }

    /// Puts what is in the hand back to its place, on top of the others; returns whether there was something.
    pub(crate) fn put_back(&mut self) -> bool {
        self.held.take().is_some()
    }

    /// Begins to move `paper` where `sight` meets the table.
    pub(crate) fn grab(&mut self, paper: &DeskPaper, sight: Ray) {
        let Some(spot) = self.find(paper).map(|one| one.spot).filter(|_| self.held.is_none()) else { return };
        let Some(at) = seen_place(Base::Table, sight) else { return };
        self.raise(paper);
        self.dragged = Some(Dragged { paper: paper.clone(), grip: Vec2::new(spot.x(), spot.z()) - at, spot });
    }

    /// The hand moves to where `sight` meets the table.
    pub(crate) fn drag(&mut self, sight: Ray) {
        if let (Some(dragged), Some(at)) = (&mut self.dragged, seen_place(Base::Table, sight)) {
            let middle = at + dragged.grip;
            dragged.spot = dragged.spot.at(middle.x, middle.y);
        }
    }

    /// Lets go of the paper that is moved, which stays there; returns whether there was one.
    pub(crate) fn drop(&mut self, case: PathCase, cx: &mut App) -> bool {
        let Some(Dragged { paper, spot, .. }) = self.dragged.take() else { return false };
        self.keep(paper, spot, case, cx);
        true
    }

    /// Lets the paper that is moved go back to where it was.
    pub(crate) fn cancel(&mut self) -> bool {
        self.dragged.take().is_some()
    }

    fn keep(&self, paper: DeskPaper, spot: DeskSpot, case: PathCase, cx: &mut App) {
        let Some(id) = self.project_id() else { return };
        let mut put = |office: &mut crate::model::Office| {
            if let Some(project) = office.project_mut(id) {
                project.desk.put(paper.clone(), spot, case);
            }
        };
        keeper(cx).change(ChangeId::new(), &mut put, cx);
    }

    /// Moves `paper` one step to a side.
    pub(crate) fn nudge(&mut self, paper: &DeskPaper, turn: Turn, case: PathCase, cx: &mut App) -> bool {
        const STEP: f32 = 0.03;
        let Some(spot) = self.find(paper).map(|one| one.spot) else { return false };
        let (right, near) = match turn {
            Turn::Left => (-STEP, 0.0),
            Turn::Right => (STEP, 0.0),
            Turn::Up => (0.0, -STEP),
            Turn::Down => (0.0, STEP),
        };
        self.raise(paper);
        self.keep(paper.clone(), spot.at(spot.x() + right, spot.z() + near), case, cx);
        true
    }

    /// The papers from left to right, for the keyboard.
    pub(crate) fn stops(&self) -> Vec<DeskPaper> {
        let mut papers: Vec<&Printed> = self.all().iter().collect();
        papers.sort_by(|one, other| one.spot.x().total_cmp(&other.spot.x()));
        papers.into_iter().map(|one| one.paper.clone()).collect()
    }
}

/// The thumbnails on the papers, those that are there; the view is painted again when others arrive.
fn pictures(files: &[(DeskPaper, LocalPath)], vcx: &mut ViewMut<'_>, cx: &mut App) -> Vec<(DeskPaper, Picture)> {
    /// The size they are asked for in: about as large as they are seen in the hand.
    const PIXELS: u32 = 512;
    let host = vcx.host();
    let generation = with_icons(host, cx, |icons, _| Some(vcx.core.icon_generation(icons)));
    let Some(generation) = generation else { return Vec::new() };
    let viewer = thumbnails::Viewer { entity: vcx.core.list_id(), generation };
    let paths: Vec<&LocalPath> = files.iter().map(|(_, path)| path).collect();
    let icons = thumbnails(&paths, PIXELS, viewer, host, cx);
    let picture =
        |((paper, _), icon): (&(DeskPaper, LocalPath), Option<Icon>)| Some((paper.clone(), Picture::of(&icon?)?));
    files.iter().zip(icons).filter_map(picture).collect()
}

/// The files on this computer that are to be seen on `papers`; a folder has no thumbnail.
fn shown_files(papers: &[LyingPaper<'_>]) -> Vec<(DeskPaper, LocalPath)> {
    let shown = papers.iter().filter_map(|lying| {
        let file = lying.contents.uppermost().filter(|file| DocumentKind::of(file) != DocumentKind::Folder)?;
        Some((lying.contents.paper(), file.path().local()?.clone()))
    });
    shown.collect()
}

/// The sheets of a pile below the uppermost one, as if put down by hand.
fn under_sheets(sheet: Sheet, size: V2, placement: Affine3A) -> Vec<Object> {
    /// To the right and up (meters), and turned (radians), from above to below.
    const SHIFTS: [(f32, f32, f32); 5] = [
        (0.0, 0.0045, 0.059),
        (0.006, -0.0045, 0.089),
        (-0.006, 0.0045, 0.075),
        (0.0, -0.0045, 0.024),
        (0.006, 0.0045, -0.039),
    ];
    const APART: f32 = 0.0008;
    let below = |(index, (right, up, turn)): (usize, (f32, f32, f32))| {
        let shift = Vec3::new(right, up, -(index as f32 + 1.0) * APART);
        placed_paper(sheet, size, placement * Affine3A::from_rotation_translation(Quat::from_rotation_z(turn), shift))
    };
    SHIFTS.into_iter().enumerate().map(below).collect()
}

/// What a folder has below its front: its back with the tab.
fn cardboard(size: V2, placement: Affine3A) -> Vec<Object> {
    const ROUGHNESS: f32 = 0.9;
    const TAB: V2 = v2(0.085, 0.014);
    const APART: f32 = 0.0004;
    const THICK: f32 = FOLDER_HEIGHT - 2.0 * APART;
    let depth = -(APART + THICK / 2.0);
    let back = block(Vec3::new(0.0, 0.0, depth), Vec3::new(size.x, size.y, THICK), FOLDER, ROUGHNESS);
    let tab_middle = Vec3::new((size.x - TAB.x) / 2.0 - 0.012, (size.y + TAB.y) / 2.0, depth);
    let tab = block(tab_middle, Vec3::new(TAB.x, TAB.y, THICK), FOLDER, ROUGHNESS);
    [back, tab].into_iter().map(|object| object.moved(placement)).collect()
}
