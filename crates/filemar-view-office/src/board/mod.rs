//! The pinboard ([`Pinboard`]) with the calendar or the board of a project ([`wall`]): the tasks' cards, sticky notes and
//! pins, what the user holds in their hand and what they look for. [`page`] lays out the calendar's sheets and
//! [`project`] a project's board, [`hook`] is where a card is hung, [`paper`] says what stands on the papers, [`shapes`] makes things in the room of them. The board is hung anew ([`Hung`]) only when
//! something on it changed.

mod hand;
mod hook;
mod page;
pub(crate) mod paper;
mod path;
mod project;
mod shapes;
mod stop;
mod wall;

use crate::changes::changed_files;
use crate::clockwork;
use crate::dates::today;
use crate::desk::{from_home, placement, seen_from};
use crate::keeper::keeper;
use crate::model::{
    Appointment, Board, CalendarSheet, ChangeId, ChangedFiles, ClockTime, Furnishing, Office, Page, Paging, ProjectId,
    Schedule, Search, Sheet as Paper, Spot, Status, StickyColor, StickyNoteId, TaskId, WorkingHours,
};
use crate::prefs::OfficePrefs;
use crate::print::Print;
use crate::room::{BOARD_HEIGHT, BOARD_WIDTH};
use crate::wording::unnamed_project;
use filemar_audio::sound::Sound;
use filemar_core::tags::{TagChange, TagList};
use filemar_fs::day::Day;
use filemar_fs::path::{ItemPath, PathCase};
use filemar_fs::tags::TagId;
use filemar_ui_base::color::{RgbExt, hex};
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::space::glam::{Affine3A, Vec3};
use gpui::space::{Object, Ray, Sheet};
use gpui::{App, Pixels, Size, px, size};
pub(crate) use hand::HandPlace;
use hand::{Hand, Held};
use hook::Hook;
use page::{CalendarPage, CardForm, Contents, PAGE_SIZE, WorkLineMove};
use paper::{DayLine, LOOSE_CARD, MINI_SIZE, Match, PATH_SIZE, STICKY_SIZE};
use path::PathStep;
use project::ProjectBoard;
pub(crate) use project::ProjectSheet;
use shapes::{CORK, Lie};
pub(crate) use shapes::{block, held_paper, linear, turned_mesh};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
pub(crate) use stop::BoardStop;
use wall::Wall;

/// The board's upper left corner to its lower right one.
const CORK_AREA: Rect = Rect { min: V2::ZERO, max: v2(BOARD_WIDTH, BOARD_HEIGHT) };
/// Where the calendar hangs, and the strip with the path on the frame above it.
const CALENDAR: V2 = v2(0.03, 0.0);
const PATH: V2 = v2(0.03, -0.077);
/// The supply of pins: the first one's place, and the width they share.
const SUPPLY: V2 = v2(1.99, 0.05);
const SUPPLY_WIDTH: f32 = 0.41;
const PIN_STEP: f32 = 0.063;
/// How close to a pin of the supply it is taken.
const PIN_REACH: f32 = 0.034;
/// The first of the small sheets on their hooks, and how far apart they are.
const MINIS: V2 = v2(1.975, 0.122);
const MINI_STEP: f32 = 0.108;
/// The free cork right of the calendar.
const FREE_CORK: Rect = Rect { min: v2(1.965, 0.275), max: v2(BOARD_WIDTH - 0.01, BOARD_HEIGHT - 0.01) };

/// How far from the wall things hang: the calendar, its cards, loose papers and those lifted by a search.
const CALENDAR_HEIGHT: f32 = CORK + 0.003;
const CARD_HEIGHT: f32 = CALENDAR_HEIGHT + 0.004;
const LOOSE_HEIGHT: f32 = CARD_HEIGHT + 0.004;
const LOOSE_STEP: f32 = 0.0012;
const LIFT: f32 = 0.025;
/// The board's wooden frame stands this far from the wall.
const FRAME_HEIGHT: f32 = 0.045;

/// Pixels of a paper's picture per meter.
const DENSITY: f32 = 2000.0;

const BLACK_PIN: gpui::Rgba = hex(0x17171A);

/// Something that hangs on the board or belongs to it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Pinned {
    Calendar,
    Task(TaskId),
    StickyNote(StickyNoteId),
    /// The small sheet for a sheet of the calendar.
    Mini(CalendarSheet),
    Path,
    /// A project's name plate, while it is in the hand; else it is printed on the calendar.
    Plate(ProjectId),
    /// A sheet of the project's board.
    Project(ProjectSheet),
    /// A pin of the supply.
    Pin(TagId),
    /// The red frame around the shown day.
    DateFrame,
    /// The stack of empty sticky notes on the desk.
    StickyPad,
    /// The sheet the user writes on.
    Editor,
}

/// What a click on the board does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum BoardUse {
    Show(Page),
    Turn(Paging),
    SwitchFreeDays,
    SwitchDayOff(Day),
    Open(ToOpen),
    ShowProject(ProjectId),
    /// Shows the files of a project on the computer, or one of them.
    ShowFiles(ProjectId, Option<ItemPath>),
    /// Makes a project and opens its sheet.
    NewProject,
    /// Looks for the sheets with this pin, or no longer.
    LookFor(TagId),
}

