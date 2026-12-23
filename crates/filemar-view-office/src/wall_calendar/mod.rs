//! The calendar on the wall ([`WallCalendar`]): three months, on which the user chooses days, and above them the
//! projects that have something then and those without a date. A click on one puts it on the desk. [`sheet`] says what
//! is printed on it.

mod sheet;

use crate::board::{block, placed_paper};
use crate::changes::changed_files;
use crate::dates::today;
use crate::desk::seen_from;
use crate::keeper::keeper;
use crate::model::{Board, ChangedFiles, Furnishing, Office, Paging, Period, ProjectId, Search, Spread, WorkingHours};
use crate::papers::{Content, Papers, Sheets};
use crate::room::Thing;
use filemar_audio::sound::Sound;
use filemar_core::tags::TagList;
use filemar_fs::day::Day;
use filemar_ui_base::color::hex;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::App;
use gpui::space::Ray;
use gpui::space::glam::{Affine3A, Vec3};
use sheet::{CalendarSheet, Contents, SIZE};
use std::rc::Rc;

/// How far from the wall the uppermost sheet is.
const FRONT: f32 = 0.0115;
/// Pixels of the calendar's picture per meter.
const DENSITY: f32 = 2600.0;

/// What a click on a place of the calendar does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CalendarUse {
    Choose(Period),
    /// Puts what belongs to the board on the desk.
    PutOnDesk(Board),
    NewProject,
    /// Takes the day off, or makes it a day of work again.
    SwitchDayOff(Day),
    /// Shows the projects there was no room for.
    ShowMore,
}

/// A place of the calendar something can be let go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CalendarPlace {
    Day(Day),
    /// The row of a project, or of what belongs to none.
    Row(Board),
}

impl CalendarUse {
    /// What is heard with it.
    pub(crate) fn sound(self) -> Option<Sound> {
        match self {
            CalendarUse::Choose(_) | CalendarUse::PutOnDesk(_) => Some(Sound::Paper),
            CalendarUse::NewProject | CalendarUse::ShowMore => Some(Sound::Paper),
            CalendarUse::SwitchDayOff(_) => None,
        }
    }

    /// The project it is about.
    pub(crate) fn project(self) -> Option<ProjectId> {
        match self {
            CalendarUse::PutOnDesk(board) => board.project(),
            CalendarUse::Choose(_) | CalendarUse::NewProject => None,
            CalendarUse::SwitchDayOff(_) | CalendarUse::ShowMore => None,
        }
    }

    fn place(self) -> Option<CalendarPlace> {
        match self {
            CalendarUse::Choose(Period::Day(day)) => Some(CalendarPlace::Day(day)),
            CalendarUse::PutOnDesk(board) => Some(CalendarPlace::Row(board)),
            CalendarUse::Choose(Period::Week(_) | Period::Month(_)) => None,
            CalendarUse::NewProject | CalendarUse::SwitchDayOff(_) | CalendarUse::ShowMore => None,
        }
    }

    /// Whether the keyboard goes there; the days are chosen with keys of their own.
    fn is_stop(self) -> bool {
        match self {
            CalendarUse::PutOnDesk(_) | CalendarUse::NewProject => true,
            CalendarUse::SwitchDayOff(_) | CalendarUse::ShowMore => true,
            CalendarUse::Choose(_) => false,
        }
    }
}

/// All the look of the calendar depends on.
#[derive(Clone, Debug, PartialEq)]
struct Look {
    /// The office's version.
    version: u64,
    chosen: Period,
    spread: Spread,
    skipped: usize,
    board: Board,
    search: Search,
    hours: WorkingHours,
    tags: TagList,
    today: Day,
    scale: f32,
    changed: Rc<ChangedFiles>,
    placement: Affine3A,
}

pub(crate) struct WallCalendar {
    chosen: Period,
    spread: Spread,
    /// How many of the listed projects are left out before the first one shown.
    skipped: usize,
    sheets: Sheets<()>,
    hung: Option<(Look, CalendarSheet, Papers)>,
    revision: u64,
}

impl Default for WallCalendar {
    fn default() -> WallCalendar {
        let today = today();
        WallCalendar {
            chosen: Period::Day(today),
            spread: Spread::around(today),
            skipped: 0,
            sheets: Sheets::default(),
            hung: None,
            revision: 0,
        }
    }
}

/// What the calendar shows is chosen by.
pub(crate) struct Surroundings<'a> {
    /// What is on the desk.
    pub(crate) board: Board,
    pub(crate) search: &'a Search,
    pub(crate) hours: &'a WorkingHours,
    pub(crate) tags: &'a TagList,
}

impl WallCalendar {
    /// The day chosen last.
    pub(crate) fn day(&self) -> Day {
        self.chosen.day()
    }

    /// Chooses `period`; returns what belongs on the desk then: the only project that has something on a day.
    pub(crate) fn choose(&mut self, period: Period, hours: &WorkingHours, cx: &App) -> Option<Board> {
        self.chosen = period;
        self.skipped = 0;
        if !self.spread.shows(period.day()) {
            self.spread = Spread::around(period.day());
        }
        match period {
            Period::Day(_) => match keeper(cx).office(cx).agenda(period.days(hours), &changed_files(cx)).as_slice() {
                [only] => Some(only.board()),
                _ => None,
            },
            Period::Week(_) | Period::Month(_) => None,
        }
    }

