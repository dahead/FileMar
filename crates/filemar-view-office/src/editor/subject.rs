//! What a sheet to write on is about ([`Subject`]): a task or a project. Both have a title, notes, pins, a status and a
//! due date, which are read and changed here the same way.

use crate::badge::project_color;
use crate::board::Pinned;
use crate::board::paper::frame_color;
use crate::model::{Notes, Office, Project, ProjectId, Sheet, Status, Task, TaskId, Title, WorkingHours};
use crate::wording::unnamed_project;
use filemar_core::tags::{ItemTags, TagChange, TagList};
use filemar_fs::day::Day;
use filemar_i18n::t;
use gpui::Rgba;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Subject {
    Task(TaskId),
    Project(ProjectId),
}

/// What stands on the sheet of a subject.
pub(super) struct Written {
    /// As in its field: empty for one the user gave none.
    pub(super) title: String,
    pub(super) notes: Notes,
    pub(super) tags: ItemTags,
    /// The color of the sheet: that of a task's own tag or else of its project.
    pub(super) color: Rgba,
    pub(super) status: Status,
    pub(super) due: Option<Day>,
}

impl Written {
    fn of_task(task: &Task, office: &Office, list: &TagList) -> Written {
        let project = task.project().and_then(|id| office.project(id)).filter(|_| task.tags.is_empty());
        Written {
            title: task.title.as_ref().map(Title::to_string).unwrap_or_default(),
            notes: task.notes.clone(),
            tags: task.tags.clone(),
            color: project.map_or_else(|| frame_color(&task.tags, list), |project| project_color(project, list)),
            status: task.status(),
            due: task.due,
        }
    }

    fn of_project(project: &Project, list: &TagList) -> Written {
        let named = project.name != unnamed_project();
        Written {
            title: if named { project.name.to_string() } else { String::new() },
            notes: project.notes.clone(),
            tags: project.tags.clone(),
            color: project_color(project, list),
            status: project.status,
            due: project.due,
        }
    }
}

impl Subject {
    /// `None` where it is gone from the office.
    pub(super) fn written(self, office: &Office, list: &TagList) -> Option<Written> {
        match self {
            Subject::Task(id) => office.task(id).map(|task| Written::of_task(task, office, list)),
            Subject::Project(id) => office.project(id).map(|project| Written::of_project(project, list)),
        }
    }

    pub(super) fn is_there(self, office: &Office) -> bool {
        match self {
            Subject::Task(id) => office.task(id).is_some(),
            Subject::Project(id) => office.project(id).is_some(),
        }
    }

    pub(super) fn task(self) -> Option<TaskId> {
        match self {
            Subject::Task(id) => Some(id),
            Subject::Project(_) => None,
        }
    }

    pub(super) fn project(self) -> Option<ProjectId> {
        match self {
            Subject::Task(_) => None,
            Subject::Project(id) => Some(id),
        }
    }

    /// What stands in the empty field of the title.
    pub(super) fn title_hint(self) -> &'static str {
        match self {
            Subject::Task(_) => t("office.title_hint"),
            Subject::Project(_) => t("office.project_name_hint"),
        }
    }

    /// What on the board stands for it.
    pub(super) fn pinned(self) -> Pinned {
        match self {
            Subject::Task(id) => Pinned::Task(id),
            Subject::Project(_) => Pinned::ProjectCard,
        }
    }

    pub(super) fn set_title(self, office: &mut Office, title: Option<Title>) {
        match self {
            Subject::Task(id) => {
                if let Some(task) = office.task_mut(id) {
                    task.title = title;
                }
            }
            Subject::Project(id) => {
                if let Some(project) = office.project_mut(id) {
                    project.name = title.unwrap_or_else(unnamed_project);
                }
            }
        }
    }

    pub(super) fn set_notes(self, office: &mut Office, notes: Notes) {
        let place = match self {
            Subject::Task(id) => office.task_mut(id).map(|task| &mut task.notes),
            Subject::Project(id) => office.project_mut(id).map(|project| &mut project.notes),
        };
        if let Some(place) = place {
            *place = notes;
        }
    }

    pub(super) fn change_tags(self, office: &mut Office, change: &TagChange) {
        let place = match self {
            Subject::Task(id) => office.task_mut(id).map(|task| &mut task.tags),
            Subject::Project(id) => office.project_mut(id).map(|project| &mut project.tags),
        };
        if let Some(tags) = place {
            *tags = tags.changed(change);
        }
    }

    pub(super) fn set_due(self, office: &mut Office, due: Option<Day>) {
        let place = match self {
            Subject::Task(id) => office.task_mut(id).map(|task| &mut task.due),
            Subject::Project(id) => office.project_mut(id).map(|project| &mut project.due),
        };
        if let Some(place) = place {
            *place = due;
        }
    }

    pub(super) fn set_status(self, office: &mut Office, status: Status, hours: &WorkingHours) {
        match self {
            Subject::Task(id) => _ = office.set_task_status(id, status, hours),
            Subject::Project(id) => {
                if let Some(project) = office.project_mut(id) {
                    project.status = status;
                }
            }
        }
    }

    /// What is thrown away with it.
    pub(super) fn sheet(self) -> Sheet {
        match self {
            Subject::Task(id) => Sheet::Task(id),
            Subject::Project(id) => Sheet::Project(id),
        }
    }

    /// Throws away a task on which nothing was written. A project stays: it was made to put something into it.
    pub(super) fn discard_blank(self, office: &mut Office) {
        match self {
            Subject::Task(id) if office.task(id).is_some_and(Task::is_blank) => _ = office.discard(Sheet::Task(id)),
            Subject::Task(_) | Subject::Project(_) => {}
        }
    }
}
