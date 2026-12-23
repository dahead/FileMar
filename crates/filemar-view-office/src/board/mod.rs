//! The pinboard ([`Pinboard`]): on it hang the card, the notes and the tasks of the project on the desk and the number of
//! its files, or what belongs to no project, and in a corner one pin of each tag. A sheet is taken in the [`hand`] and let go on the board or on the
//! calendar beside it. [`paper`] says what the papers look like, [`shapes`] how they are made, and [`hang`] hangs them.

mod hand;
mod hang;
pub(crate) mod paper;
mod shapes;
mod stop;

use crate::clockwork;
use crate::current::{current, take_up};
use crate::dates::today;
use crate::desk::{placement, seen_from};
use crate::exchange::{Exchange, Route, Wave};
use crate::keeper::keeper;
use crate::model::{
    Board, ChangeId, Furnishing, Office, ProjectId, Schedule, Search, Sheet as Paper, Spot, Status, StickyNoteId,
    TaskId, WorkingHours,
};
use crate::papers::{Papers, Sheets};
use crate::prefs::OfficePrefs;
use crate::room::{BOARD_HEIGHT, BOARD_WIDTH, Thing};
use crate::wall_calendar::CalendarPlace;
use filemar_core::tags::{TagChange, TagList};
use filemar_fs::day::Day;
use filemar_fs::path::PathCase;
use filemar_fs::tags::TagId;
use filemar_ui_base::anim::Motion;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::App;
use gpui::space::glam::{Affine3A, Vec3};
use gpui::space::{Ray, Sheet};
pub(crate) use hand::HandPlace;
use hand::{Hand, Held};
use hang::{Hanging, is_on_cork};
use paper::{PROJECT_CARD_SIZE, STICKY_SIZE};
use shapes::CORK;
pub(crate) use shapes::{block, held_paper, linear, paper_material, placed_paper, turned_mesh};
use std::sync::Arc;

/// The board's upper left corner to its lower right one.
const CORK_AREA: Rect = Rect { min: V2::ZERO, max: v2(BOARD_WIDTH, BOARD_HEIGHT) };
/// The supply of pins: the last one's place, and the width they share.
const SUPPLY: V2 = v2(BOARD_WIDTH - 0.05, 0.05);
const SUPPLY_WIDTH: f32 = 0.7;
const PIN_STEP: f32 = 0.055;
/// How close to a pin of the supply it is taken.
const PIN_REACH: f32 = 0.027;
/// The project's card, in the upper left corner.
const PROJECT_CARD: Rect = Rect { min: GRID, max: v2(GRID.x + PROJECT_CARD_SIZE.x, GRID.y + PROJECT_CARD_SIZE.y) };
/// The board has columns and rows for the card, the tasks' sheets and the notes that were not stuck anywhere by hand:
/// where the first ones begin, from one to the next, and how many there are.
const GRID: V2 = v2(0.07, 0.1);
const GRID_STEP: V2 = v2(0.29, 0.31);
const COLUMNS: usize = 6;
const ROWS: usize = 3;

/// Something that hangs on the board or belongs to it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Pinned {
    /// The card of the project whose things hang there, or of what belongs to none.
    ProjectCard,
    Task(TaskId),
    StickyNote(StickyNoteId),
    /// A pin of the supply.
    Pin(TagId),
    /// Says what is looked for.
    SearchStrip,
    /// Says how many files the project has.
    FileTag,
    /// A project's card in the hand.
    HeldProjectCard,
    /// The stack of empty sticky notes on the desk.
    StickyPad,
    /// The sheet the user writes on.
    Editor,
}

/// A sheet to write on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ToOpen {
    /// A task, and the change its writing belongs to: that which made it, if it is new.
    Task(TaskId, ChangeId),
    /// A project, and the change its writing belongs to.
    Project(ProjectId, ChangeId),
    /// The time worked on a project.
    Times(ProjectId),
    StickyNote(StickyNoteId),
    /// An empty sticky note for a board that is stuck here once something is written on it, or where there is room
    /// for it.
    NewStickyNote(Board, Option<Spot>),
}

