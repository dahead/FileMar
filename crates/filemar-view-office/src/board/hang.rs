//! The pinboard while it is hung ([`Hanging`]): the project's card, its tasks and sticky notes, the number of its
//! files, the supply of pins and what the user holds.

use super::hand::{Hand, Held};
use super::paper::{self, FILE_TAG_SIZE, Match, PROJECT_CARD_SIZE, STICKY_SIZE, STRIP_SIZE, TASK_SIZE};
use super::shapes::{self, CORK, Lie};
use super::{CORK_AREA, GRID, GRID_STEP, HeldSheet, Hung, Look, PROJECT_CARD, Pinned, spot_area, supply};
use crate::badge::{Badge, project_color};
use crate::model::{Board, Office, Project, StickyNoteId, Task, TaskId};
use crate::papers::{Content, Papers, Sheets};
use crate::print::Print;
use crate::room::Thing;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::Rgba;
use gpui::space::glam::Affine3A;
use gpui::space::{Object, Sheet};
use std::rc::Rc;

/// The strip on the frame above the cork, and the tag with the number of files at the lower right.
const STRIP: V2 = v2(0.03, -0.077);
const FILE_TAG: V2 = v2(1.43, 1.022);
/// The tasks' sheets hang down to and right to here.
const TASKS_END: V2 = v2(1.8, 1.0);

/// How far from the wall things hang, and how much further each one that may cover another.
const PAPER_HEIGHT: f32 = CORK + 0.003;
const STEP: f32 = 0.0008;
/// Papers looked for stand out this far.
const LIFT: f32 = 0.025;
/// The board's wooden frame stands this far from the wall.
const FRAME_HEIGHT: f32 = 0.045;

/// Pixels of a paper's picture per meter.
const DENSITY: f32 = 2400.0;

const PIN: f32 = 1.2;
/// How far below the upper edge of a paper its pin is.
const PIN_BELOW: f32 = 0.012;

/// Where the sheets of `count` tasks hang: over the whole board, but not where the project's card and the sticky `notes`
/// hang. Where there is no room for all of them, they get smaller.
fn task_places(count: usize, notes: &[Rect]) -> Vec<Rect> {
    /// How much smaller they get at once, and from which size on they are hardly readable: then they rather hang over
    /// the notes.
    const SMALLER: f32 = 0.9;
    const READABLE: f32 = 0.4;
    let places = |scale: f32| {
        let (size, step) = (TASK_SIZE * scale, GRID_STEP * scale);
        let room = TASKS_END - GRID - size;
        let fits = |room: f32, step: f32| (room / step + 1.0) as usize;
        let (columns, rows) = (fits(room.x, step.x), fits(room.y, step.y));
        let cells = (0..rows).flat_map(move |row| (0..columns).map(move |column| v2(column as f32, row as f32)));
        cells
            .map(move |cell| Rect::from_min_size(GRID + v2(cell.x * step.x, cell.y * step.y), size))
            .filter(|place| !place.intersects(PROJECT_CARD))
    };
    let mut scale = 1.0;
    loop {
        let is_free = |place: &Rect| scale < READABLE || !notes.iter().any(|note| note.intersects(*place));
        let free: Vec<Rect> = places(scale).filter(is_free).take(count).collect();
        if free.len() == count {
            return free;
        }
        scale *= SMALLER;
    }
}

/// How a paper hangs.
struct Hang {
    area: Rect,
    height: f32,
    tilt: f32,
    lie: Lie,
}

pub(super) struct Hanging<'a> {
    look: &'a Look,
    office: &'a Office,
    sheets: &'a mut Sheets<Pinned>,
    hung: Hung,
    height: f32,
}

