//! What the projects have to do with some days ([`AgendaEntry`]), as the calendar lists it.

use super::changes::ChangedFiles;
use super::office::Office;
use super::project::Project;
use super::sticky_note::Board;
use super::task::Task;
use filemar_fs::day::DayRange;

/// What one project, or all that belongs to none, has on some days.
#[derive(Clone, Debug)]
pub struct AgendaEntry<'a> {
    /// `None` for what belongs to no project.
    pub project: Option<&'a Project>,
    /// How many of its files were last changed then.
    pub changed: usize,
    /// Its tasks planned or due then.
    pub tasks: Vec<&'a Task>,
    /// Whether the project itself has to be done then.
    pub is_due: bool,
}

impl AgendaEntry<'_> {
    pub fn board(&self) -> Board {
        self.project.map_or(Board::General, |project| Board::Project(project.id()))
    }

    fn is_empty(&self) -> bool {
        self.changed == 0 && self.tasks.is_empty() && !self.is_due
    }
}

/// Whether `task` is planned for one of `days` or due then.
fn falls_on(task: &Task, days: DayRange) -> bool {
    task.schedule.day().into_iter().chain(task.due.filter(|_| !task.status().is_done())).any(|day| days.contains(day))
}

impl Office {
    /// All that has something on `days`, the projects by rank and then what belongs to none.
    pub fn agenda<'a>(&'a self, days: DayRange, changed: &ChangedFiles) -> Vec<AgendaEntry<'a>> {
        let of_project = |project: &'a Project| AgendaEntry {
            project: Some(project),
            changed: changed.of(project.id(), days),
            tasks: self.tasks_of(project.id()).filter(|task| falls_on(task, days)).collect(),
            is_due: project.due.is_some_and(|due| days.contains(due)) && !project.status.is_done(),
        };
        let general = AgendaEntry {
            project: None,
            changed: 0,
            tasks: self.tasks().filter(|task| task.project().is_none() && falls_on(task, days)).collect(),
            is_due: false,
        };
        let projects = self.projects_by_rank().into_iter().map(of_project);
        projects.chain([general]).filter(|entry| !entry.is_empty()).collect()
    }

    /// The projects still to be done that no date leads to, by rank.
    pub fn undated_projects(&self) -> Vec<&Project> {
        let is_dated = |task: &Task| !task.status().is_done() && (task.schedule.day().is_some() || task.due.is_some());
        let mut projects = self.projects_by_rank();
        projects.retain(|project| {
            project.due.is_none() && !project.status.is_done() && !self.tasks_of(project.id()).any(is_dated)
        });
        projects
    }

    /// Whether anything hangs on `board`.
    pub fn is_board_used(&self, board: Board) -> bool {
        self.sticky_notes_on(board).next().is_some() || self.tasks().any(|task| task.project() == board.project())
    }
}