/// What letting go of the held thing led to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Dropped {
    Done,
    Open(ToOpen),
}

/// The sheet the user writes on, before their eyes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HeldSheet {
    pub(crate) sheet: Sheet,
    pub(crate) size: V2,
    pub(crate) placement: Affine3A,
}

impl PartialEq for HeldSheet {
    fn eq(&self, other: &HeldSheet) -> bool {
        self.sheet.id() == other.sheet.id() && self.size == other.size && self.placement == other.placement
    }
}

/// All the look of the board depends on.
#[derive(Clone, Debug, PartialEq)]
struct Look {
    /// The office's version.
    version: u64,
    board: Board,
    search: Search,
    hand: Option<Hand>,
    tags: TagList,
    today: Day,
    scale: f32,
    editor: Option<HeldSheet>,
    /// Moves what hangs there from the origin.
    way: Affine3A,
}

/// The board as it hangs.
struct Hung {
    shown: Papers,
    /// Where each paper hangs on the board, the uppermost last.
    papers: Vec<(Rect, Pinned)>,
}

#[derive(Default)]
pub(crate) struct Pinboard {
    search: Search,
    hand: Option<Hand>,
    prefs: Arc<OfficePrefs>,
    tags: TagList,
    sheets: Sheets<Pinned>,
    hung: Option<(Look, Hung)>,
    /// While the sheets of another project come.
    exchange: Option<(Exchange, Papers)>,
    revision: u64,
}

/// The sheets fall behind the desk, and the new ones come from above.
static ROUTE: Route = Route {
    leaving: Wave { first: 0.0, step: 0.035 },
    // The table top hides them there.
    end: |at| Vec3::new(at.x, 0.6, 0.25),
    coming: Wave { first: 0.42, step: 0.07 },
    start: |at| Vec3::new(at.x, at.y + 0.9, 0.3),
    takes: |thing| match thing {
        Thing::Pinned(Pinned::ProjectCard | Pinned::Task(_) | Pinned::StickyNote(_) | Pinned::FileTag) => true,
        Thing::Pinned(
            Pinned::Pin(_) | Pinned::StickyPad | Pinned::SearchStrip | Pinned::HeldProjectCard | Pinned::Editor,
        )
        | Thing::LightSwitch
        | Thing::Window
        | Thing::Standing(_)
        | Thing::WindingKey
        | Thing::TimerCard
        | Thing::Leaf(_)
        | Thing::Document(_)
        | Thing::Table => false,
    },
    left: Thing::Standing(Furnishing::Pinboard),
};

impl Pinboard {
    pub(crate) fn set_up(&mut self, prefs: Arc<OfficePrefs>, tags: TagList) {
        self.prefs = prefs;
        self.tags = tags;
    }

    pub(crate) fn tags(&self) -> &TagList {
        &self.tags
    }

    pub(crate) fn hours(&self) -> &WorkingHours {
        &self.prefs.hours
    }

    pub(crate) fn search(&self) -> &Search {
        &self.search
    }

    pub(crate) fn search_mut(&mut self) -> &mut Search {
        &mut self.search
    }

    /// Lets go of the pictures and of what is in the hand.
    pub(crate) fn leave(&mut self) {
        self.hand = None;
        self.hung = None;
        self.exchange = None;
        self.sheets.clear();
    }

    /// Ends what the user is in the middle of on the board, the hand first; returns whether there was something.
    pub(crate) fn cancel(&mut self) -> bool {
        self.hand.take().is_some() || std::mem::take(&mut self.search).is_on()
    }