impl BoardUse {
    /// What is heard with it.
    pub(crate) fn sound(&self) -> Option<Sound> {
        match self {
            BoardUse::Show(_) | BoardUse::Turn(_) | BoardUse::SwitchFreeDays => Some(Sound::Paper),
            BoardUse::Open(_) | BoardUse::ShowProject(_) | BoardUse::NewProject => Some(Sound::Paper),
            BoardUse::SwitchDayOff(_) | BoardUse::ShowFiles(..) | BoardUse::LookFor(_) => None,
        }
    }

    /// Whether it uses a pin of the supply, which may be hit beside its head.
    pub(crate) fn is_pin(&self) -> bool {
        matches!(self, BoardUse::LookFor(_))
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
    /// The working time is to change.
    WorkLine(WorkLineMove),
}

/// A paper's picture.
pub(crate) struct Content {
    pub(crate) print: Print,
    /// The width of the paper in meters.
    pub(crate) width: f32,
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
    shown: Board,
    page: Page,
    search: Search,
    hand: Option<Hand>,
    prefs: Arc<OfficePrefs>,
    tags: TagList,
    today: Day,
    now: ClockTime,
    scale: f32,
    editor: Option<HeldSheet>,
    changed: Rc<ChangedFiles>,
}

/// The board as it hangs.
pub(crate) struct Hung {
    /// Another one for every time it was hung.
    pub(crate) revision: u64,
    /// Placed as the board hangs in a new office, but for the sheet the user writes on.
    pub(crate) parts: Vec<(Object, Pinned)>,
    pub(crate) contents: Vec<(Sheet, Rc<Content>)>,
    wall: Wall,
    /// The way to what hangs there.
    path: Vec<PathStep>,
    /// Where each paper beside the calendar's hangs on the board, the uppermost last.
    papers: Vec<(Rect, Pinned)>,
}

pub(crate) struct Pinboard {
    shown: Board,
    /// The calendar's page, also while a project's board hangs there.
    page: Page,
    search: Search,
    hand: Option<Hand>,
    prefs: Arc<OfficePrefs>,
    tags: TagList,
    /// The pictures of the papers, kept while they hang.
    sheets: HashMap<Pinned, Sheet>,
    hung: Option<(Look, Hung)>,
    revision: u64,
}

impl Default for Pinboard {
    fn default() -> Pinboard {
        Pinboard {
            shown: Board::Calendar,
            page: Page { sheet: CalendarSheet::default(), at: today() },
            search: Search::default(),
            hand: None,
            prefs: Arc::default(),
            tags: TagList::default(),
            sheets: HashMap::new(),
            hung: None,
            revision: 0,
        }
    }
}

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

    pub(crate) fn search_mut(&mut self) -> &mut Search {
        &mut self.search
    }

    pub(crate) fn show(&mut self, page: Page) {
        self.shown = Board::Calendar;
        self.page = page;
    }

    pub(crate) fn show_sheet(&mut self, sheet: CalendarSheet) {
        self.show(Page { sheet, ..self.page });
    }

    pub(crate) fn show_today(&mut self) {
        self.show(Page { at: today(), ..self.page });
    }

    pub(crate) fn show_project(&mut self, project: ProjectId) {
        self.shown = Board::Project(project);
    }

    /// The project whose board hangs there.
    pub(crate) fn shown_project(&self) -> Option<ProjectId> {
        self.shown.project()
    }

    /// The project that `ray` meets something of: its name plate below the calendar, or anything on its board.
    pub(crate) fn project_along(&self, ray: Ray) -> Option<ProjectId> {
        self.shown_project().or_else(|| {
            let (_, project) = self.hung()?.wall.plate_at(self.on_board(ray, CORK)?)?;
            Some(project)
        })
    }

    /// Turns the calendar's page, if the calendar hangs there.
    pub(crate) fn turn(&mut self, paging: Paging) {
        match self.shown {
            Board::Calendar => self.page = self.page.turned(paging, &self.prefs.hours, self.prefs.free_days),
            Board::Project(_) => {}
        }
    }

    /// Makes a project and shows its board; returns its sheet.
    pub(crate) fn new_project(&mut self, cx: &mut App) -> ToOpen {
        let id = ChangeId::new();
        let mut made = None;
        keeper(cx).change(id, &mut |office| made = Some(office.add_project(unnamed_project())), cx);
        let project = made.expect("the keeper runs the change");
        self.show_project(project);
        ToOpen::Project(project, id)
    }

    /// Lets go of the pictures and of what is in the hand.
    pub(crate) fn leave(&mut self) {
        self.hand = None;
        self.hung = None;
        self.sheets.clear();
    }

    /// Ends what the user is in the middle of on the board, the hand first; returns whether there was something.
    pub(crate) fn cancel(&mut self) -> bool {
        if self.hand.take().is_some() {
            return true;
        }
        if std::mem::take(&mut self.search).is_on() {
            return true;
        }
        std::mem::replace(&mut self.shown, Board::Calendar) != Board::Calendar
    }