impl<'a> Hanging<'a> {
    pub(super) fn new(look: &'a Look, office: &'a Office, sheets: &'a mut Sheets<Pinned>) -> Hanging<'a> {
        let hung = Hung { shown: Papers::default(), papers: Vec::new() };
        Hanging { look, office, sheets, hung, height: PAPER_HEIGHT }
    }

    pub(super) fn finish(mut self, revision: u64) -> Hung {
        self.project_card();
        self.tasks();
        self.sticky_notes();
        self.file_tag();
        self.supply();
        if !self.look.search.text().is_empty() {
            let hang = self.flat(Rect::from_min_size(STRIP, STRIP_SIZE), FRAME_HEIGHT);
            self.paper(Pinned::SearchStrip, paper::search_strip(&self.look.search), hang);
        }
        self.hand();
        // The user holds what they write on before their eyes, not on the board.
        if let Some(HeldSheet { sheet, size, placement }) = self.look.editor {
            let part = (shapes::held_paper(sheet, size, placement), Thing::Pinned(Pinned::Editor));
            self.hung.shown.parts.push(part);
        }
        self.hung.shown.revision = revision;
        self.sheets.keep(&self.hung.shown.contents);
        self.hung
    }

    fn flat(&self, area: Rect, height: f32) -> Hang {
        Hang { area, height, tilt: 0.0, lie: Lie::Flat }
    }

    fn show(&mut self, object: Object, pinned: Pinned) {
        let way: Affine3A = self.look.way;
        self.hung.shown.parts.push((object.moved(way), Thing::Pinned(pinned)));
    }

    /// Hangs a paper with `print` on it.
    fn paper(&mut self, pinned: Pinned, print: Print, hang: Hang) {
        let area = hang.area.size();
        let Some(sheet): Option<Sheet> = self.sheets.of(pinned.clone(), area, DENSITY, self.look.scale) else { return };
        self.hung.shown.contents.push((sheet, Rc::new(Content { print, width: area.x })));
        self.show(shapes::paper(sheet, hang.area, hang.height, hang.tilt, hang.lie), pinned);
    }

    fn pin(&mut self, at: V2, height: f32, color: Rgba, scale: f32, pinned: Pinned) {
        self.show(shapes::pin(at, height, color, scale), pinned);
    }

    /// Hangs `print` where nothing hangs before it, lifted if it is looked for.
    fn hang(&mut self, pinned: Pinned, print: Print, area: Rect, found: Match) -> f32 {
        let height = self.height + if found == Match::Found { LIFT } else { 0.0 };
        self.height += STEP;
        self.hung.papers.push((area, pinned.clone()));
        self.paper(pinned, print, Hang { area, height, tilt: 0.0, lie: Lie::Curled });
        height
    }

    fn project_card(&mut self) {
        let project = self.look.board.project().and_then(|id| self.office.project(id));
        let found = project.is_some_and(|project| self.look.search.finds_project(project));
        let found = Match::of(&self.look.search, found);
        let print = self.card_of(project, found);
        let height = self.hang(Pinned::ProjectCard, print, PROJECT_CARD, found);
        let at = v2(PROJECT_CARD.center().x, PROJECT_CARD.top() + PIN_BELOW);
        self.pin(at, height, paper::RED, PIN, Pinned::ProjectCard);
    }

    /// The card of `project`, or of what belongs to none.
    fn card_of(&self, project: Option<&Project>, found: Match) -> Print {
        let board = project.map_or(Board::General, |project| Board::Project(project.id()));
        let badge = Badge::of(project, &self.look.tags);
        paper::project_card(badge, project, self.office.tally(board), self.look.today, found)
    }

    /// Without a project there are no files.
    fn file_tag(&mut self) {
        /// Where its pin is, right of what stands on it.
        const PIN_AT: f32 = 0.22;
        let Some(project) = self.look.board.project().and_then(|id| self.office.project(id)) else { return };
        let print = paper::file_tag(project, project_color(project, &self.look.tags));
        let area = Rect::from_min_size(FILE_TAG, FILE_TAG_SIZE);
        let height = self.hang(Pinned::FileTag, print, area, Match::Unasked);
        self.pin(area.min + v2(PIN_AT, PIN_BELOW), height, paper::RED, PIN, Pinned::FileTag);
    }

    /// The tasks still to be done first, by their day; those without one after them.
    fn tasks(&mut self) {
        let held = self.look.hand.as_ref().and_then(|hand| hand.held.task());
        let mut tasks: Vec<&Task> =
            self.office.tasks().filter(|task| task.project() == self.look.board.project()).collect();
        tasks.sort_by_key(|task| {
            let day = task.schedule.day().or(task.due);
            (task.status().is_done(), day.is_none(), day)
        });
        let notes: Vec<Rect> = self.notes().map(|(_, area)| area).collect();
        let places = task_places(tasks.len(), &notes);
        for (task, area) in tasks.into_iter().zip(places).filter(|(task, _)| Some(task.id()) != held) {
            self.card(task, area);
        }
    }

    fn card(&mut self, task: &Task, area: Rect) {
        let (print, found) = self.card_print(task, area.size());
        let height = self.hang(Pinned::Task(task.id()), print, area, found);
        self.card_pins(task, area, height);
    }

    fn card_print(&self, task: &Task, size: V2) -> (Print, Match) {
        let found = Match::of(&self.look.search, self.look.search.finds_task(self.office, task));
        let color = match task.project().and_then(|id| self.office.project(id)) {
            Some(project) => project_color(project, &self.look.tags),
            None => paper::frame_color(&task.tags, &self.look.tags),
        };
        (paper::task_sheet(task, color, size, self.look.today, found), found)
    }

    /// One pin for each tag, a red one without any.
    fn card_pins(&mut self, task: &Task, area: Rect, height: f32) {
        const STEP: f32 = 0.028;
        let mut colors: Vec<Rgba> = paper::tag_colors(&task.tags, &self.look.tags).collect();
        if colors.is_empty() {
            colors.push(paper::RED);
        }
        let scale = area.width() / TASK_SIZE.x;
        let first = area.center().x - (colors.len() - 1) as f32 * STEP * scale / 2.0;
        for (index, color) in colors.into_iter().enumerate() {
            let at = v2(first + index as f32 * STEP * scale, area.top() + PIN_BELOW * scale);
            self.pin(at, height, color, PIN * scale.sqrt(), Pinned::Task(task.id()));
        }
    }

    /// The board's sticky notes with their places, without the one in the hand, the topmost last.
    fn notes(&self) -> impl Iterator<Item = (StickyNoteId, Rect)> + use<'a> {
        let held = self.look.hand.as_ref().and_then(|hand| hand.held.sticky_note());
        let notes = self.office.sticky_notes_on(self.look.board).filter(move |note| Some(note.id()) != held);
        notes.map(|note| (note.id(), spot_area(note.spot(), STICKY_SIZE)))
    }