    /// The board as it hangs at the time `now`, on a screen with `scale` pixels per point, with the sheet the user writes
    /// on, and whether something on it moves by itself.
    pub(crate) fn hang(
        &mut self,
        scale: f32,
        editor: Option<HeldSheet>,
        way: Affine3A,
        now: f64,
        motion: Motion,
        cx: &App,
    ) -> (&Papers, bool) {
        let keeper = keeper(cx);
        let look = Look {
            version: keeper.version(cx),
            board: current(cx),
            search: self.search.clone(),
            hand: self.hand.clone(),
            tags: self.tags.clone(),
            today: today(),
            scale,
            editor,
            way,
        };
        if self.hung.as_ref().is_none_or(|(hung, _)| *hung != look) {
            if let Some((before, hung)) = &self.hung
                && before.board != look.board
            {
                let exchange = Exchange::new(&ROUTE, &hung.shown, now);
                self.exchange = (!motion.transitions_off()).then_some((exchange, Papers::default()));
                // The sheets that go keep their pictures.
                self.sheets.clear();
            }
            self.revision += 1;
            let hung = Hanging::new(&look, keeper.office(cx), &mut self.sheets).finish(self.revision);
            self.hung = Some((look, hung));
        }
        let (_, hung) = self.hung.as_ref().expect("the board was just hung");
        if let Some((exchange, _)) = self.exchange.take() {
            self.revision += 1;
            let shown = exchange.shown(&hung.shown, now, self.revision);
            self.exchange = shown.map(|shown| (exchange, shown));
        }
        match &self.exchange {
            Some((_, shown)) => (shown, true),
            None => (&hung.shown, false),
        }
    }

    fn way(&self) -> Affine3A {
        placement(Furnishing::Pinboard, &self.prefs.desk)
    }

    /// The place on the board that `ray` meets `height` in front of the wall, also beside the board.
    fn on_board(&self, ray: Ray, height: f32) -> Option<V2> {
        shapes::on_board(seen_from(ray, self.way()), height)
    }

    /// The place in the room of `at` on the board, `height` in front of the wall.
    fn in_room(&self, at: V2, height: f32) -> Vec3 {
        self.way().transform_point3(shapes::in_space(at, height))
    }

    fn papers(&self) -> &[(Rect, Pinned)] {
        self.hung.as_ref().map_or(&[], |(_, hung)| &hung.papers)
    }

    /// The sheet to write on that using `pinned` leads to.
    pub(crate) fn to_open(&self, pinned: &Pinned, cx: &App) -> Option<ToOpen> {
        match pinned {
            Pinned::Task(task) => Some(ToOpen::Task(*task, ChangeId::new())),
            Pinned::StickyNote(note) => Some(ToOpen::StickyNote(*note)),
            Pinned::ProjectCard => current(cx).project().map(|project| ToOpen::Project(project, ChangeId::new())),
            Pinned::StickyPad => Some(ToOpen::NewStickyNote(current(cx), None)),
            // The pins of the supply are only there to be stuck somewhere, and the tag leads to the desk.
            Pinned::FileTag | Pinned::Pin(_) | Pinned::SearchStrip | Pinned::HeldProjectCard | Pinned::Editor => None,
        }
    }

    /// Whether `ray` meets free cork, where a new task can hang.
    pub(crate) fn is_free(&self, ray: Ray) -> bool {
        self.on_board(ray, CORK).is_some_and(|at| {
            is_on_cork(at) && self.supply_at(at).is_none() && !self.papers().iter().any(|(area, _)| area.contains(at))
        })
    }

    /// Hangs up a new task, with the pin `tag` if there is one.
    pub(crate) fn new_task(&self, tag: Option<&TagId>, cx: &mut App) -> Option<ToOpen> {
        let (change, board) = (ChangeId::new(), current(cx));
        let mut made = None;
        keeper(cx).change(
            change,
            &mut |office| {
                made = match board {
                    Board::General => Some(office.add_task(Schedule::Undated)),
                    Board::Project(project) => office.add_project_task(project, Status::None).ok(),
                };
                if let (Some(tag), Some(task)) = (tag, made.and_then(|id| office.task_mut(id))) {
                    task.tags = task.tags.changed(&TagChange::Add(tag.clone()));
                }
            },
            cx,
        );
        Some(ToOpen::Task(made?, change))
    }

