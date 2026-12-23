//! What was changed on a day, as the files' modification dates tell it ([`ChangedFiles`]).

use super::project::{Project, ProjectId};
use filemar_fs::day::{Day, DayRange};
use filemar_fs::path::{LocalPath, PathCase};
use std::collections::{BTreeMap, HashMap};

/// The number of files of each project last changed on each day.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangedFiles(HashMap<ProjectId, BTreeMap<Day, usize>>);

impl ChangedFiles {
    pub fn count(&mut self, project: ProjectId, day: Day) {
        *self.0.entry(project).or_default().entry(day).or_default() += 1;
    }

    /// How many files of `project` were last changed on `days`.
    pub fn of(&self, project: ProjectId, days: DayRange) -> usize {
        self.0.get(&project).map_or(0, |counts| counts.range(days.first()..=days.last()).map(|(_, count)| count).sum())
    }
}

/// The files and folders of the projects on this computer. In each project what lies in a folder of another one is left
/// out, as that folder has it already.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places(Vec<(ProjectId, LocalPath)>);

impl Places {
    pub fn of<'a>(projects: impl Iterator<Item = &'a Project>, case: PathCase) -> Places {
        Places(projects.flat_map(|project| Self::of_project(project, case)).collect())
    }

    fn of_project(project: &Project, case: PathCase) -> Vec<(ProjectId, LocalPath)> {
        let mut places: Vec<LocalPath> = project.files.iter().filter_map(|file| file.path().local().cloned()).collect();
        // A folder comes before what lies in it.
        places.sort_by_key(|place| place.as_path().components().count());
        let mut kept: Vec<LocalPath> = Vec::new();
        for place in places {
            if !kept.iter().any(|folder| case.is_under(place.as_path(), folder.as_path())) {
                kept.push(place);
            }
        }
        kept.into_iter().map(|place| (project.id(), place)).collect()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, (ProjectId, LocalPath)> {
        self.0.iter()
    }
}
