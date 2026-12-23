//! The office as `projects.json` holds it. Every field of a stored record may be missing, so a value this version
//! cannot read costs its own field only; a record without what makes it one (its id, a project's name) is left out.

use super::clock::TimeSlot;
use super::desk_paper::{DeskPaper, DeskSpot, DeskSpots, PutPaper, TakenFrom};
use super::note::{Note, Notes};
use super::office::Office;
use super::picture_frame::PictureFrames;
use super::project::{Project, ProjectId};
use super::project_file::{Presence, ProjectFile, ProjectFiles};
use super::recurrence::Recurrence;
use super::reminder::Reminder;
use super::schedule::{Appointment, Schedule};
use super::spot::Spot;
use super::status::Status;
use super::sticky_note::{Board, StickyColor, StickyNote, StickyNoteId};
use super::suggestion::{Answer, Reply, Subject};
use super::task::{Task, TaskId};
use super::time_sheet::{TimeEntry, TimeEntryId, TimeSheet, WorkTime};
use super::title::Title;
use super::words::Word;
use filemar_core::store::{self, ConfigDir, Report, StoredFile};
use filemar_core::tags::ItemTags;
use filemar_fs::day::Day;
use filemar_fs::listing::ItemKind;
use filemar_fs::path::{ItemPath, PathCase};
use serde::{Deserialize, Serialize};
use std::io;
use std::time::Duration;

impl Office {
    /// Reads `projects.json` from `dir` (an empty office if it is missing or broken) and what had to be left out.
    /// Blocking.
    pub fn load(dir: &ConfigDir, case: PathCase) -> (Office, Report) {
        let (stored, report) = store::load::<StoredOffice>(&dir.file(StoredFile::Projects));
        (stored.read(case), report)
    }