    fn sticky_notes(&mut self) {
        for (id, area) in self.notes() {
            let Some(note) = self.office.sticky_note(id) else { continue };
            let found = Match::of(&self.look.search, self.look.search.finds_note(note));
            let height = self.hang(Pinned::StickyNote(id), paper::sticky_note(note, found), area, found);
            self.pin(v2(area.center().x, area.top() + PIN_BELOW), height, paper::RED, PIN, Pinned::StickyNote(id));
        }
    }

    /// One pin of each tag in a corner of the board.
    fn supply(&mut self) {
        const SCALE: f32 = 1.5;
        let look = self.look;
        for (at, tag, color) in supply(&look.tags) {
            self.pin(at, CORK, color, SCALE, Pinned::Pin(tag));
        }
    }

    /// What the user holds, in front of all that hangs.
    fn hand(&mut self) {
        const HELD_PIN: f32 = 2.4;
        let Some(hand) = &self.look.hand else { return };
        let corner = hand.before - hand.grip;
        match &hand.held {
            Held::Task { task, size } => self.held_card(*task, Rect::from_min_size(corner, *size), hand),
            Held::StickyNote(id) => {
                let Some(note) = self.office.sticky_note(*id) else { return };
                let print = paper::sticky_note(note, Match::Unasked);
                self.held_paper(Pinned::StickyNote(*id), print, STICKY_SIZE, hand);
            }
            Held::NewStickyNote => {
                self.held_paper(Pinned::StickyPad, paper::blank_note(Default::default()), STICKY_SIZE, hand);
            }
            Held::ProjectCard(project) => {
                let print = self.card_of(self.office.project(*project), Match::Unasked);
                self.held_paper(Pinned::HeldProjectCard, print, PROJECT_CARD_SIZE, hand);
            }
            Held::Pin(tag) => {
                let color = paper::tag_color(tag, &self.look.tags);
                self.pin(hand.before, hand.place.height(), color, HELD_PIN, Pinned::Pin(tag.clone()));
            }
        }
    }

    fn held_card(&mut self, id: TaskId, area: Rect, hand: &Hand) {
        let Some(task) = self.office.task(id) else { return };
        let (print, _) = self.card_print(task, area.size());
        self.held_paper(Pinned::Task(id), print, area.size(), hand);
        self.card_pins(task, area, hand.place.height());
    }

    fn held_paper(&mut self, pinned: Pinned, print: Print, size: V2, hand: &Hand) {
        let area = Rect::from_min_size(hand.before - hand.grip, size);
        self.paper(pinned, print, Hang { area, height: hand.place.height(), tilt: hand.tilt, lie: Lie::Curled });
    }
}

/// Whether `at` is on the cork, where things can hang.
pub(super) fn is_on_cork(at: V2) -> bool {
    CORK_AREA.contains(at)
}
