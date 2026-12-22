//! The board of one project ([`ProjectBoard`]): what the project is about, its files and the time worked on it at the
//! sides, and between them its tasks in one column for each status. Places are in meters from the board's upper left
//! corner.

use super::hook::Hook;
use super::page::Contents;
use super::paper::{
    FINE_LINE, INK, LINE, PALE_INK, PAPER, RED, SOFT_INK, WARM_PAPER, file_mark, star, status_mark, tag_colors,
};
use crate::dates::short_day;
use crate::model::{Presence, Project, ProjectFile, ProjectId, Status, Task, TaskId};
use crate::print::{Ink, Passage, Print, Side};
use crate::wording::{length_text, status_name};
use filemar_fs::path::ItemPath;
use filemar_i18n::{t, tn};
use filemar_ui_base::geom::{Rect, V2, v2};

const ABOUT: Rect = Rect { min: v2(0.03, 0.035), max: v2(0.46, 0.395) };
const FILES: Rect = Rect { min: v2(0.03, 0.425), max: v2(0.46, 0.79) };
const TIMES: Rect = Rect { min: v2(1.985, 0.29), max: v2(2.395, 0.61) };

/// The columns: where the first one starts, their width, and the heads above them.
const COLUMNS: V2 = v2(0.485, 0.035);
const COLUMN: f32 = 0.2465;
const HEAD: V2 = v2(COLUMN - 0.012, 0.056);
/// Where the cards of a column start, how far apart they are, and the room all of a column share.
const CARDS_TOP: f32 = 0.112;
const CARD: V2 = v2(COLUMN - 0.026, 0.096);
const CARD_STEP: f32 = 0.108;
const CARDS_ROOM: f32 = 0.95;

const MARGIN: f32 = 0.02;

/// A sheet that belongs to a project's board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ProjectSheet {
    /// Name, notes, status and due date.
    About,
    Files,
    Times,
    /// The head of a column.
    Head(Status),
}

/// A project's board, laid out.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ProjectBoard {
    pub(super) project: ProjectId,
    pub(super) sheets: Vec<(ProjectSheet, Rect, Print)>,
    /// The tasks' cards from top to bottom, column by column.
    pub(super) cards: Vec<(TaskId, Rect)>,
    columns: Vec<(Rect, Status)>,
    /// The rows of the sheet with the files.
    files: Vec<(Rect, ItemPath)>,
}

impl ProjectBoard {
    pub(super) fn of(project: &Project, contents: &Contents<'_>) -> ProjectBoard {
        let rows = project.files.iter().take(shown_files(project)).enumerate();
        let mut board = ProjectBoard {
            project: project.id(),
            sheets: Vec::new(),
            cards: Vec::new(),
            columns: Vec::new(),
            files: rows.map(|(index, file)| (file_area(index).translate(FILES.min), file.path().clone())).collect(),
        };
        board.sheets.push((ProjectSheet::About, ABOUT, about(project, contents)));
        board.sheets.push((ProjectSheet::Files, FILES, files(project)));
        board.sheets.push((ProjectSheet::Times, TIMES, times(project)));
        for (index, status) in Status::ALL.into_iter().enumerate() {
            board.column(index, status, contents);
        }
        board
    }

    fn column(&mut self, index: usize, status: Status, contents: &Contents<'_>) {
        let corner = COLUMNS + v2(index as f32 * COLUMN, 0.0);
        let tasks = contents.office.tasks_of(self.project).filter(|task| task.status().is_like(status));
        let mut tasks: Vec<&Task> = tasks.filter(|task| Some(task.id()) != contents.held).collect();
        // Those without a day come last.
        tasks.sort_by_key(|task| (task.schedule.day().is_none(), task.schedule.day()));
        self.sheets.push((ProjectSheet::Head(status), Rect::from_min_size(corner, HEAD), head(status, tasks.len())));
        let step = CARD_STEP.min(CARDS_ROOM / tasks.len().max(1) as f32);
        self.cards.extend(tasks.iter().enumerate().map(|(row, task)| {
            let at = v2(corner.x + (HEAD.x - CARD.x) / 2.0, CARDS_TOP + row as f32 * step);
            (task.id(), Rect::from_min_size(at, CARD))
        }));
        let bottom = CARDS_TOP + CARDS_ROOM;
        self.columns.push((Rect::from_min_max(corner, v2(corner.x + COLUMN, bottom)), status));
    }