    /// The pin of the supply at `at`.
    fn supply_at(&self, at: V2) -> Option<TagId> {
        let pins = supply(&self.tags).map(|(place, tag, _)| ((at - place).x.hypot((at - place).y), tag));
        let (away, tag) = pins.min_by(|(one, _), (other, _)| one.total_cmp(other))?;
        (away < PIN_REACH).then_some(tag)
    }

    pub(crate) fn is_carrying(&self) -> bool {
        self.hand.is_some()
    }

    /// The project of the task or of the card in the hand.
    pub(crate) fn carried_project(&self, office: &Office) -> Option<ProjectId> {
        match &self.hand.as_ref()?.held {
            Held::Task { task, .. } => office.task(*task)?.project(),
            Held::ProjectCard(project) => Some(*project),
            Held::StickyNote(_) | Held::NewStickyNote | Held::Pin(_) => None,
        }
    }

    /// The sheet in the hand that can be thrown away.
    pub(crate) fn carried_sheet(&self) -> Option<Paper> {
        match &self.hand.as_ref()?.held {
            Held::Task { task, .. } => Some(Paper::Task(*task)),
            Held::StickyNote(note) => Some(Paper::StickyNote(*note)),
            Held::ProjectCard(project) => Some(Paper::Project(*project)),
            Held::NewStickyNote | Held::Pin(_) => None,
        }
    }

    /// Takes what `ray`, which meets `pinned` first, points at into the hand.
    pub(crate) fn grab(&mut self, pinned: &Pinned, ray: Ray, cx: &App) {
        let taken = self.taken(pinned, ray, cx);
        self.take(taken, ray, cx);
    }

    /// Takes the card of `project`, listed where `ray` points, into the hand.
    pub(crate) fn grab_project_card(&mut self, project: ProjectId, ray: Ray, cx: &App) {
        self.take(Some((Held::ProjectCard(project), PROJECT_CARD_SIZE * 0.5)), ray, cx);
    }

    fn take(&mut self, taken: Option<(Held, V2)>, ray: Ray, cx: &App) {
        let place = HandPlace::Board;
        let points = self.on_board(ray, CORK).zip(self.on_board(ray, place.height()));
        self.hand = taken.zip(points).map(|((held, grip), (at, before))| {
            if let Some(sound) = held.taken_sound() {
                clockwork::play(sound, cx);
            }
            Hand { held, grip, at, before, place, tilt: 0.0 }
        });
    }

    /// What is taken and where it is held.
    fn taken(&self, pinned: &Pinned, ray: Ray, cx: &App) -> Option<(Held, V2)> {
        let at = self.on_board(ray, CORK)?;
        if let Some(tag) = self.supply_at(at) {
            return Some((Held::Pin(tag), V2::ZERO));
        }
        let area = || self.papers().iter().rev().find(|(_, paper)| paper == pinned).map(|&(area, _)| area);
        match pinned {
            Pinned::Task(task) => {
                let area = area()?;
                Some((Held::Task { task: *task, size: area.size() }, at - area.min))
            }
            Pinned::StickyNote(note) => Some((Held::StickyNote(*note), at - area()?.min)),
            Pinned::StickyPad => Some((Held::NewStickyNote, STICKY_SIZE * 0.5)),
            Pinned::Pin(tag) => Some((Held::Pin(tag.clone()), V2::ZERO)),
            Pinned::ProjectCard => Some((Held::ProjectCard(current(cx).project()?), at - area()?.min)),
            Pinned::FileTag | Pinned::SearchStrip | Pinned::HeldProjectCard | Pinned::Editor => None,
        }
    }

    /// The hand moves to where `ray` points, holding the thing in `place`.
    pub(crate) fn carry(&mut self, ray: Ray, place: HandPlace) {
        if let (Some(at), Some(before)) = (self.on_board(ray, CORK), self.on_board(ray, place.height()))
            && let Some(hand) = &mut self.hand
        {
            hand.moved(at, before, place);
        }
    }

