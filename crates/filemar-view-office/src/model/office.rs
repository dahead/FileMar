//! `Office`: all projects, tasks and sticky notes, and what holds between them: a task or note only ever names a
//! project there is.

use super::note::Note;
use super::project::{Project, ProjectId};
use super::schedule::Schedule;
use super::spot::Spot;
use super::status::Status;
use super::sticky_note::{Board, StickyColor, StickyNote, StickyNoteId};
use super::task::{Task, TaskId};
use super::title::Title;
use super::working_hours::WorkingHours;
use filemar_core::tags::ItemTags;
use filemar_fs::day::Day;
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Office {
    /// In the order they were made.
    projects: Vec<Project>,
    /// In the order they were made.
    tasks: Vec<Task>,
    /// The topmost last.
    sticky_notes: Vec<StickyNote>,
}

/// The office has no project with the id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoSuchProject(pub ProjectId);

impl fmt::Display for NoSuchProject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "there is no project {}", self.0)
    }
}

impl std::error::Error for NoSuchProject {}

/// Something that hangs in the office and can be thrown away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sheet {
    Task(TaskId),
    StickyNote(StickyNoteId),
    Project(ProjectId),
}

/// What lies in the waste basket, with all it takes to bring it back.
#[derive(Clone, Debug, PartialEq)]
pub enum Discarded {
    Task(Box<Task>),
    StickyNote(StickyNote),
    Project {
        project: Box<Project>,
        /// Its tasks, which stay in the office without a project.
        tasks: Vec<TaskId>,
        /// The notes on its board, which went with it.
        sticky_notes: Vec<StickyNote>,
    },
}