    /// The board as it hangs now, on a screen with `scale` pixels per point, with the sheet the user writes on.
    pub(crate) fn hang(&mut self, scale: f32, editor: Option<HeldSheet>, cx: &App) -> &Hung {
        let keeper = keeper(cx);
        // A project that is gone has no board.
        if self.shown.project().is_some_and(|id| keeper.office(cx).project(id).is_none()) {
            self.shown = Board::Calendar;
        }
        let look = Look {
            version: keeper.version(cx),
            shown: self.shown,
            page: self.page,
            search: self.search.clone(),
            hand: self.hand.clone(),
            prefs: self.prefs.clone(),
            tags: self.tags.clone(),
            today: today(),
            now: ClockTime::shown_now(),
            scale,
            editor,
            changed: changed_files(cx),
        };
        if self.hung.as_ref().is_none_or(|(hung, _)| *hung != look) {
            self.revision += 1;
            let hung = Hanging::new(&look, keeper.office(cx), &mut self.sheets).finish(self.revision);
            self.hung = Some((look, hung));
        }
        let (_, hung) = self.hung.as_ref().expect("the board was just hung");
        hung
    }

    /// Moves what hangs on the board from where it hangs in a new office.
    fn way(&self) -> Affine3A {
        placement(Furnishing::Pinboard, &self.prefs.desk) * from_home(Furnishing::Pinboard)
    }

    /// The place on the board that `ray` meets `height` in front of the wall, also beside the board.
    fn on_board(&self, ray: Ray, height: f32) -> Option<V2> {
        shapes::on_board(seen_from(ray, self.way()), height)
    }

    /// The place in the room of `at` on the board, `height` in front of the wall.
    fn in_room(&self, at: V2, height: f32) -> Vec3 {
        self.way().transform_point3(shapes::in_room(at, height))
    }

    fn hung(&self) -> Option<&Hung> {
        self.hung.as_ref().map(|(_, hung)| hung)
    }

    /// What a click along `ray`, which meets `pinned` first, does.
    pub(crate) fn use_at(&self, pinned: &Pinned, ray: Ray) -> Option<BoardUse> {
        let at = self.on_board(ray, CORK)?;
        if let Some(tag) = self.supply_at(at) {
            return Some(BoardUse::LookFor(tag));
        }
        match pinned {
            Pinned::Calendar => self.hung()?.wall.use_at(at),
            Pinned::Project(ProjectSheet::Files) => {
                Some(BoardUse::ShowFiles(self.shown.project()?, self.hung()?.wall.file_at(at).cloned()))
            }
            Pinned::Path => {
                if !self.search.text().is_empty() {
                    return None;
                }
                let at = self.on_board(ray, FRAME_HEIGHT)? - PATH;
                let steps = &self.hung()?.path;
                let step = (0..steps.len()).find(|&index| paper::path_step(index, steps).contains(at))?;
                steps[step].page.map(BoardUse::Show)
            }
            _ => self.whole_use(pinned),
        }
    }

    /// What a click on the stack of sticky notes does.
    pub(crate) fn use_of_pad(&self) -> Option<BoardUse> {
        self.whole_use(&Pinned::StickyPad)
    }

    /// What a click on `pinned` does, wherever it is hit.
    fn whole_use(&self, pinned: &Pinned) -> Option<BoardUse> {
        match pinned {
            Pinned::Task(task) => Some(BoardUse::Open(ToOpen::Task(*task, ChangeId::new()))),
            Pinned::StickyNote(note) => Some(BoardUse::Open(ToOpen::StickyNote(*note))),
            Pinned::Mini(sheet) => Some(BoardUse::Show(Page { sheet: *sheet, ..self.page })),
            Pinned::Plate(project) => Some(BoardUse::ShowProject(*project)),
            Pinned::Project(sheet) => {
                let project = self.shown.project()?;
                match sheet {
                    ProjectSheet::About => Some(BoardUse::Open(ToOpen::Project(project, ChangeId::new()))),
                    ProjectSheet::Times => Some(BoardUse::Open(ToOpen::Times(project))),
                    ProjectSheet::Files => Some(BoardUse::ShowFiles(project, None)),
                    ProjectSheet::Head(_) => None,
                }
            }
            Pinned::Pin(tag) => Some(BoardUse::LookFor(tag.clone())),
            Pinned::DateFrame => Some(BoardUse::Show(Page { at: today(), ..self.page })),
            Pinned::StickyPad => Some(BoardUse::Open(ToOpen::NewStickyNote(self.shown, None))),
            Pinned::Calendar | Pinned::Path | Pinned::Editor => None,
        }
    }

    /// Where `ray` meets a place a new task can hang at.
    pub(crate) fn free_place(&self, ray: Ray) -> Option<V2> {
        let at = self.on_board(ray, CORK)?;
        let free = CORK_AREA.contains(at) && !self.hung()?.papers.iter().any(|(area, _)| area.contains(at));
        let hook = self.hung()?.wall.hook_at(at, None, at)?;
        // A click on a name plate leads to the project's board.
        (free && !matches!(hook, Hook::Plate(_))).then_some(at)
    }