    /// Lets go of what is in the hand over the board. What cannot hang there goes back to where it was.
    pub(crate) fn let_go(&mut self, cx: &mut App) -> Option<Dropped> {
        let hand = self.open_hand(cx)?;
        if !is_on_cork(hand.at) {
            return None;
        }
        let spot = spot(hand.corner(), STICKY_SIZE);
        match hand.held {
            // They hang in rows.
            Held::Task { .. } | Held::ProjectCard(_) => {}
            Held::StickyNote(note) => change(cx, |office| _ = office.move_sticky_note(note, spot)),
            Held::NewStickyNote => return Some(Dropped::Open(ToOpen::NewStickyNote(current(cx), Some(spot)))),
            Held::Pin(tag) => match self.paper_at(hand.at) {
                Some(Pinned::ProjectCard) => {
                    if let Some(project) = current(cx).project() {
                        tag_project(project, &tag, cx);
                    }
                }
                Some(Pinned::Task(task)) => change(cx, |office| {
                    if let Some(task) = office.task_mut(task) {
                        task.tags = task.tags.changed(&TagChange::Add(tag.clone()));
                    }
                }),
                Some(_) => {}
                None => return self.new_task(Some(&tag), cx).map(Dropped::Open),
            },
        }
        Some(Dropped::Done)
    }

    /// Lets go of what is in the hand over `place` of the calendar: a task is planned for the day or joins the project,
    /// a note goes to the project's board, a project becomes a part of the other one, and a pin tags it.
    pub(crate) fn let_go_on(&mut self, place: CalendarPlace, case: PathCase, cx: &mut App) -> Option<Dropped> {
        let held = self.open_hand(cx)?.held;
        match (held, place) {
            (Held::Task { task, .. }, CalendarPlace::Day(day)) => change(cx, |office| {
                if let Some(task) = office.task_mut(task) {
                    task.schedule = task.schedule.moved_to(day);
                }
            }),
            // A project that is gone meanwhile takes nothing.
            (Held::Task { task, .. }, CalendarPlace::Row(board)) => {
                change(cx, |office| _ = office.assign(task, board.project()));
            }
            (Held::StickyNote(note), CalendarPlace::Row(board)) => {
                change(cx, |office| _ = office.hand_sticky_note_to(note, board));
            }
            (Held::NewStickyNote, CalendarPlace::Row(board)) => {
                return Some(Dropped::Open(ToOpen::NewStickyNote(board, None)));
            }
            (Held::ProjectCard(project), CalendarPlace::Row(Board::Project(into))) if project != into => {
                // While the project still has a time sheet, so that the time so far goes along.
                if current(cx) == Board::Project(project) {
                    take_up(Board::Project(into), cx);
                }
                change(cx, |office| _ = office.merge(project, into, case));
            }
            (Held::Pin(tag), CalendarPlace::Row(Board::Project(project))) => tag_project(project, &tag, cx),
            (Held::ProjectCard(_) | Held::Pin(_), CalendarPlace::Row(_)) => return None,
            (
                Held::StickyNote(_) | Held::NewStickyNote | Held::ProjectCard(_) | Held::Pin(_),
                CalendarPlace::Day(_),
            ) => {
                return None;
            }
        }
        Some(Dropped::Done)
    }

    fn open_hand(&mut self, cx: &App) -> Option<Hand> {
        let hand = self.hand.take()?;
        clockwork::play(hand.held.let_go_sound(), cx);
        Some(hand)
    }

    /// Where in the room the middle of a paper on the board is.
    pub(crate) fn place_of(&self, pinned: &Pinned) -> Option<Vec3> {
        let (area, _) = self.papers().iter().find(|(_, paper)| paper == pinned)?;
        Some(self.in_room(area.center(), CORK))
    }

    /// The uppermost paper at `at`.
    fn paper_at(&self, at: V2) -> Option<Pinned> {
        self.papers().iter().rev().find(|(area, _)| area.contains(at)).map(|(_, paper)| paper.clone())
    }

