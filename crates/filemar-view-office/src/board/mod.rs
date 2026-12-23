//! The pinboard ([`Pinboard`]): on it hang the notes and tasks of the project on the desk, or those that belong to no
//! project, and in a corner one pin of each tag. A sheet is taken in the [`hand`] and let go on the board or on the
//! calendar beside it. [`paper`] says what the papers look like, [`shapes`] how they are made, and [`hang`] hangs them.

mod hand;
mod hang;
pub(crate) mod paper;
mod shapes;
mod stop;

use crate::clockwork;
use crate::dates::today;
use crate::desk::{placement, seen_from};
use crate::exchange::{Exchange, Route, Wave};
use crate::keeper::keeper;
use crate::model::{
    Board, ChangeId, Furnishing, Office, OnDesk, ProjectId, Schedule, Search, Sheet as Paper, Spot, Status,
    StickyNoteId, TaskId, WorkingHours,
};
use crate::papers::{Papers, Sheets};
use crate::prefs::OfficePrefs;
use crate::room::{BOARD_HEIGHT, BOARD_WIDTH, Thing};
use crate::wall_calendar::CalendarPlace;
use crate::wording::unnamed_project;
use filemar_audio::sound::Sound;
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
use paper::{PLATE_SIZE, STICKY_SIZE};
use shapes::CORK;
pub(crate) use shapes::{block, held_paper, linear, placed_paper, turned_mesh};
use std::sync::Arc;

/// The board's upper left corner to its lower right one.
const CORK_AREA: Rect = Rect { min: V2::ZERO, max: v2(BOARD_WIDTH, BOARD_HEIGHT) };
/// The supply of pins: the last one's place, and the width they share.
const SUPPLY: V2 = v2(BOARD_WIDTH - 0.05, 0.05);
const SUPPLY_WIDTH: f32 = 0.7;
const PIN_STEP: f32 = 0.055;
/// How close to a pin of the supply it is taken.
const PIN_REACH: f32 = 0.027;
/// The cork below the name plate, for notes that were not stuck anywhere by hand.
const FREE_CORK: Rect = Rect { min: v2(0.06, 0.24), max: v2(0.79, 1.08) };

/// Something that hangs on the board or belongs to it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Pinned {
    /// The name of the project whose things hang there.
    Plate,
    Task(TaskId),
    StickyNote(StickyNoteId),
    /// A pin of the supply.
    Pin(TagId),
    /// Says what is looked for.
    SearchStrip,
    /// A project's name plate in the hand.
    HeldPlate,
    /// The stack of empty sticky notes on the desk.
    StickyPad,
    /// The sheet the user writes on.
    Editor,
}

/// What a click on the board does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum BoardUse {
    Open(ToOpen),
    /// Looks for the sheets with this pin, or no longer.
    LookFor(TagId),
}