/// What has to be done by a day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Due<'a> {
    Project(&'a Project),
    Task(&'a Task),
}

impl Office {
    pub fn projects(&self) -> &[Project] {
        &self.projects
    }

    pub fn project(&self, id: ProjectId) -> Option<&Project> {
        self.projects.iter().find(|p| p.id() == id)
    }

    pub fn project_mut(&mut self, id: ProjectId) -> Option<&mut Project> {
        self.projects.iter_mut().find(|p| p.id() == id)
    }

    pub fn add_project(&mut self, name: Title) -> ProjectId {
        let project = Project::new(name);
        let id = project.id();
        self.projects.push(project);
        id
    }

    pub fn tasks(&self) -> &[Task] {
        &self.tasks
    }

    pub fn task(&self, id: TaskId) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id() == id)
    }

    pub fn task_mut(&mut self, id: TaskId) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id() == id)
    }

    /// Hangs up a blank sheet.
    pub fn add_task(&mut self, schedule: Schedule) -> TaskId {
        let task = Task::new(schedule);
        let id = task.id();
        self.tasks.push(task);
        id
    }

    /// Moves a task to a project, or out of its project for `None`.
    pub fn assign(&mut self, task: TaskId, project: Option<ProjectId>) -> Result<(), NoSuchProject> {
        if let Some(id) = project
            && self.project(id).is_none()
        {
            return Err(NoSuchProject(id));
        }
        if let Some(task) = self.task_mut(task) {
            task.set_project(project);
        }
        Ok(())
    }

    /// Gives a task a status. A recurring one that gets done is hung up again for the next time; returns that sheet.
    pub fn set_task_status(&mut self, task: TaskId, status: Status, hours: &WorkingHours) -> Option<TaskId> {
        let next = self.task_mut(task)?.set_status(status, hours)?;
        let id = next.id();
        self.tasks.push(next);
        Some(id)
    }

    /// The tasks planned for `day` as they hang there: the ones to do before the done ones, among them the ones
    /// without a time first, the others by time.
    pub fn tasks_on(&self, day: Day) -> Vec<&Task> {
        let mut tasks: Vec<(&Task, _)> = self
            .tasks
            .iter()
            .filter_map(|t| Some((t, t.schedule.appointment().filter(|a| a.day() == day)?.slot)))
            .collect();
        tasks.sort_by_key(|(task, slot)| (task.status().is_done(), slot.map(|s| s.start())));
        tasks.into_iter().map(|(task, _)| task).collect()
    }

    /// The tasks of a project, in the order they were made.
    pub fn tasks_of(&self, project: ProjectId) -> impl Iterator<Item = &Task> {
        self.tasks.iter().filter(move |t| t.project() == Some(project))
    }

    /// What is not done yet and has to be by `day`, the projects first.
    pub fn due_on(&self, day: Day) -> impl Iterator<Item = Due<'_>> {
        let projects = self.projects.iter().filter(move |p| p.is_due_on(day)).map(Due::Project);
        projects.chain(self.tasks.iter().filter(move |t| t.is_due_on(day)).map(Due::Task))
    }

    /// The tags that color a task's sheet: its own, or its project's where it has none.
    pub fn colors_of<'a>(&'a self, task: &'a Task) -> &'a ItemTags {
        match task.project().and_then(|id| self.project(id)) {
            Some(project) if task.tags.is_empty() => &project.tags,
            _ => &task.tags,
        }
    }

    /// The sticky notes on a board, the topmost last.
    pub fn sticky_notes_on(&self, board: Board) -> impl Iterator<Item = &StickyNote> {
        self.sticky_notes.iter().filter(move |n| n.board() == board)
    }

    pub fn sticky_note_mut(&mut self, id: StickyNoteId) -> Option<&mut StickyNote> {
        self.sticky_notes.iter_mut().find(|n| n.id() == id)
    }

    /// Sticks a note on top of the others.
    pub fn stick(
        &mut self,
        text: Note,
        color: StickyColor,
        board: Board,
        spot: Spot,
    ) -> Result<StickyNoteId, NoSuchProject> {
        if let Board::Project(id) = board
            && self.project(id).is_none()
        {
            return Err(NoSuchProject(id));
        }
        let note = StickyNote::new(text, color, board, spot);
        let id = note.id();
        self.sticky_notes.push(note);
        Ok(id)
    }

    /// Moves a sticky note to `spot` of its board, on top of the others; returns whether there is one.
    pub fn move_sticky_note(&mut self, id: StickyNoteId, spot: Spot) -> bool {
        let Some(mut note) = take(&mut self.sticky_notes, |n| n.id() == id) else { return false };
        note.set_spot(spot);
        self.sticky_notes.push(note);
        true
    }

    /// Takes a sheet off the wall for the waste basket; `None` where it does not hang there. A project's tasks stay
    /// without a project, the sticky notes of its board go with it.
    pub fn discard(&mut self, sheet: Sheet) -> Option<Discarded> {
        match sheet {
            Sheet::Task(id) => take(&mut self.tasks, |t| t.id() == id).map(|t| Discarded::Task(Box::new(t))),
            Sheet::StickyNote(id) => take(&mut self.sticky_notes, |n| n.id() == id).map(Discarded::StickyNote),
            Sheet::Project(id) => {
                let project = Box::new(take(&mut self.projects, |p| p.id() == id)?);
                let mut tasks = Vec::new();
                for task in self.tasks.iter_mut().filter(|t| t.project() == Some(id)) {
                    task.set_project(None);
                    tasks.push(task.id());
                }
                let sticky_notes = self.sticky_notes.extract_if(.., |n| n.board() == Board::Project(id)).collect();
                Some(Discarded::Project { project, tasks, sticky_notes })
            }
        }
    }

    /// Hangs up again what was thrown away. A project gets back its tasks that joined no other one meanwhile; a task
    /// whose project is gone comes back without one, and a sticky note whose board is gone on the calendar's.
    pub fn restore(&mut self, discarded: Discarded) {
        match discarded {
            Discarded::Task(mut task) => {
                task.set_project(task.project().filter(|&id| self.project(id).is_some()));
                self.tasks.push(*task);
            }
            Discarded::StickyNote(mut note) => {
                if let Board::Project(id) = note.board()
                    && self.project(id).is_none()
                {
                    note.set_board(Board::Calendar);
                }
                self.sticky_notes.push(note);
            }
            Discarded::Project { project, tasks, sticky_notes } => {
                for task in self.tasks.iter_mut().filter(|t| t.project().is_none() && tasks.contains(&t.id())) {
                    task.set_project(Some(project.id()));
                }
                self.projects.push(*project);
                self.sticky_notes.extend(sticky_notes);
            }
        }
    }
}

/// Takes the first of `items` that is `wanted` out of them.
fn take<T>(items: &mut Vec<T>, wanted: impl Fn(&T) -> bool) -> Option<T> {
    items.iter().position(wanted).map(|position| items.remove(position))
}