    /// What hanging a task at `at` says about it.
    pub(super) fn hook_at(&self, at: V2) -> Option<Hook> {
        let (_, status) = self.columns.iter().find(|(area, _)| area.contains(at))?;
        Some(Hook::Column(self.project, *status))
    }

    /// The file named at `at`.
    pub(super) fn file_at(&self, at: V2) -> Option<&ItemPath> {
        self.files.iter().find(|(area, _)| area.contains(at)).map(|(_, file)| file)
    }

    /// Whether `at` is on the sheet that tells what the project is about.
    pub(super) fn is_about(&self, at: V2) -> bool {
        ABOUT.contains(at)
    }
}

fn sheet(area: Rect, paper: gpui::Rgba) -> Print {
    let mut print = Print::default();
    print.fill(Rect::from_min_size(V2::ZERO, area.size()), paper);
    print
}

fn head(status: Status, tasks: usize) -> Print {
    const MARK: f32 = 0.0085;
    let mut print = Print::default();
    print.fill(Rect::from_min_size(V2::ZERO, HEAD), WARM_PAPER);
    let base = HEAD.y / 2.0 + 0.008;
    status_mark(&mut print, status, v2(0.022, HEAD.y / 2.0), MARK, INK);
    let left = if status == Status::None { 0.014 } else { 0.042 };
    print.words(status_name(status), v2(left, base), Side::Start, Ink::strong(0.0225, INK), HEAD.x - left - 0.04);
    if tasks > 0 {
        let at = v2(HEAD.x - 0.012, base);
        print.words(tasks.to_string(), at, Side::End, Ink::strong(0.021, SOFT_INK), 0.04);
    }
    print
}

fn about(project: &Project, contents: &Contents<'_>) -> Print {
    const STRIP: f32 = 0.012;
    const ROW: f32 = 0.032;
    const NOTES: usize = 5;
    const NAMES: f32 = 0.12;
    let mut print = sheet(ABOUT, PAPER);
    let size = ABOUT.size();
    let colors: Vec<_> = tag_colors(&project.tags, contents.tags).collect();
    let width = size.x / colors.len().max(1) as f32;
    for (index, color) in colors.into_iter().enumerate() {
        print.fill(Rect::from_min_size(v2(index as f32 * width, 0.0), v2(width, STRIP)), color);
    }
    if project.favorite {
        star(&mut print, v2(size.x - 0.032, 0.05), 0.014, RED);
    }
    let name = Ink::written(0.05, INK);
    print.words(project.name.to_string(), v2(MARGIN, 0.064), Side::Start, name, size.x - 2.0 * MARGIN - 0.03);
    print.line(v2(MARGIN, 0.08), v2(size.x - MARGIN, 0.08), 0.0015, LINE);

    let mut rows = vec![(t("office.status"), status_name(project.status).to_owned(), INK)];
    if let Some(due) = project.due {
        let late = due <= contents.today && !project.status.is_done();
        rows.push((t("office.due"), short_day(due), if late { RED } else { INK }));
    }
    rows.push((t("office.time_worked"), length_text(project.times.total()), INK));
    let facts = size.y - 0.012 - rows.len() as f32 * ROW;
    let notes = project.notes.iter().take(NOTES).map(|note| Passage {
        text: format!("– {note}"),
        ink: Ink::printed(0.0195, SOFT_INK),
        lines: 2,
        struck: false,
        gap: 0.004,
    });
    print.flow(Rect::from_min_max(v2(MARGIN, 0.088), v2(size.x - MARGIN, facts - 0.012)), notes.collect());
    print.line(v2(MARGIN, facts - 0.004), v2(size.x - MARGIN, facts - 0.004), 0.0012, FINE_LINE);
    for (index, (name, value, color)) in rows.into_iter().enumerate() {
        let base = facts + (index as f32 + 0.72) * ROW;
        print.words(name, v2(MARGIN, base), Side::Start, Ink::printed(0.019, SOFT_INK), NAMES);
        let at = v2(MARGIN + NAMES, base);
        print.words(value, at, Side::Start, Ink::strong(0.0205, color), size.x - 2.0 * MARGIN - NAMES);
    }
    print
}