    /// Hangs a new task at `at`.
    pub(crate) fn new_task(&self, at: V2, tag: Option<&TagId>, cx: &mut App) -> Option<ToOpen> {
        let hook = self.hung()?.wall.hook_at(at, None, at)?;
        let change = ChangeId::new();
        let mut made = None;
        keeper(cx).change(
            change,
            &mut |office| {
                made = hook.new_task(office);
                if let (Some(tag), Some(task)) = (tag, made.and_then(|id| office.task_mut(id))) {
                    task.tags = task.tags.changed(&TagChange::Add(tag.clone()));
                }
            },
            cx,
        );
        Some(ToOpen::Task(made?, change))
    }

    /// Hangs a new task on the shown day, or on the project's board.
    pub(crate) fn new_task_here(&self, cx: &mut App) -> Option<ToOpen> {
        let (id, mut made) = (ChangeId::new(), None);
        let hook = match self.shown {
            Board::Calendar => Hook::Schedule(Schedule::Planned(Appointment::new(self.page.at))),
            Board::Project(project) => Hook::Column(project, Status::None),
        };
        keeper(cx).change(id, &mut |office| made = hook.new_task(office), cx);
        Some(ToOpen::Task(made?, id))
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
            Held::Plate { project, .. } => Some(*project),
            Held::StickyNote(_) | Held::NewStickyNote | Held::Pin(_) | Held::DateFrame | Held::WorkLine(_) => None,
        }
    }

    /// The sheet in the hand that can be thrown away.
    pub(crate) fn carried_sheet(&self) -> Option<Paper> {
        match &self.hand.as_ref()?.held {
            Held::Task { task, .. } => Some(Paper::Task(*task)),
            Held::StickyNote(note) => Some(Paper::StickyNote(*note)),
            Held::Plate { project, .. } => Some(Paper::Project(*project)),
            Held::NewStickyNote | Held::Pin(_) | Held::DateFrame | Held::WorkLine(_) => None,
        }
    }

    /// Takes what `ray`, which meets `pinned` first, points at into the hand; returns whether it can be taken.
    pub(crate) fn grab(&mut self, pinned: &Pinned, ray: Ray, cx: &App) -> bool {
        self.hand = self.taken(pinned, ray);
        if let Some(sound) = self.hand.as_ref().and_then(|hand| hand.held.taken_sound()) {
            clockwork::play(sound, cx);
        }
        self.hand.is_some()
    }

    fn taken(&self, pinned: &Pinned, ray: Ray) -> Option<Hand> {
        let (at, before) = (self.on_board(ray, CORK)?, self.on_board(ray, HandPlace::Board.height())?);
        let hand = |held: Held, grip: V2| Some(Hand { held, grip, at, before, place: HandPlace::Board, tilt: 0.0 });
        if let Some(tag) = self.supply_at(at) {
            return hand(Held::Pin(tag), V2::ZERO);
        }
        let hung = self.hung()?;
        let area = || hung.papers.iter().rev().find(|(_, paper)| paper == pinned).map(|&(area, _)| area);
        match pinned {
            Pinned::Task(task) => {
                let area = area()?;
                hand(Held::Task { task: *task, size: area.size() }, at - area.min)
            }
            Pinned::StickyNote(note) => hand(Held::StickyNote(*note), at - area()?.min),
            Pinned::StickyPad => hand(Held::NewStickyNote, STICKY_SIZE * 0.5),
            Pinned::Pin(tag) => hand(Held::Pin(tag.clone()), V2::ZERO),
            Pinned::DateFrame => hand(Held::DateFrame, V2::ZERO),
            Pinned::Calendar => {
                let on_page = at - CALENDAR;
                let page = hung.wall.calendar()?;
                if let Some(line) = page.work_line_at(on_page) {
                    return hand(Held::WorkLine(line), V2::ZERO);
                }
                // Its bars alone would be too thin to be met.
                if page.date_frame.is_some_and(|frame| frame.contains(on_page)) {
                    return hand(Held::DateFrame, V2::ZERO);
                }
                if let Some((area, project)) = hung.wall.plate_at(at) {
                    return hand(Held::Plate { project, size: area.size() }, at - area.min);
                }
                let card = page.cards.iter().find(|card| card.area.contains(on_page))?;
                hand(Held::Task { task: card.task, size: LOOSE_CARD }, LOOSE_CARD * 0.5)
            }
            Pinned::Mini(_) | Pinned::Path | Pinned::Plate(_) | Pinned::Project(_) | Pinned::Editor => None,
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

    /// Lets go of what is in the hand, where it is. What cannot hang there goes back to where it was.
    pub(crate) fn let_go(&mut self, case: PathCase, cx: &mut App) -> Option<Dropped> {
        let hand = self.hand.take()?;
        if let Some(sound) = hand.held.let_go_sound() {
            clockwork::play(sound, cx);
        }
        let (at, corner) = (hand.at, hand.corner());
        match hand.held {
            Held::Task { task, .. } => {
                let before = keeper(cx).office(cx).task(task)?.schedule.appointment();
                let hook = self.hung()?.wall.hook_at(at, before, corner)?;
                change(cx, |office| hook.hang(office, task, &self.prefs.hours));
            }
            Held::StickyNote(note) => {
                if CORK_AREA.contains(at) {
                    change(cx, |office| _ = office.move_sticky_note(note, spot(corner, STICKY_SIZE)));
                }
            }
            Held::NewStickyNote => {
                let there = CORK_AREA.contains(at);
                return there
                    .then(|| Dropped::Open(ToOpen::NewStickyNote(self.shown, Some(spot(corner, STICKY_SIZE)))));
            }
            Held::Plate { project, .. } => {
                let (_, into) = self.hung()?.wall.plate_at(at)?;
                clockwork::merges(project, into, cx);
                // A plate let go over itself stays where it was.
                change(cx, |office| _ = office.merge(project, into, case));
            }
            Held::Pin(tag) => {
                if let Some(project) = self.hung()?.wall.project_at(at).filter(|_| self.task_at(at).is_none()) {
                    change(cx, |office| {
                        if let Some(project) = office.project_mut(project) {
                            project.tags = project.tags.changed(&TagChange::Add(tag.clone()));
                        }
                    });
                    return Some(Dropped::Done);
                }
                let Some(task) = self.task_at(at) else {
                    return self.new_task(at, Some(&tag), cx).map(Dropped::Open);
                };
                change(cx, |office| {
                    if let Some(task) = office.task_mut(task) {
                        task.tags = task.tags.changed(&TagChange::Add(tag.clone()));
                    }
                });
            }
            Held::DateFrame => self.page.at = self.hung()?.wall.calendar()?.field_at(at - CALENDAR)?.day,
            Held::WorkLine(line) => {
                let moved = WorkLineMove { line, minutes: line.axis.minutes_at(at.y - CALENDAR.y) };
                return Some(Dropped::WorkLine(moved));
            }
        }
        Some(Dropped::Done)
    }

    /// Where in the room the middle of a task's card or a sticky note is.
    pub(crate) fn place_of(&self, pinned: &Pinned) -> Option<Vec3> {
        let hung = self.hung()?;
        let paper = hung.papers.iter().find(|(_, paper)| paper == pinned).map(|&(area, _)| area);
        let printed = || {
            let card = hung.wall.calendar()?.cards.iter().find(|card| *pinned == Pinned::Task(card.task))?;
            Some(card.area.translate(CALENDAR))
        };
        Some(self.in_room(paper.or_else(printed)?.center(), CARD_HEIGHT))
    }

    /// The task whose card hangs at `at`.
    fn task_at(&self, at: V2) -> Option<TaskId> {
        let hung = self.hung()?;
        let paper = hung.papers.iter().rev().find(|(area, _)| area.contains(at));
        match paper {
            Some((_, Pinned::Task(task))) => Some(*task),
            Some(_) => None,
            None => {
                let mut cards = hung.wall.calendar()?.cards.iter();
                cards.find(|card| card.area.contains(at - CALENDAR)).map(|card| card.task)
            }
        }
    }

    /// What opens the first task, sticky note or project that is looked for, for the keyboard.
    pub(crate) fn first_found(&self, cx: &App) -> Option<BoardUse> {
        if !self.search.is_on() {
            return None;
        }
        let office = keeper(cx).office(cx);
        let task = office.tasks().find(|task| self.search.finds_task(office, task));
        let note = || office.sticky_notes().find(|note| self.search.finds_note(note));
        let task = task.map(|task| BoardUse::Open(ToOpen::Task(task.id(), ChangeId::new())));
        let project = || office.projects_by_rank().into_iter().find(|project| self.search.finds_project(project));
        task.or_else(|| note().map(|note| BoardUse::Open(ToOpen::StickyNote(note.id()))))
            .or_else(|| project().map(|project| BoardUse::ShowProject(project.id())))
    }
}

fn change(cx: &mut App, mut f: impl FnMut(&mut Office)) {
    keeper(cx).change(ChangeId::new(), &mut f, cx);
}

/// The spot of a paper of `size` with its upper left corner at `corner`, moved so that all of it is on the cork.
fn spot(corner: V2, size: V2) -> Spot {
    let most = CORK_AREA.max - size;
    Spot::new(corner.x.clamp(0.0, most.x) / BOARD_WIDTH, corner.y.clamp(0.0, most.y) / BOARD_HEIGHT)
}

fn spot_area(spot: Spot, size: V2) -> Rect {
    Rect::from_min_size(v2(spot.x() * BOARD_WIDTH, spot.y() * BOARD_HEIGHT), size)
}

/// A spot on the free cork of `board` where a paper of `size` covers as few others as possible.
fn free_spot(office: &Office, board: Board, size: V2) -> Spot {
    const GAP: f32 = 0.012;
    let cork = match board {
        Board::Calendar => FREE_CORK,
        Board::Project(_) => project::FREE_CORK,
    };
    let loose = office.tasks().filter(|_| board == Board::Calendar);
    let loose = loose.filter_map(|task| Some(spot_area(task.schedule.spot()?, LOOSE_CARD)));
    let notes = office.sticky_notes_on(board).map(|note| spot_area(note.spot(), STICKY_SIZE));
    let taken: Vec<Rect> = loose.chain(notes).collect();
    let step = size + v2(GAP, GAP);
    let fits = |room: f32, step: f32| ((room + GAP) / step) as usize;
    let (columns, rows) = (fits(cork.width(), step.x).max(1), fits(cork.height(), step.y).max(1));
    let places = (0..rows * columns).map(|index| {
        let corner = cork.min + v2((index % columns) as f32 * step.x, (index / columns) as f32 * step.y);
        Rect::from_min_size(corner, size)
    });
    let best = places.min_by_key(|place| taken.iter().filter(|other| other.intersects(*place)).count());
    spot(best.map_or(cork.min, |place| place.min), size)
}

/// Where a task without a day hangs that was not hung anywhere by hand.
pub(crate) fn loose_spot(office: &Office) -> Spot {
    free_spot(office, Board::Calendar, LOOSE_CARD)
}

/// Where a sticky note hangs that was not stuck anywhere by hand.
pub(crate) fn sticky_spot(office: &Office, board: Board) -> Spot {
    free_spot(office, board, STICKY_SIZE)
}

/// The pins of the supply: one of each tag, with its place and color.
fn supply(tags: &TagList) -> impl Iterator<Item = (V2, TagId, gpui::Rgba)> + '_ {
    let step = PIN_STEP.min(SUPPLY_WIDTH / tags.len().max(1) as f32);
    tags.iter()
        .enumerate()
        .map(move |(index, def)| (SUPPLY + v2(index as f32 * step, 0.0), def.id(), def.color.to_rgba()))
}

