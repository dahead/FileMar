//! Lists of records the user edits in the settings (custom commands, own shells, folder programs, saved searches):
//! each record carries an id, and the list is changed by id – moved, edited, taken out and put back – never by a
//! position that shifts while the list changes.

use crate::custom_commands::{CustomCommand, CustomCommandId};
use crate::folder_apps::{FolderApp, FolderAppId};
use crate::launch::{CustomShell, CustomShellId};
use crate::step::Step;
use filemar_fs::search::{SavedSearch, SavedSearchId};
use std::hash::Hash;

/// A record known by an id of its own.
pub trait Identified {
    type Id: Copy + Eq + Hash + 'static;

    fn id(&self) -> Self::Id;
}

impl Identified for CustomCommand {
    type Id = CustomCommandId;

    fn id(&self) -> CustomCommandId {
        self.id
    }
}

impl Identified for CustomShell {
    type Id = CustomShellId;

    fn id(&self) -> CustomShellId {
        self.id
    }
}

impl Identified for FolderApp {
    type Id = FolderAppId;

    fn id(&self) -> FolderAppId {
        self.id
    }
}

impl Identified for SavedSearch {
    type Id = SavedSearchId;

    fn id(&self) -> SavedSearchId {
        self.id
    }
}

/// A record taken out of its list, with the place it had (so it can be put back there).
#[derive(Clone, Debug)]
pub struct Taken<T> {
    record: T,
    at: usize,
}

impl<T> Taken<T> {
    /// The record taken out.
    pub fn record(&self) -> &T {
        &self.record
    }
}

/// A list of records changed by their ids.
pub trait RecordList<T: Identified> {
    /// The record `id`.
    fn by_id(&self, id: T::Id) -> Option<&T>;

    /// The record `id`, to change it.
    fn by_id_mut(&mut self, id: T::Id) -> Option<&mut T>;

    /// Moves record `id` one place up or down; false at the end of the list or when it is not there.
    fn step(&mut self, id: T::Id, step: Step) -> bool;

    /// Moves record `id` to place `to` (the last place when `to` is past it).
    fn move_to(&mut self, id: T::Id, to: usize);

    /// Takes record `id` out.
    fn take(&mut self, id: T::Id) -> Option<Taken<T>>;

    /// Puts a record taken out back at its place, unless one with its id came back meanwhile.
    fn put_back(&mut self, taken: Taken<T>);
}

impl<T: Identified> RecordList<T> for Vec<T> {
    fn by_id(&self, id: T::Id) -> Option<&T> {
        self.iter().find(|r| r.id() == id)
    }

    fn by_id_mut(&mut self, id: T::Id) -> Option<&mut T> {
        self.iter_mut().find(|r| r.id() == id)
    }

    fn step(&mut self, id: T::Id, step: Step) -> bool {
        let Some(at) = self.iter().position(|r| r.id() == id) else { return false };
        let other = match step {
            Step::Previous => at.checked_sub(1),
            Step::Next => Some(at + 1).filter(|&b| b < self.len()),
        };
        other.map(|other| self.swap(at, other)).is_some()
    }

    fn move_to(&mut self, id: T::Id, to: usize) {
        if let Some(from) = self.iter().position(|r| r.id() == id) {
            let record = self.remove(from);
            self.insert(to.min(self.len()), record);
        }
    }

    fn take(&mut self, id: T::Id) -> Option<Taken<T>> {
        let at = self.iter().position(|r| r.id() == id)?;
        Some(Taken { record: self.remove(at), at })
    }

    fn put_back(&mut self, taken: Taken<T>) {
        if self.by_id(taken.record.id()).is_none() {
            self.insert(taken.at.min(self.len()), taken.record);
        }
    }
}