    /// What is looked for and found first, for the keyboard.
    pub(crate) fn first_found(&self, cx: &App) -> Option<Found> {
        if !self.search.is_on() {
            return None;
        }
        let office = keeper(cx).office(cx);
        let project = office.projects_by_rank().into_iter().find(|project| self.search.finds_project(project));
        let task = || office.tasks().find(|task| self.search.finds_task(office, task));
        let note = || office.sticky_notes().find(|note| self.search.finds_note(note));
        project
            .map(|project| Found { board: Board::Project(project.id()), sheet: None })
            .or_else(|| {
                let sheet = |task: &crate::model::Task| ToOpen::Task(task.id(), ChangeId::new());
                task().map(|task| Found {
                    board: task.project().map_or(Board::General, Board::Project),
                    sheet: Some(sheet(task)),
                })
            })
            .or_else(|| note().map(|note| Found { board: note.board(), sheet: Some(ToOpen::StickyNote(note.id())) }))
    }
}

/// What a search leads to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Found {
    pub(crate) board: Board,
    /// The sheet on the board, if it is not the project itself that was found.
    pub(crate) sheet: Option<ToOpen>,
}

fn change(cx: &mut App, mut f: impl FnMut(&mut Office)) {
    keeper(cx).change(ChangeId::new(), &mut f, cx);
}

fn tag_project(project: ProjectId, tag: &TagId, cx: &mut App) {
    change(cx, |office| {
        if let Some(project) = office.project_mut(project) {
            project.tags = project.tags.changed(&TagChange::Add(tag.clone()));
        }
    });
}

/// The spot of a paper of `size` with its upper left corner at `corner`, moved so that all of it is on the cork.
fn spot(corner: V2, size: V2) -> Spot {
    let most = CORK_AREA.max - size;
    Spot::new(corner.x.clamp(0.0, most.x) / BOARD_WIDTH, corner.y.clamp(0.0, most.y) / BOARD_HEIGHT)
}

/// Where a paper of `size` hangs at `spot`, all of it on the cork and beside the project's card, which stays readable.
fn spot_area(spot: Spot, size: V2) -> Rect {
    const GAP: f32 = 0.04;
    let most = CORK_AREA.max - size;
    let corner = v2((spot.x() * BOARD_WIDTH).min(most.x), (spot.y() * BOARD_HEIGHT).min(most.y));
    let area = Rect::from_min_size(corner, size);
    if !area.intersects(PROJECT_CARD) {
        return area;
    }
    let beside = PROJECT_CARD.max + v2(GAP, GAP) - corner;
    // The shorter way.
    let by = if beside.x < beside.y { v2(beside.x, 0.0) } else { v2(0.0, beside.y) };
    Rect::from_min_size(corner + by, size)
}

/// Where a sticky note hangs that was not stuck anywhere by hand: where it covers as few others as possible.
pub(crate) fn sticky_spot(office: &Office, board: Board) -> Spot {
    let taken: Vec<Rect> = office.sticky_notes_on(board).map(|note| spot_area(note.spot(), STICKY_SIZE)).collect();
    // Below the card first, then on to the right.
    let places = (0..COLUMNS).flat_map(|column| (1..ROWS).map(move |row| v2(column as f32, row as f32)));
    let places =
        places.map(|cell| Rect::from_min_size(GRID + v2(cell.x * GRID_STEP.x, cell.y * GRID_STEP.y), STICKY_SIZE));
    let best = places.min_by_key(|place| taken.iter().filter(|other| other.intersects(*place)).count());
    spot(best.map_or(GRID, |place| place.min), STICKY_SIZE)
}

/// The pins of the supply: one of each tag, with its place and color.
fn supply(tags: &TagList) -> impl Iterator<Item = (V2, TagId, gpui::Rgba)> + '_ {
    let step = PIN_STEP.min(SUPPLY_WIDTH / tags.len().max(1) as f32);
    let first = SUPPLY - v2(tags.len().saturating_sub(1) as f32 * step, 0.0);
    let place = move |index: usize| first + v2(index as f32 * step, 0.0);
    tags.iter().enumerate().map(move |(index, def)| (place(index), def.id(), def.color.to_rgba()))
}
