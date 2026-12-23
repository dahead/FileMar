//! `Office`: all projects, tasks and sticky notes, the pictures in the frames, and what holds between them: a task or note only ever names a
//! project there is. The records are shared between copies of the office, so keeping a copy (for undoing, for what the
//! file holds) costs little.

use super::join;
use super::note::Note;
use super::picture_frame::PictureFrames;
use super::pomodoro::Worked;
use super::project::{Project, ProjectId};
use super::project_file::{Presence, ProjectFile};
use super::schedule::Schedule;
use super::spot::Spot;
use super::status::Status;
use super::sticky_note::{Board, StickyColor, StickyNote, StickyNoteId};
use super::suggestion::{Answer, Reply, Subject};
use super::task::{Task, TaskId};
use super::task_tally::TaskTally;
use super::title::Title;
use super::working_hours::WorkingHours;
use filemar_fs::day::Day;
use filemar_fs::path::{ItemPath, PathCase};
use filemar_fs::transfer::Move;
use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Office {
    /// In the order they were made.
    projects: Vec<Arc<Project>>,
    /// In the order they were made.
    tasks: Vec<Arc<Task>>,
    /// The topmost last.
    sticky_notes: Vec<Arc<StickyNote>>,
    /// What the user said to suggestions they did not accept.
    answers: Vec<Arc<Answer>>,
    pub frames: PictureFrames,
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

/// Why two projects cannot be made one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeError {
    /// Both are the same project.
    Same,
    NoSuchProject(NoSuchProject),
}

impl fmt::Display for MergeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MergeError::Same => f.write_str("a project cannot be merged with itself"),
            MergeError::NoSuchProject(missing) => missing.fmt(f),
        }
    }
}

impl std::error::Error for MergeError {}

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

impl Discarded {
    /// Which sheet it was.
    pub fn sheet(&self) -> Sheet {
        match self {
            Discarded::Task(task) => Sheet::Task(task.id()),
            Discarded::StickyNote(note) => Sheet::StickyNote(note.id()),
            Discarded::Project { project, .. } => Sheet::Project(project.id()),
        }
    }

    /// The color of its paper, if it is a sticky note.
    pub fn sticky_color(&self) -> Option<StickyColor> {
        match self {
            Discarded::StickyNote(note) => Some(note.color),
            Discarded::Task(_) | Discarded::Project { .. } => None,
        }
    }

    pub(super) fn follow(&mut self, moves: &[Move<ItemPath>], case: PathCase) {
        match self {
            Discarded::Task(_) | Discarded::StickyNote(_) => {}
            Discarded::Project { project, .. } => project.follow(moves, case),
        }
    }

    pub(super) fn forget(&mut self, paths: &[ItemPath], case: PathCase) {
        match self {
            Discarded::Task(_) | Discarded::StickyNote(_) => {}
            Discarded::Project { project, .. } => project.files.forget(paths, case),
        }
    }
}