impl BoardUse {
    /// What is heard with it.
    pub(crate) fn sound(&self) -> Option<Sound> {
        match self {
            BoardUse::Open(_) => Some(Sound::Paper),
            BoardUse::LookFor(_) => None,
        }
    }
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
    /// The project on the desk became a part of this one.
    BecamePartOf(ProjectId),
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
        Thing::Pinned(Pinned::Plate | Pinned::Task(_) | Pinned::StickyNote(_)) => true,
        Thing::Pinned(
            Pinned::Pin(_) | Pinned::StickyPad | Pinned::SearchStrip | Pinned::HeldPlate | Pinned::Editor,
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

    /// Whose notes and tasks hang there.
    pub(crate) fn board(&self, cx: &App) -> Board {
        self.prefs.on_desk.board(keeper(cx).office(cx))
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
            board: self.board(cx),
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

    /// The use of the pin of the supply that `ray` meets or comes close to.
    pub(crate) fn pin_use(&self, ray: Ray) -> Option<BoardUse> {
        self.supply_at(self.on_board(ray, CORK)?).map(BoardUse::LookFor)
    }

    /// What using `pinned` does.
    pub(crate) fn use_of(&self, pinned: &Pinned, cx: &App) -> Option<BoardUse> {
        match pinned {
            Pinned::Task(task) => Some(BoardUse::Open(ToOpen::Task(*task, ChangeId::new()))),
            Pinned::StickyNote(note) => Some(BoardUse::Open(ToOpen::StickyNote(*note))),
            Pinned::Plate => {
                self.board(cx).project().map(|project| BoardUse::Open(ToOpen::Project(project, ChangeId::new())))
            }
            Pinned::Pin(tag) => Some(BoardUse::LookFor(tag.clone())),
            Pinned::StickyPad => Some(BoardUse::Open(ToOpen::NewStickyNote(self.board(cx), None))),
            Pinned::SearchStrip | Pinned::HeldPlate | Pinned::Editor => None,
        }
    }

    /// Whether `ray` meets free cork, where a new task can hang.
    pub(crate) fn is_free(&self, ray: Ray) -> bool {
        self.on_board(ray, CORK)
            .is_some_and(|at| is_on_cork(at) && !self.papers().iter().any(|(area, _)| area.contains(at)))
    }

    /// Hangs up a new task, with the pin `tag` if there is one.
    pub(crate) fn new_task(&self, tag: Option<&TagId>, cx: &mut App) -> Option<ToOpen> {
        let (change, board) = (ChangeId::new(), self.board(cx));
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

    /// The project of the task or the name plate in the hand.
    pub(crate) fn carried_project(&self, office: &Office) -> Option<ProjectId> {
        match &self.hand.as_ref()?.held {
            Held::Task { task, .. } => office.task(*task)?.project(),
            Held::Plate(project) => Some(*project),
            Held::StickyNote(_) | Held::NewStickyNote | Held::Pin(_) => None,
        }
    }

    /// The sheet in the hand that can be thrown away.
    pub(crate) fn carried_sheet(&self) -> Option<Paper> {
        match &self.hand.as_ref()?.held {
            Held::Task { task, .. } => Some(Paper::Task(*task)),
            Held::StickyNote(note) => Some(Paper::StickyNote(*note)),
            Held::Plate(project) => Some(Paper::Project(*project)),
            Held::NewStickyNote | Held::Pin(_) => None,
        }
    }

    /// Takes what `ray`, which meets `pinned` first, points at into the hand.
    pub(crate) fn grab(&mut self, pinned: &Pinned, ray: Ray, cx: &App) {
        let taken = self.taken(pinned, ray, cx);
        self.take(taken, ray, cx);
    }

    /// Takes the name plate of `project`, listed where `ray` points, into the hand.
    pub(crate) fn grab_plate(&mut self, project: ProjectId, ray: Ray, cx: &App) {
        self.take(Some((Held::Plate(project), PLATE_SIZE * 0.5)), ray, cx);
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
            Pinned::Plate => Some((Held::Plate(self.board(cx).project()?), at - area()?.min)),
            Pinned::SearchStrip | Pinned::HeldPlate | Pinned::Editor => None,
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
            // The cards hang in rows.
            Held::Task { .. } | Held::Plate(_) => {}
            Held::StickyNote(note) => change(cx, |office| _ = office.move_sticky_note(note, spot)),
            Held::NewStickyNote => return Some(Dropped::Open(ToOpen::NewStickyNote(self.board(cx), Some(spot)))),
            Held::Pin(tag) => match self.paper_at(hand.at) {
                Some(Pinned::Plate) => {
                    if let Some(project) = self.board(cx).project() {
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
            (Held::Plate(project), CalendarPlace::Row(Board::Project(into))) if project != into => {
                let was_on_desk = self.board(cx) == Board::Project(project);
                clockwork::merges(project, into, cx);
                change(cx, |office| _ = office.merge(project, into, case));
                return Some(if was_on_desk { Dropped::BecamePartOf(into) } else { Dropped::Done });
            }
            (Held::Pin(tag), CalendarPlace::Row(Board::Project(project))) => tag_project(project, &tag, cx),
            (Held::Plate(_) | Held::Pin(_), CalendarPlace::Row(_)) => return None,
            (Held::StickyNote(_) | Held::NewStickyNote | Held::Plate(_) | Held::Pin(_), CalendarPlace::Day(_)) => {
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

/// Makes a project; returns its sheet and what to put on the desk.
pub(crate) fn new_project(cx: &mut App) -> (ToOpen, OnDesk) {
    let id = ChangeId::new();
    let mut made = None;
    keeper(cx).change(id, &mut |office| made = Some(office.add_project(unnamed_project())), cx);
    let project = made.expect("the keeper runs the change");
    (ToOpen::Project(project, id), OnDesk::Project(project))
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

/// Where a paper of `size` hangs at `spot`, all of it on the cork.
fn spot_area(spot: Spot, size: V2) -> Rect {
    let most = CORK_AREA.max - size;
    Rect::from_min_size(v2((spot.x() * BOARD_WIDTH).min(most.x), (spot.y() * BOARD_HEIGHT).min(most.y)), size)
}

/// Where a sticky note hangs that was not stuck anywhere by hand: where it covers as few others as possible.
pub(crate) fn sticky_spot(office: &Office, board: Board) -> Spot {
    const GAP: f32 = 0.02;
    let taken: Vec<Rect> = office.sticky_notes_on(board).map(|note| spot_area(note.spot(), STICKY_SIZE)).collect();
    let step = STICKY_SIZE + v2(GAP, GAP);
    let fits = |room: f32, step: f32| ((room + GAP) / step) as usize;
    let (columns, rows) = (fits(FREE_CORK.width(), step.x).max(1), fits(FREE_CORK.height(), step.y).max(1));
    let places = (0..rows * columns).map(|index| {
        let cell = v2((index % columns) as f32 * step.x, (index / columns) as f32 * step.y);
        Rect::from_min_size(FREE_CORK.min + cell, STICKY_SIZE)
    });
    let best = places.min_by_key(|place| taken.iter().filter(|other| other.intersects(*place)).count());
    spot(best.map_or(FREE_CORK.min, |place| place.min), STICKY_SIZE)
}

/// The pins of the supply: one of each tag, with its place and color.
fn supply(tags: &TagList) -> impl Iterator<Item = (V2, TagId, gpui::Rgba)> + '_ {
    let step = PIN_STEP.min(SUPPLY_WIDTH / tags.len().max(1) as f32);
    let first = SUPPLY - v2(tags.len().saturating_sub(1) as f32 * step, 0.0);
    let place = move |index: usize| first + v2(index as f32 * step, 0.0);
    tags.iter().enumerate().map(move |(index, def)| (place(index), def.id(), def.color.to_rgba()))
}
