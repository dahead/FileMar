//! The pinboard while it is hung ([`Hanging`]): a project's name plate, its tasks and sticky notes, the supply of pins
//! and what the user holds.

use super::hand::{Hand, Held};
use super::paper::{self, CARD_SIZE, Match, PLATE_SIZE, STICKY_SIZE, STRIP_SIZE};
use super::shapes::{self, CORK, Lie};
use super::{CORK_AREA, HeldSheet, Hung, Look, Pinned, spot_area, supply};
use crate::model::{Office, StickyNoteId, Task, TaskId};
use crate::papers::{Content, Papers, Sheets};
use crate::print::Print;
use crate::room::Thing;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::Rgba;
use gpui::space::glam::Affine3A;
use gpui::space::{Object, Sheet};
use std::rc::Rc;

/// The name plate, and the strip on the frame above the cork.
const PLATE: V2 = v2(0.06, 0.07);
const STRIP: V2 = v2(0.03, -0.077);
/// Where the tasks' cards hang.
const CARDS: Rect = Rect { min: v2(0.81, 0.245), max: v2(1.8, 1.085) };
/// The room between two cards that hang in full size.
const CARD_GAP: V2 = v2(0.08, 0.09);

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

/// Where the cards of `count` tasks hang so that they leave the places in `taken` free. The more there are, the
/// smaller they are.
fn card_places(count: usize, taken: &[Rect]) -> Vec<Rect> {
    /// Cards in full size hang in two columns; with more columns than the last number they are hardly readable, so they
    /// cover the sticky notes before that.
    const FEWEST: usize = 2;
    const MOST: usize = 5;
    let places = |columns: usize| {
        let scale = FEWEST as f32 / columns as f32;
        let (size, step) = (CARD_SIZE * scale, (CARD_SIZE + CARD_GAP) * scale);
        let rows = ((CARDS.height() + CARD_GAP.y * scale) / step.y) as usize;
        (0..rows * columns).map(move |index| {
            let cell = v2((index % columns) as f32 * step.x, (index / columns) as f32 * step.y);
            Rect::from_min_size(CARDS.min + cell, size)
        })
    };
    let is_free = |place: &Rect| !taken.iter().any(|other| other.intersects(*place));
    for columns in FEWEST..=MOST {
        let free: Vec<Rect> = places(columns).filter(is_free).take(count).collect();
        if free.len() == count {
            return free;
        }
    }
    (MOST..)
        .map(|columns| places(columns).take(count).collect::<Vec<_>>())
        .find(|all| all.len() == count)
        .unwrap_or_default()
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
        self.plate();
        self.cards();
        self.sticky_notes();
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

    fn plate(&mut self) {
        let project = self.look.board.project().and_then(|id| self.office.project(id));
        let found = project.is_some_and(|project| self.look.search.finds_project(project));
        let found = Match::of(&self.look.search, found);
        let area = Rect::from_min_size(PLATE, PLATE_SIZE);
        let height = self.hang(Pinned::Plate, paper::name_plate(project, &self.look.tags, found), area, found);
        self.pin(v2(area.center().x, area.top() + 0.011), height, paper::RED, PIN, Pinned::Plate);
    }

    /// The tasks still to be done first, by their day; those without one after them.
    fn cards(&mut self) {
        let held = self.look.hand.as_ref().and_then(|hand| hand.held.task());
        let mut tasks: Vec<&Task> =
            self.office.tasks().filter(|task| task.project() == self.look.board.project()).collect();
        tasks.sort_by_key(|task| {
            let day = task.schedule.day().or(task.due);
            (task.status().is_done(), day.is_none(), day)
        });
        let notes: Vec<Rect> = self.notes().map(|(_, area)| area).collect();
        let places = card_places(tasks.len(), &notes);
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
            Some(project) => paper::project_color(project, &self.look.tags),
            None => paper::frame_color(&task.tags, &self.look.tags),
        };
        (paper::task_card(task, color, size, self.look.today, found), found)
    }

    /// One pin for each tag, a red one without any.
    fn card_pins(&mut self, task: &Task, area: Rect, height: f32) {
        const STEP: f32 = 0.028;
        let mut colors: Vec<Rgba> = paper::tag_colors(&task.tags, &self.look.tags).collect();
        if colors.is_empty() {
            colors.push(paper::RED);
        }
        let scale = area.width() / CARD_SIZE.x;
        let first = area.center().x - (colors.len() - 1) as f32 * STEP * scale / 2.0;
        for (index, color) in colors.into_iter().enumerate() {
            let at = v2(first + index as f32 * STEP * scale, area.top() + 0.012 * scale);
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
            self.pin(v2(area.center().x, area.top() + 0.012), height, paper::RED, PIN, Pinned::StickyNote(id));
        }
    }

    /// One pin of each tag in a corner of the board.
    fn supply(&mut self) {
        /// The pin whose sheets are looked for stands out.
        const CHOSEN: f32 = 2.4;
        const USUAL: f32 = 1.5;
        let look = self.look;
        for (at, tag, color) in supply(&look.tags) {
            let scale = if look.search.pin() == Some(&tag) { CHOSEN } else { USUAL };
            self.pin(at, CORK, color, scale, Pinned::Pin(tag));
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
            Held::Plate(project) => {
                let print = paper::name_plate(self.office.project(*project), &self.look.tags, Match::Unasked);
                self.held_paper(Pinned::HeldPlate, print, PLATE_SIZE, hand);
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
