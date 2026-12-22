//! What was changed on a day, as the files' modification dates tell it ([`ChangedFiles`]).

use super::project::Project;
use filemar_fs::day::Day;
use filemar_fs::path::{LocalPath, PathCase};
use std::collections::BTreeMap;

/// The number of files last changed on each day.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangedFiles(BTreeMap<Day, usize>);

impl ChangedFiles {
    pub fn count(&mut self, day: Day) {
        *self.0.entry(day).or_default() += 1;
    }

    pub fn on(&self, day: Day) -> usize {
        self.0.get(&day).copied().unwrap_or(0)
    }
}

/// The files and folders of projects on this computer, each once: what lies in a folder of another one is left out, as
/// that folder has it already.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places(Vec<LocalPath>);

impl Places {
    pub fn of<'a>(projects: impl Iterator<Item = &'a Project>, case: PathCase) -> Places {
        let mut places: Vec<LocalPath> =
            projects.flat_map(|project| project.files.iter()).filter_map(|file| file.path().local().cloned()).collect();
        // A folder comes before what lies in it.
        places.sort_by_key(|place| place.as_path().components().count());
        let mut kept: Vec<LocalPath> = Vec::new();
        for place in places {
            if !kept.iter().any(|folder| case.is_under(place.as_path(), folder.as_path())) {
                kept.push(place);
            }
        }
        Places(kept)
    }

    pub fn iter(&self) -> std::slice::Iter<'_, LocalPath> {
        self.0.iter()
    }
}