    pub(crate) fn show_today(&mut self) {
        *self =
            WallCalendar { sheets: std::mem::take(&mut self.sheets), revision: self.revision, ..Default::default() };
    }

    pub(crate) fn turn(&mut self, paging: Paging) {
        self.spread = self.spread.turned(paging);
    }

    pub(crate) fn show_more(&mut self) {
        let shown = self.hung.as_ref().map_or(0, |(_, sheet, _)| sheet.rows_shown);
        let all = self.hung.as_ref().map_or(0, |(_, sheet, _)| sheet.rows);
        self.skipped = if self.skipped + shown < all { self.skipped + shown } else { 0 };
    }

    /// The calendar as it hangs now at `placement`, on a screen with `scale` pixels per point.
    pub(crate) fn hang(&mut self, around: Surroundings<'_>, placement: Affine3A, scale: f32, cx: &App) -> &Papers {
        let keeper = keeper(cx);
        let look = Look {
            version: keeper.version(cx),
            chosen: self.chosen,
            spread: self.spread,
            skipped: self.skipped,
            board: around.board,
            search: around.search.clone(),
            hours: around.hours.clone(),
            tags: around.tags.clone(),
            today: today(),
            scale,
            changed: changed_files(cx),
            placement,
        };
        if self.hung.as_ref().is_none_or(|(hung, ..)| *hung != look) {
            // Another project was chosen, wherever that was: the list begins anew, so that it is to be seen.
            if self.hung.as_ref().is_some_and(|(hung, ..)| hung.board != look.board) {
                self.skipped = 0;
            }
            let look = Look { skipped: self.skipped, ..look };
            let (sheet, papers) = self.print(&look, keeper.office(cx));
            self.hung = Some((look, sheet, papers));
        }
        let (_, _, papers) = self.hung.as_ref().expect("the calendar was just hung");
        papers
    }

    fn print(&mut self, look: &Look, office: &Office) -> (CalendarSheet, Papers) {
        /// The sheets below the uppermost one.
        const BLOCK: Vec3 = Vec3::new(SIZE.x, SIZE.y, 0.008);
        const PAPER_EDGE: gpui::Rgba = hex(0xE4E4E2);
        const ROUGHNESS: f32 = 0.95;
        self.revision += 1;
        let sheet = CalendarSheet::of(&Contents { look, office });
        let mut papers = Papers { revision: self.revision, ..Papers::default() };
        let thing = Thing::Standing(Furnishing::WallCalendar);
        let below = block(Vec3::Z * (FRONT - 0.0008 - BLOCK.z / 2.0), BLOCK, PAPER_EDGE, ROUGHNESS);
        papers.parts.push((below.moved(look.placement), thing.clone()));
        if let Some(picture) = self.sheets.of((), SIZE, DENSITY, look.scale) {
            let front = look.placement * Affine3A::from_translation(Vec3::Z * FRONT);
            papers.parts.push((placed_paper(picture, SIZE, front), thing));
            papers.contents.push((picture, Rc::new(Content { print: sheet.print.clone(), width: SIZE.x })));
        }
        (sheet, papers)
    }

    /// The place on the sheet that `ray` meets, also beside it.
    fn on_sheet(&self, ray: Ray) -> Option<V2> {
        let (look, ..) = self.hung.as_ref()?;
        let ray = seen_from(ray, look.placement);
        let far = (FRONT - ray.origin.z) / ray.direction.z;
        let at = ray.origin + ray.direction * far;
        (far > 0.0 && far.is_finite()).then(|| v2(at.x + SIZE.x / 2.0, SIZE.y / 2.0 - at.y))
    }

    /// What a click along `ray` does.
    pub(crate) fn use_along(&self, ray: Ray) -> Option<CalendarUse> {
        let at = self.on_sheet(ray)?;
        let (_, sheet, _) = self.hung.as_ref()?;
        sheet.use_at(at)
    }

    /// Where something is let go along `ray`.
    pub(crate) fn place_along(&self, ray: Ray) -> Option<CalendarPlace> {
        self.use_along(ray)?.place()
    }

    /// The places the keyboard goes to.
    pub(crate) fn stops(&self) -> Vec<CalendarUse> {
        let uses = self.hung.iter().flat_map(|(_, sheet, _)| sheet.uses());
        uses.filter(|calendar_use| calendar_use.is_stop()).collect()
    }

    /// The corners in the room of the place that does `calendar_use`.
    pub(crate) fn corners(&self, calendar_use: CalendarUse) -> Option<[Vec3; 4]> {
        let (look, sheet, _) = self.hung.as_ref()?;
        let Rect { min, max } = sheet.area_of(calendar_use)?;
        let in_room =
            |at: V2| look.placement.transform_point3(Vec3::new(at.x - SIZE.x / 2.0, SIZE.y / 2.0 - at.y, FRONT));
        Some([min, v2(max.x, min.y), max, v2(min.x, max.y)].map(in_room))
    }
}