    /// Writes `projects.json` in `dir`. Blocking.
    pub fn save(&self, dir: &ConfigDir) -> io::Result<()> {
        store::save(&dir.file(StoredFile::Projects), &StoredOffice::of(self))
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredOffice {
    projects: Vec<StoredProject>,
    tasks: Vec<StoredTask>,
    sticky_notes: Vec<StoredStickyNote>,
    /// The suggestions the user discarded or put off.
    answers: Vec<StoredAnswer>,
    frames: PictureFrames,
}

impl StoredOffice {
    fn of(office: &Office) -> StoredOffice {
        StoredOffice {
            projects: office.projects().map(StoredProject::of).collect(),
            tasks: office.tasks().map(StoredTask::of).collect(),
            sticky_notes: office.sticky_notes().map(StoredStickyNote::of).collect(),
            answers: office.answers().map(StoredAnswer::of).collect(),
            frames: office.frames.clone(),
        }
    }

    fn read(self, case: PathCase) -> Office {
        Office::of(
            self.projects.into_iter().filter_map(|p| p.read(case)),
            self.tasks.into_iter().filter_map(StoredTask::read),
            self.sticky_notes.into_iter().filter_map(StoredStickyNote::read),
            self.answers.into_iter().filter_map(StoredAnswer::read),
            self.frames,
        )
    }
}

fn stored_notes(notes: &Notes) -> Vec<String> {
    notes.iter().map(|n| n.as_str().to_owned()).collect()
}

fn read_notes(stored: Vec<String>) -> Notes {
    let mut notes = Notes::default();
    stored.iter().filter_map(|text| Note::parse(text)).for_each(|note| notes.push(note));
    notes
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredProject {
    id: Option<ProjectId>,
    name: String,
    /// As in a file's attribute: names separated by commas.
    tags: String,
    status: Status,
    notes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    due: Option<Day>,
    favorite: bool,
    files: Vec<StoredFileEntry>,
    times: Vec<StoredTime>,
    /// Where the user put its papers on the desk.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    desk: Vec<StoredPaper>,
}

impl StoredProject {
    fn of(project: &Project) -> StoredProject {
        StoredProject {
            id: Some(project.id),
            name: project.name.as_str().to_owned(),
            tags: project.tags.stored().unwrap_or_default(),
            status: project.status,
            notes: stored_notes(&project.notes),
            due: project.due,
            favorite: project.favorite,
            files: project.files.iter().map(StoredFileEntry::of).collect(),
            times: project.times.iter().map(StoredTime::of).collect(),
            desk: StoredPaper::all_of(project),
        }
    }

    fn read(self, case: PathCase) -> Option<Project> {
        let mut files = ProjectFiles::default();
        for file in self.files {
            if let Some(path) = file.path {
                files.add(path.clone(), file.kind, case);
                files.saw(&path, file.presence, case);
            }
        }
        let mut times = TimeSheet::default();
        self.times.into_iter().filter_map(StoredTime::read).for_each(|entry| times.add(entry));
        let mut desk = DeskSpots::default();
        for stored in self.desk {
            if let (Some(paper), Some(spot)) = (stored.paper, stored.spot) {
                desk.add(PutPaper { paper, spot, taken_from: stored.taken_from }, case);
            }
        }
        Some(Project {
            id: self.id?,
            name: Title::parse(&self.name)?,
            tags: ItemTags::parse(&self.tags),
            status: self.status,
            notes: read_notes(self.notes),
            due: self.due,
            favorite: self.favorite,
            files,
            times,
            desk,
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredFileEntry {
    path: Option<ItemPath>,
    kind: ItemKind,
    /// As last seen, so a missing file is pale from the start.
    presence: Presence,
}

impl StoredFileEntry {
    fn of(file: &ProjectFile) -> StoredFileEntry {
        StoredFileEntry { path: Some(file.path().clone()), kind: file.kind(), presence: file.presence() }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredTime {
    id: Option<TimeEntryId>,
    day: Option<Day>,
    seconds: u64,
}

impl StoredTime {
    fn of(entry: &TimeEntry) -> StoredTime {
        let seconds = entry.worked.duration().as_secs();
        StoredTime { id: Some(entry.id), day: Some(entry.day), seconds }
    }

    fn read(self) -> Option<TimeEntry> {
        Some(TimeEntry { id: self.id?, day: self.day?, worked: WorkTime::new(Duration::from_secs(self.seconds))? })
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredPaper {
    paper: Option<DeskPaper>,
    spot: Option<DeskSpot>,
    taken_from: TakenFrom,
}

impl StoredPaper {
    /// Without those of files that left the project.
    fn all_of(project: &Project) -> Vec<StoredPaper> {
        let is_there = |paper: &DeskPaper| match paper {
            DeskPaper::File(path) => project.files.iter().any(|file| file.path() == path),
            DeskPaper::About | DeskPaper::Pile(_) => true,
        };
        let put = project.desk.iter().filter(|put| is_there(&put.paper));
        let stored = |put: &PutPaper| StoredPaper {
            paper: Some(put.paper.clone()),
            spot: Some(put.spot),
            taken_from: put.taken_from,
        };
        put.map(stored).collect()
    }
}

/// A task; one with a `day` is planned.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredTask {
    id: Option<TaskId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<ProjectId>,
    title: String,
    notes: Vec<String>,
    tags: String,
    status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    due: Option<Day>,
    #[serde(skip_serializing_if = "Option::is_none")]
    day: Option<Day>,
    #[serde(skip_serializing_if = "Option::is_none")]
    slot: Option<TimeSlot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reminder: Option<Reminder>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recurrence: Option<Recurrence>,
}

impl StoredTask {
    fn of(task: &Task) -> StoredTask {
        let appointment = task.schedule.appointment();
        StoredTask {
            id: Some(task.id),
            project: task.project,
            title: task.title.as_ref().map(|t| t.as_str().to_owned()).unwrap_or_default(),
            notes: stored_notes(&task.notes),
            tags: task.tags.stored().unwrap_or_default(),
            status: task.status,
            due: task.due,
            day: task.schedule.day(),
            slot: appointment.and_then(|a| a.slot),
            reminder: appointment.and_then(|a| a.reminder),
            recurrence: appointment.and_then(|a| a.recurrence),
        }
    }

    fn read(self) -> Option<Task> {
        let schedule = match self.day {
            Some(day) => {
                let mut appointment = Appointment::new(day);
                appointment.slot = self.slot;
                appointment.reminder = self.reminder;
                appointment.recurrence = self.recurrence;
                Schedule::Planned(appointment)
            }
            None => Schedule::Undated,
        };
        Some(Task {
            id: self.id?,
            title: Title::parse(&self.title),
            notes: read_notes(self.notes),
            tags: ItemTags::parse(&self.tags),
            schedule,
            due: self.due,
            status: self.status,
            project: self.project,
        })
    }
}

/// A sticky note, on the board of `project` or, without one, the general one.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredStickyNote {
    id: Option<StickyNoteId>,
    text: String,
    color: StickyColor,
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<ProjectId>,
    spot: Spot,
}

impl StoredStickyNote {
    fn of(note: &StickyNote) -> StoredStickyNote {
        StoredStickyNote {
            id: Some(note.id),
            text: note.text.as_str().to_owned(),
            color: note.color,
            project: note.board.project(),
            spot: note.spot,
        }
    }

    fn read(self) -> Option<StickyNote> {
        Some(StickyNote {
            id: self.id?,
            text: Note::parse(&self.text)?,
            color: self.color,
            board: self.project.map_or(Board::General, Board::Project),
            spot: self.spot,
        })
    }
}

/// What the user said to a suggestion about `path`: for `project`, or without one for a new project, of the files in
/// that folder with `word` in their names or, without that, of the folder itself. Without a day to come back on it is
/// discarded.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredAnswer {
    path: Option<ItemPath>,
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<ProjectId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    word: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    later: Option<Day>,
}

impl StoredAnswer {
    fn of(answer: &Answer) -> StoredAnswer {
        let (path, project, word) = match &answer.subject {
            Subject::Folder(path) => (path, None, None),
            Subject::Group { folder, word } => (folder, None, Some(word.as_str().to_owned())),
            Subject::Kin { project, item } => (item, Some(*project), None),
        };
        let later = match answer.reply {
            Reply::Never => None,
            Reply::Later(day) => Some(day),
        };
        StoredAnswer { path: Some(path.clone()), project, word, later }
    }

    fn read(self) -> Option<Answer> {
        let path = self.path?;
        let subject = match (self.project, self.word) {
            (Some(project), _) => Subject::Kin { project, item: path },
            (None, Some(word)) => Subject::Group { folder: path, word: Word::parse(&word)? },
            (None, None) => Subject::Folder(path),
        };
        Some(Answer { subject, reply: self.later.map_or(Reply::Never, Reply::Later) })
    }
}