/// The board while it is hung.
struct Hanging<'a> {
    look: &'a Look,
    office: &'a Office,
    sheets: &'a mut HashMap<Pinned, Sheet>,
    parts: Vec<(Object, Pinned)>,
    contents: Vec<(Sheet, Rc<Content>)>,
    papers: Vec<(Rect, Pinned)>,
    wall: Wall,
    path: Vec<PathStep>,
}

/// How a paper hangs.
struct Hang {
    area: Rect,
    height: f32,
    tilt: f32,
    lie: Lie,
}

impl Hang {
    fn flat(area: Rect, height: f32) -> Hang {
        Hang { area, height, tilt: 0.0, lie: Lie::Flat }
    }
}

impl<'a> Hanging<'a> {
    fn new(look: &'a Look, office: &'a Office, sheets: &'a mut HashMap<Pinned, Sheet>) -> Hanging<'a> {
        let held = look.hand.as_ref().and_then(|hand| match hand.held {
            Held::Task { task, .. } => Some(task),
            _ => None,
        });
        // A moved end of the working time is seen on the page at once.
        let mut hours = look.prefs.hours.clone();
        if let Some(Hand { held: Held::WorkLine(line), at, .. }) = look.hand {
            WorkLineMove { line, minutes: line.axis.minutes_at(at.y - CALENDAR.y) }.apply(&mut hours);
        }
        let contents = Contents {
            office,
            hours: &hours,
            free_days: look.prefs.free_days,
            tags: &look.tags,
            search: &look.search,
            today: look.today,
            now: look.now,
            changed: &look.changed,
            held,
        };
        let project = look.shown.project().and_then(|id| office.project(id));
        let (wall, path) = match project {
            Some(project) => (
                Wall::Project(ProjectBoard::of(project, &contents)),
                path::to_project(project, look.page, &look.prefs.hours),
            ),
            None => {
                (Wall::Calendar(CalendarPage::of(look.page, &contents)), path::to_page(look.page, &look.prefs.hours))
            }
        };
        Hanging { look, office, sheets, parts: Vec::new(), contents: Vec::new(), papers: Vec::new(), wall, path }
    }

    fn finish(mut self, revision: u64) -> Hung {
        let height = self.wall();
        self.sticky_notes(height);
        self.supply_and_minis();
        self.hand();
        if let Some(HeldSheet { sheet, size, placement }) = self.look.editor {
            self.parts.push((shapes::held_paper(sheet, size, placement), Pinned::Editor));
        }
        let Hanging { sheets, parts, contents, papers, wall, path, .. } = self;
        sheets.retain(|_, sheet| contents.iter().any(|(hung, _)| hung.id() == sheet.id()));
        Hung { revision, parts, contents, wall, path, papers }
    }

    /// Hangs a paper with `print` on it.
    fn paper(&mut self, pinned: Pinned, print: Print, hang: Hang) {
        let area = hang.area.size();
        let wanted = area * (DENSITY / self.look.scale);
        let wanted: Size<Pixels> = size(px(wanted.x), px(wanted.y));
        let kept = self.sheets.get(&pinned).copied().filter(|sheet| sheet.size() == wanted);
        let Some(sheet) = kept.or_else(|| Sheet::new(wanted).ok()) else { return };
        self.sheets.insert(pinned.clone(), sheet);
        self.contents.push((sheet, Rc::new(Content { print, width: area.x })));
        self.parts.push((shapes::paper(sheet, hang.area, hang.height, hang.tilt, hang.lie), pinned));
    }

    fn pin(&mut self, at: V2, height: f32, color: gpui::Rgba, scale: f32, pinned: Pinned) {
        self.parts.push((shapes::pin(at, height, color, scale), pinned));
    }

    /// Hangs up the calendar or the project's board, and the strip with the path to it; returns how far from the wall
    /// the next paper hangs.
    fn wall(&mut self) -> f32 {
        let height = match self.wall.clone() {
            Wall::Calendar(page) => {
                self.date_frame(&page);
                self.calendar(page);
                self.loose_cards()
            }
            Wall::Project(board) => self.project(board),
        };
        let print = paper::path_strip(&self.path, &self.look.search);
        self.paper(Pinned::Path, print, Hang::flat(Rect::from_min_size(PATH, PATH_SIZE), FRAME_HEIGHT));
        height
    }

    fn project(&mut self, board: ProjectBoard) -> f32 {
        const PIN: f32 = 1.4;
        for (sheet, area, print) in board.sheets {
            let pinned = Pinned::Project(sheet);
            let lie = match sheet {
                ProjectSheet::About | ProjectSheet::Files | ProjectSheet::Times => Lie::Curled,
                ProjectSheet::Head(_) => Lie::Flat,
            };
            self.papers.push((area, pinned.clone()));
            self.paper(pinned.clone(), print, Hang { lie, ..Hang::flat(area, CALENDAR_HEIGHT) });
            self.pin(v2(area.center().x, area.top() + 0.008), CALENDAR_HEIGHT, BLACK_PIN, PIN, pinned);
        }
        let mut height = CARD_HEIGHT;
        for (task, area) in board.cards {
            self.card(task, area, height, 0.0, DayLine::Told);
            height += LOOSE_STEP / 4.0;
        }
        height + LOOSE_STEP
    }

    fn calendar(&mut self, page: CalendarPage) {
        const PIN: f32 = 1.6;
        let CalendarPage { print, cards, .. } = page;
        self.paper(Pinned::Calendar, print, Hang::flat(Rect::from_min_size(CALENDAR, PAGE_SIZE), CALENDAR_HEIGHT));
        for x in [0.02, PAGE_SIZE.x - 0.02] {
            self.pin(CALENDAR + v2(x, 0.018), CALENDAR_HEIGHT, BLACK_PIN, PIN, Pinned::Calendar);
        }
        for place in cards.into_iter().filter(|place| place.form == CardForm::Paper) {
            self.card(place.task, place.area.translate(CALENDAR), CARD_HEIGHT, 0.0, DayLine::Left);
        }
    }

    /// Hangs the card of a task with its pins, and lifts it where it is looked for.
    fn card(&mut self, id: TaskId, area: Rect, height: f32, tilt: f32, day: DayLine) {
        const PIN: f32 = 1.2;
        const FIRST: V2 = v2(0.013, 0.012);
        const STEP: f32 = 0.014;
        let Some(task) = self.office.task(id) else { return };
        let found = Match::of(&self.look.search, self.look.search.finds_task(self.office, task));
        let height = height + if found == Match::Found { LIFT } else { 0.0 };
        let tags = self.office.colors_of(task);
        let colors: Vec<_> = paper::tag_colors(tags, &self.look.tags).collect();
        let frame = paper::frame_color(tags, &self.look.tags);
        let print = paper::task_card(task, frame, colors.len(), area.size(), day, found);
        let pinned = Pinned::Task(id);
        self.papers.push((area, pinned.clone()));
        self.paper(pinned.clone(), print, Hang { area, height, tilt, lie: Lie::Curled });
        let pins = if colors.is_empty() { vec![frame] } else { colors };
        for (index, color) in pins.into_iter().enumerate() {
            let at = v2(area.right() - FIRST.x - index as f32 * STEP, area.top() + FIRST.y);
            self.pin(at, height, color, PIN, pinned.clone());
        }
    }

    /// The tasks loose on the cork beside the calendar.
    fn loose_cards(&mut self) -> f32 {
        let held = self.look.hand.as_ref().map(|hand| &hand.held);
        let is_held = |id: TaskId| matches!(held, Some(Held::Task { task, .. }) if *task == id);
        let loose = self.office.tasks().filter(|task| !is_held(task.id()));
        let loose: Vec<(TaskId, Spot)> = loose.filter_map(|task| Some((task.id(), task.schedule.spot()?))).collect();
        let mut height = LOOSE_HEIGHT;
        for (task, spot) in loose {
            self.card(task, spot_area(spot, LOOSE_CARD), height, 0.0, DayLine::Told);
            height += LOOSE_STEP;
        }
        height
    }

    /// The sticky notes of the board, the lowest `height` from the wall.
    fn sticky_notes(&mut self, height: f32) {
        let office = self.office;
        let held = self.look.hand.as_ref().map(|hand| &hand.held);
        let is_held = |id: StickyNoteId| matches!(held, Some(Held::StickyNote(note)) if *note == id);
        let mut height = height;
        for note in office.sticky_notes_on(self.look.shown).filter(|note| !is_held(note.id())) {
            let area = spot_area(note.spot(), STICKY_SIZE);
            let found = Match::of(&self.look.search, self.look.search.finds_note(note));
            let lift = if found == Match::Found { LIFT } else { 0.0 };
            let pinned = Pinned::StickyNote(note.id());
            self.papers.push((area, pinned.clone()));
            let hang = Hang { area, height: height + lift, tilt: 0.0, lie: Lie::Curled };
            self.paper(pinned, paper::sticky_note(note, found), hang);
            height += LOOSE_STEP;
        }
    }

    fn supply_and_minis(&mut self) {
        const PIN: f32 = 1.7;
        /// The pin whose sheets are looked for stands out.
        const CHOSEN: f32 = 2.6;
        const HOOK: f32 = 0.9;
        let look = self.look;
        for (at, tag, color) in supply(&look.tags) {
            let scale = if look.search.pin() == Some(&tag) { CHOSEN } else { PIN };
            self.pin(at, CORK, color, scale, Pinned::Pin(tag));
        }
        let shown_sheet = self.wall.calendar().map(|_| look.page.sheet);
        for (index, sheet) in CalendarSheet::ALL.into_iter().enumerate() {
            let area = Rect::from_min_size(MINIS + v2(index as f32 * MINI_STEP, 0.0), MINI_SIZE);
            let hang = Hang { lie: Lie::Curled, ..Hang::flat(area, CARD_HEIGHT) };
            self.paper(Pinned::Mini(sheet), paper::mini_sheet(sheet, shown_sheet), hang);
            let at = v2(area.center().x, area.top() + 0.009);
            self.pin(at, CARD_HEIGHT, BLACK_PIN, HOOK, Pinned::Mini(sheet));
        }
    }

    /// The red frame around the shown day, or where the hand holds it.
    fn date_frame(&mut self, page: &CalendarPage) {
        const BAR: f32 = 0.004;
        const DEPTH: f32 = 0.005;
        let Some(area) = page.date_frame else { return };
        let area = match &self.look.hand {
            Some(Hand { held: Held::DateFrame, before, .. }) => Rect::from_center_size(*before, area.size()),
            _ => area.translate(CALENDAR),
        };
        let height = CALENDAR_HEIGHT + DEPTH / 2.0;
        let (middle, half) = (area.center(), area.size() * 0.5);
        let bars = [
            (v2(middle.x, area.top()), v2(area.width() + BAR, BAR)),
            (v2(middle.x, area.bottom()), v2(area.width() + BAR, BAR)),
            (middle - v2(half.x, 0.0), v2(BAR, area.height())),
            (middle + v2(half.x, 0.0), v2(BAR, area.height())),
        ];
        for (at, size) in bars {
            let bar = shapes::block(shapes::in_room(at, height), Vec3::new(size.x, size.y, DEPTH), paper::RED, 0.4);
            self.parts.push((bar, Pinned::DateFrame));
        }
    }

    /// What the user holds, in front of all that hangs.
    fn hand(&mut self) {
        const PIN: f32 = 2.4;
        let Some(hand) = &self.look.hand else { return };
        let (corner, height) = (hand.before - hand.grip, hand.place.height());
        match &hand.held {
            Held::Task { task, size } => {
                let area = Rect::from_min_size(corner, *size);
                self.card(*task, area, height, hand.tilt, DayLine::Told);
                // It hangs nowhere.
                self.papers.pop();
            }
            Held::StickyNote(id) => {
                let Some(note) = self.office.sticky_notes().find(|note| note.id() == *id) else { return };
                let print = paper::sticky_note(note, Match::Unasked);
                self.held_note(Pinned::StickyNote(*id), print, corner, hand);
            }
            Held::NewStickyNote => {
                let mut print = Print::default();
                print.fill(Rect::from_min_size(V2::ZERO, STICKY_SIZE), paper::sticky_paper(StickyColor::default()));
                self.held_note(Pinned::StickyPad, print, corner, hand);
            }
            Held::Plate { project, size } => {
                let Some(project) = self.office.project(*project) else { return };
                let mut print = Print::default();
                paper::name_plate(&mut print, Rect::from_min_size(V2::ZERO, *size), project, &self.look.tags, true);
                let hang = Hang { tilt: hand.tilt, ..Hang::flat(Rect::from_min_size(corner, *size), height) };
                self.paper(Pinned::Plate(project.id()), print, hang);
            }
            Held::Pin(tag) => {
                let color = self.look.tags.color_of(tag).to_rgba();
                self.pin(hand.before, height, color, PIN, Pinned::Pin(tag.clone()));
            }
            // Both are drawn where they belong.
            Held::DateFrame | Held::WorkLine(_) => {}
        }
    }

    fn held_note(&mut self, pinned: Pinned, print: Print, corner: V2, hand: &Hand) {
        let area = Rect::from_min_size(corner, STICKY_SIZE);
        self.paper(pinned, print, Hang { area, height: hand.place.height(), tilt: hand.tilt, lie: Lie::Curled });
    }
}