/// How many files are named on the sheet: where not all fit, the last row says how many are left.
fn shown_files(project: &Project) -> usize {
    const ROWS: usize = 8;
    let count = project.files.iter().len();
    if count > ROWS { ROWS - 1 } else { count }
}

/// Where the row of a file is on the sheet.
fn file_area(index: usize) -> Rect {
    const ROW: f32 = 0.034;
    const FIRST: f32 = 0.062;
    Rect::from_min_size(v2(0.0, FIRST + index as f32 * ROW), v2(FILES.max.x - FILES.min.x, ROW))
}

fn files(project: &Project) -> Print {
    const BASE: f32 = 0.0238;
    let mut print = sheet(FILES, WARM_PAPER);
    let size = FILES.size();
    let title = Ink::written(0.036, INK);
    print.words(t("office.files"), v2(MARGIN, 0.04), Side::Start, title, size.x - 2.0 * MARGIN);
    let count = project.files.iter().len();
    if count == 0 {
        let at = v2(MARGIN, file_area(0).top() + BASE);
        print.words(t("office.no_files"), at, Side::Start, Ink::printed(0.019, SOFT_INK), size.x - 2.0 * MARGIN);
    }
    let shown = shown_files(project);
    for (index, file) in project.files.iter().take(shown).enumerate() {
        file_row(&mut print, file, file_area(index).top(), size.x);
    }
    if shown < count {
        let at = v2(MARGIN, file_area(shown).top() + BASE);
        let more = tn!("office.more_tasks", count - shown);
        print.words(more, at, Side::Start, Ink::strong(0.0185, RED), size.x - 2.0 * MARGIN);
    }
    print
}

fn file_row(print: &mut Print, file: &ProjectFile, top: f32, width: f32) {
    const NAME: f32 = 0.05;
    const GONE: f32 = 0.08;
    let base = top + 0.0235;
    let (ink, room) = match file.presence() {
        Presence::Present => (INK, width - NAME - MARGIN),
        Presence::Missing => (PALE_INK, width - NAME - MARGIN - GONE),
    };
    file_mark(print, file.kind(), v2(0.032, top + 0.017), ink);
    let name = file.path().name().map_or_else(|| file.path().to_string(), |name| name.into_owned());
    print.words(name, v2(NAME, base), Side::Start, Ink::printed(0.0195, ink), room);
    match file.presence() {
        Presence::Present => {}
        Presence::Missing => {
            let at = v2(width - MARGIN, base);
            print.words(t("office.file_missing"), at, Side::End, Ink::printed(0.017, ink), GONE);
        }
    }
}

fn times(project: &Project) -> Print {
    const ROW: f32 = 0.036;
    const FIRST: f32 = 0.09;
    const ENTRIES: usize = 5;
    let mut print = sheet(TIMES, PAPER);
    let size = TIMES.size();
    print.words(t("office.time_worked"), v2(MARGIN, 0.045), Side::Start, Ink::written(0.036, INK), size.x * 0.55);
    let total = length_text(project.times.total());
    print.words(total, v2(size.x - MARGIN, 0.045), Side::End, Ink::written(0.036, RED), size.x * 0.4);
    print.line(v2(MARGIN, 0.06), v2(size.x - MARGIN, 0.06), 0.0015, LINE);
    let mut entries: Vec<_> = project.times.iter().collect();
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.day()));
    for (index, entry) in entries.into_iter().take(ENTRIES).enumerate() {
        let base = FIRST + index as f32 * ROW;
        let ink = Ink::printed(0.0205, INK);
        print.words(short_day(entry.day()), v2(MARGIN, base), Side::Start, ink, size.x / 2.0);
        let worked = length_text(entry.worked().duration());
        print.words(worked, v2(size.x - MARGIN, base), Side::End, ink, size.x / 2.0);
    }
    let at = v2(MARGIN, size.y - 0.02);
    print.words(t("office.add_time"), at, Side::Start, Ink::printed(0.0185, SOFT_INK), size.x - 2.0 * MARGIN);
    print
}

/// The free cork of a project's board, below the time sheet.
pub(super) const FREE_CORK: Rect = Rect { min: v2(1.985, 0.64), max: v2(2.4, 1.09) };