/// What has to be done by a day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Due<'a> {
    Project(&'a Project),
    Task(&'a Task),
}

impl Office {
    /// The office with these records, in this order; of several with one id the first.
    pub(super) fn of(
        projects: impl Iterator<Item = Project>,
        tasks: impl Iterator<Item = Task>,
        sticky_notes: impl Iterator<Item = StickyNote>,
        answers: impl Iterator<Item = Answer>,
        frames: PictureFrames,
    ) -> Office {
        let (mut project_ids, mut task_ids, mut note_ids) = (HashSet::new(), HashSet::new(), HashSet::new());
        let mut office = Office {
            projects: projects.filter(|p| project_ids.insert(p.id())).map(Arc::new).collect(),
            tasks: tasks.filter(|t| task_ids.insert(t.id())).map(Arc::new).collect(),
            sticky_notes: sticky_notes.filter(|n| note_ids.insert(n.id())).map(Arc::new).collect(),
            answers: Vec::new(),
            frames,
        };
        // What was said about a project that is gone is of no use any more.
        let is_of_use = |answer: &Answer| answer.subject.project().is_none_or(|id| project_ids.contains(&id));
        office.answers = answers.filter(is_of_use).map(Arc::new).collect();
        office.let_go_of_missing_projects();
        office
    }

    /// `mine` joined with `theirs`, two versions that both come from `base`, record by record and in each record field
    /// by field: what was changed from `base` to `mine` is as in `mine`, everything else as in `theirs`.
    pub fn joined(base: &Office, mine: &Office, theirs: &Office, case: PathCase) -> Office {
        let mut office = Office {
            projects: join::records(&base.projects, &mine.projects, &theirs.projects, case),
            tasks: join::records(&base.tasks, &mine.tasks, &theirs.tasks, case),
            sticky_notes: join::records(&base.sticky_notes, &mine.sticky_notes, &theirs.sticky_notes, case),
            answers: join::records(&base.answers, &mine.answers, &theirs.answers, case),
            frames: PictureFrames::joined(&base.frames, &mine.frames, &theirs.frames),
        };
        office.let_go_of_missing_projects();
        office
    }

    /// Tasks of a project there is not become tasks without one, and the sticky notes of its board belong to
    /// none too.
    fn let_go_of_missing_projects(&mut self) {
        let there: HashSet<ProjectId> = self.projects.iter().map(|p| p.id()).collect();
        let missing = |project: Option<ProjectId>| project.is_some_and(|id| !there.contains(&id));
        for task in self.tasks.iter_mut().filter(|t| missing(t.project())) {
            Arc::make_mut(task).set_project(None);
        }
        for note in self.sticky_notes.iter_mut().filter(|n| missing(n.board().project())) {
            Arc::make_mut(note).set_board(Board::General);
        }
    }

    /// Files were moved or renamed: the projects they belong to have them where they are now, and what the user said
    /// about them still counts; the pictures in the frames stay there. Returns whether the office knew one of them.
    pub fn follow(&mut self, moves: &[Move<ItemPath>], case: PathCase) -> bool {
        let mut followed = self.frames.follow(moves, case);
        for project in self.projects.iter_mut().filter(|p| p.files.moved_by(moves, case)) {
            Arc::make_mut(project).follow(moves, case);
            followed = true;
        }
        for answer in &mut self.answers {
            if let Some(moved) = answer.moved(moves, case) {
                *answer = Arc::new(moved);
                followed = true;
            }
        }
        followed
    }

    /// The items at `paths` were deleted for good by the user: no project and no frame has them any longer. Returns whether one
    /// had.
    pub fn forget(&mut self, paths: &[ItemPath], case: PathCase) -> bool {
        let mut forgot = self.frames.forget(paths, case);
        for project in self.projects.iter_mut().filter(|p| p.files.has_any(paths, case)) {
            Arc::make_mut(project).files.forget(paths, case);
            forgot = true;
        }
        forgot
    }

    /// Notes whether the files of a project were there when they were looked for; returns whether that is news.
    pub fn saw(&mut self, project: ProjectId, seen: &[(ItemPath, Presence)], case: PathCase) -> bool {
        let is_news = |project: &Project| {
            let stale = |file: &ProjectFile| {
                seen.iter().any(|(path, presence)| file.path().same(path, case) && file.presence() != *presence)
            };
            project.files.iter().any(stale)
        };
        // A look that found nothing new copies nothing.
        if !self.project(project).is_some_and(is_news) {
            return false;
        }
        if let Some(project) = self.project_mut(project) {
            for (path, presence) in seen {
                project.files.saw(path, *presence, case);
            }
        }
        true
    }

    /// Writes down what the timer measured, on the time sheet that has the stretch of work already (its project may
    /// have been merged into another one) or on that of its project.
    pub fn write_down(&mut self, worked: Worked) {
        let holder = self.projects().find(|p| p.times.iter().any(|entry| entry.id() == worked.entry)).map(Project::id);
        if let Some(project) = self.project_mut(holder.unwrap_or(worked.project)) {
            project.times.write_down(worked);
        }
    }

    /// The projects, in the order they were made.
    pub fn projects(&self) -> impl Iterator<Item = &Project> {
        self.projects.iter().map(Arc::as_ref)
    }

    /// The projects as they are listed: the favorites first, the done ones last, else in the order they were
    /// made.
    pub fn projects_by_rank(&self) -> Vec<&Project> {
        let mut projects: Vec<&Project> = self.projects().collect();
        projects.sort_by_key(|p| (p.status.is_done(), !p.favorite));
        projects
    }

    pub fn project(&self, id: ProjectId) -> Option<&Project> {
        self.projects().find(|p| p.id() == id)
    }

    pub fn project_mut(&mut self, id: ProjectId) -> Option<&mut Project> {
        self.projects.iter_mut().find(|p| p.id() == id).map(Arc::make_mut)
    }

    pub fn add_project(&mut self, name: Title) -> ProjectId {
        let project = Project::new(name);
        let id = project.id();
        self.projects.push(Arc::new(project));
        id
    }

    /// Makes two projects one: all that belongs to `from` goes to `into`, with its tasks and the sticky notes of its
    /// board, and `from` is gone.
    pub fn merge(&mut self, from: ProjectId, into: ProjectId, case: PathCase) -> Result<(), MergeError> {
        if from == into {
            return Err(MergeError::Same);
        }
        let missing = |id| MergeError::NoSuchProject(NoSuchProject(id));
        if self.project(into).is_none() {
            return Err(missing(into));
        }
        let absorbed = take(&mut self.projects, |p| p.id() == from).ok_or(missing(from))?;
        self.project_mut(into).ok_or(missing(into))?.absorb(absorbed, case);
        for task in self.tasks.iter_mut().filter(|t| t.project() == Some(from)) {
            Arc::make_mut(task).set_project(Some(into));
        }
        for note in self.sticky_notes.iter_mut().filter(|n| n.board() == Board::Project(from)) {
            Arc::make_mut(note).set_board(Board::Project(into));
        }
        for answer in &mut self.answers {
            if let Some(merged) = answer.merged(from, into) {
                *answer = Arc::new(merged);
            }
        }
        Ok(())
    }

    /// The tasks, in the order they were made.
    pub fn tasks(&self) -> impl Iterator<Item = &Task> {
        self.tasks.iter().map(Arc::as_ref)
    }

    /// How far the tasks on `board` are.
    pub fn tally(&self, board: Board) -> TaskTally {
        self.tasks().filter(|task| task.project() == board.project()).collect()
    }

    pub fn task(&self, id: TaskId) -> Option<&Task> {
        self.tasks().find(|t| t.id() == id)
    }

    pub fn task_mut(&mut self, id: TaskId) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id() == id).map(Arc::make_mut)
    }

    /// Hangs up a blank sheet.
    pub fn add_task(&mut self, schedule: Schedule) -> TaskId {
        let task = Task::new(schedule);
        let id = task.id();
        self.tasks.push(Arc::new(task));
        id
    }

    /// Hangs up a blank sheet on a project's board.
    pub fn add_project_task(&mut self, project: ProjectId, status: Status) -> Result<TaskId, NoSuchProject> {
        if self.project(project).is_none() {
            return Err(NoSuchProject(project));
        }
        let mut task = Task::new(Schedule::Undated);
        task.set_project(Some(project));
        task.status = status;
        let id = task.id();
        self.tasks.push(Arc::new(task));
        Ok(id)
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
        self.tasks.push(Arc::new(next));
        Some(id)
    }

    /// The tasks planned for `day` as they hang there: the ones to do before the done ones, among them the ones
    /// without a time first, the others by time.
    pub fn tasks_on(&self, day: Day) -> Vec<&Task> {
        let mut tasks: Vec<(&Task, _)> =
            self.tasks().filter_map(|t| Some((t, t.schedule.appointment().filter(|a| a.day() == day)?.slot))).collect();
        tasks.sort_by_key(|(task, slot)| (task.status().is_done(), slot.map(|s| s.start())));
        tasks.into_iter().map(|(task, _)| task).collect()
    }

    /// The tasks of a project, in the order they were made.
    pub fn tasks_of(&self, project: ProjectId) -> impl Iterator<Item = &Task> {
        self.tasks().filter(move |t| t.project() == Some(project))
    }

    /// What is not done yet and has to be by `day`, the projects first.
    pub fn due_on(&self, day: Day) -> impl Iterator<Item = Due<'_>> {
        let projects = self.projects().filter(move |p| p.is_due_on(day)).map(Due::Project);
        projects.chain(self.tasks().filter(move |t| t.is_due_on(day)).map(Due::Task))
    }

    /// The sticky notes of all boards, the topmost last.
    pub fn sticky_notes(&self) -> impl Iterator<Item = &StickyNote> {
        self.sticky_notes.iter().map(Arc::as_ref)
    }

    /// The sticky notes on a board, the topmost last.
    pub fn sticky_notes_on(&self, board: Board) -> impl Iterator<Item = &StickyNote> {
        self.sticky_notes().filter(move |n| n.board() == board)
    }

    pub fn sticky_note(&self, id: StickyNoteId) -> Option<&StickyNote> {
        self.sticky_notes().find(|note| note.id() == id)
    }

    /// Moves a sticky note to another board, to the same spot there.
    pub fn hand_sticky_note_to(&mut self, id: StickyNoteId, board: Board) -> Result<(), NoSuchProject> {
        if let Some(project) = board.project()
            && self.project(project).is_none()
        {
            return Err(NoSuchProject(project));
        }
        if let Some(note) = self.sticky_notes.iter_mut().find(|n| n.id() == id) {
            Arc::make_mut(note).set_board(board);
        }
        Ok(())
    }

    pub fn sticky_note_mut(&mut self, id: StickyNoteId) -> Option<&mut StickyNote> {
        self.sticky_notes.iter_mut().find(|n| n.id() == id).map(Arc::make_mut)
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
        self.sticky_notes.push(Arc::new(note));
        Ok(id)
    }

    /// Moves a sticky note to `spot` of its board, on top of the others; returns whether there is one.
    pub fn move_sticky_note(&mut self, id: StickyNoteId, spot: Spot) -> bool {
        let Some(mut note) = take(&mut self.sticky_notes, |n| n.id() == id) else { return false };
        note.set_spot(spot);
        self.sticky_notes.push(Arc::new(note));
        true
    }

    /// Whether the user has put anything into the office.
    pub fn is_used(&self) -> bool {
        !(self.projects.is_empty() && self.tasks.is_empty() && self.sticky_notes.is_empty())
    }

    pub(super) fn answers(&self) -> impl Iterator<Item = &Answer> {
        self.answers.iter().map(Arc::as_ref)
    }

    /// Notes what the user said to finds, in place of what they said before.
    pub fn answer(&mut self, subjects: Vec<Subject>, reply: Reply, case: PathCase) {
        self.withdraw(&subjects, case);
        self.answers.extend(subjects.into_iter().map(|subject| Arc::new(Answer { subject, reply })));
    }

    /// Forgets what the user said to finds.
    pub(super) fn withdraw(&mut self, subjects: &[Subject], case: PathCase) {
        let keys: HashSet<_> = subjects.iter().map(|subject| subject.key(case)).collect();
        self.answers.retain(|answer| !keys.contains(&answer.subject.key(case)));
    }

    /// Whether a sheet hangs in the office.
    pub fn has(&self, sheet: Sheet) -> bool {
        match sheet {
            Sheet::Task(id) => self.task(id).is_some(),
            Sheet::StickyNote(id) => self.sticky_notes.iter().any(|note| note.id() == id),
            Sheet::Project(id) => self.project(id).is_some(),
        }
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
                    Arc::make_mut(task).set_project(None);
                    tasks.push(task.id());
                }
                let sticky_notes = self
                    .sticky_notes
                    .extract_if(.., |n| n.board() == Board::Project(id))
                    .map(Arc::unwrap_or_clone)
                    .collect();
                Some(Discarded::Project { project, tasks, sticky_notes })
            }
        }
    }

    /// Hangs up again what was thrown away. A project gets back its tasks that joined no other one meanwhile; a task
    /// whose project is gone comes back without one, and so does a sticky note.
    pub fn restore(&mut self, discarded: Discarded) {
        match discarded {
            Discarded::Task(mut task) => {
                task.set_project(task.project().filter(|&id| self.project(id).is_some()));
                self.tasks.push(Arc::from(task));
            }
            Discarded::StickyNote(mut note) => {
                if let Board::Project(id) = note.board()
                    && self.project(id).is_none()
                {
                    note.set_board(Board::General);
                }
                self.sticky_notes.push(Arc::new(note));
            }
            Discarded::Project { project, tasks, sticky_notes } => {
                for task in self.tasks.iter_mut().filter(|t| t.project().is_none() && tasks.contains(&t.id())) {
                    Arc::make_mut(task).set_project(Some(project.id()));
                }
                self.projects.push(Arc::from(project));
                self.sticky_notes.extend(sticky_notes.into_iter().map(Arc::new));
            }
        }
    }
}

/// Takes the first of `items` that is `wanted` out of them.
fn take<T: Clone>(items: &mut Vec<Arc<T>>, wanted: impl Fn(&T) -> bool) -> Option<T> {
    let position = items.iter().position(|item| wanted(item))?;
    Some(Arc::unwrap_or_clone(items.remove(position)))
}
