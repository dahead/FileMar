//! `History`: what was done in the office, to the names of its files and to the places of its furnishings, to take it
//! back and do it again.

use super::furnishing::{Furnishing, Place};
use super::office::Office;
use filemar_fs::path::{FileName, ItemPath, PathCase};
use filemar_fs::transfer::Move;
use std::sync::atomic::{AtomicU64, Ordering};

/// Several changes that are taken back as one, such as all that is written while a sheet is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangeId(u64);

impl ChangeId {
    /// An id no other change of this run has.
    #[allow(clippy::new_without_default, reason = "a default would be a different value each time")]
    pub fn new() -> ChangeId {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        ChangeId(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// Where a renaming comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Course {
    /// The user gave the item another name.
    New,
    /// They took that back.
    Undo,
    /// They did again what was taken back.
    Redo,
}

/// A file or folder on the disk that is to get another name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renaming {
    pub item: ItemPath,
    pub name: FileName,
    pub course: Course,
}

impl Renaming {
    /// Where the item lies once it has the name; `None` for one that lies in no folder.
    pub fn renamed(&self) -> Option<ItemPath> {
        Some(match &self.item {
            ItemPath::Local(path) => ItemPath::Local(path.folder()?.join(self.name.as_str())),
            ItemPath::Remote(at) => ItemPath::Remote(at.parent()?.join(&self.name)),
        })
    }
}

/// What taking a change back, or doing it again, came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Stepped {
    /// The office is as it was.
    Office,
    /// This is still to be done on the disk; [`History::renamed`] hears of it then.
    Renaming(Renaming),
    /// The furnishing is to stand there again.
    Moved(Furnishing, Place),
}

/// One change.
#[derive(Clone, Debug)]
enum Step {
    Office {
        id: ChangeId,
        before: Box<Office>,
        after: Box<Office>,
    },
    /// The item at `item`, where it is now, had or gets the name `other`.
    Renamed {
        item: ItemPath,
        other: FileName,
    },
    /// The user moved or turned a furnishing.
    Moved {
        id: ChangeId,
        thing: Furnishing,
        before: Place,
        after: Place,
    },
}

impl Step {
    fn follow(&mut self, moves: &[Move<ItemPath>], case: PathCase) {
        match self {
            Step::Office { before, after, .. } => {
                before.follow(moves, case);
                after.follow(moves, case);
            }
            Step::Renamed { item, .. } => {
                if let Some(now) = Move::follow(moves, item, case) {
                    *item = now;
                }
            }
            Step::Moved { .. } => {}
        }
    }

    /// The items at `paths` are gone for good; returns whether the step still changes something.
    fn forget(&mut self, paths: &[ItemPath], case: PathCase) -> bool {
        match self {
            Step::Office { before, after, .. } => {
                before.forget(paths, case);
                after.forget(paths, case);
                before != after
            }
            Step::Renamed { item, .. } => !paths.iter().any(|path| item.same(path, case) || item.is_under(path, case)),
            Step::Moved { .. } => true,
        }
    }
}

/// The changes made to the office and to its files' names, the newest last, and the ones taken back. Taking one back
/// leaves alone what it did not change: what another filemar process wrote meanwhile stays.
#[derive(Clone, Debug, Default)]
pub struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
}

impl History {
    /// At most this many changes can be taken back.
    const MAX_STEPS: usize = 50;

    /// The office was changed from `before` to `after` by the user, as a part of the change `id`; what was taken back
    /// until now cannot be done again. Does nothing when both are the same.
    pub fn record(&mut self, change: ChangeId, office: Office, now: &Office) {
        if office == *now {
            return;
        }
        self.undone.clear();
        if let Some(Step::Office { id, before, after }) = self.done.last_mut()
            && *id == change
        {
            **after = now.clone();
            // The sheet that was hung up is gone again: nothing is left to take back.
            if before == after {
                self.done.pop();
            }
            return;
        }
        self.push(Step::Office { id: change, before: Box::new(office), after: Box::new(now.clone()) });
    }

    /// `renaming` was done on the disk: the way back is a step of its own.
    pub fn renamed(&mut self, renaming: &Renaming) {
        let old = renaming.item.name().and_then(|name| FileName::new(&name));
        let (Some(item), Some(other)) = (renaming.renamed(), old) else { return };
        let step = Step::Renamed { item, other };
        match renaming.course {
            Course::New => {
                self.undone.clear();
                self.push(step);
            }
            Course::Undo => self.undone.push(step),
            Course::Redo => self.push(step),
        }
    }

    /// The user moved or turned `thing`, as a part of the change `id`.
    pub fn moved(&mut self, change: ChangeId, thing: Furnishing, before: Place, after: Place) {
        self.undone.clear();
        if let Some(Step::Moved { id, thing: last, after: ended, .. }) = self.done.last_mut()
            && (*id, *last) == (change, thing)
        {
            *ended = after;
            return;
        }
        self.push(Step::Moved { id: change, thing, before, after });
    }

    fn push(&mut self, step: Step) {
        self.done.push(step);
        if self.done.len() > Self::MAX_STEPS {
            self.done.remove(0);
        }
    }

    /// Takes back the newest change; `None` where there is none.
    pub fn undo(&mut self, office: &mut Office, case: PathCase) -> Option<Stepped> {
        Some(match self.done.pop()? {
            Step::Office { id, before, after } => {
                *office = Office::joined(&after, &before, office, case);
                self.undone.push(Step::Office { id, before, after });
                Stepped::Office
            }
            Step::Renamed { item, other } => Stepped::Renaming(Renaming { item, name: other, course: Course::Undo }),
            Step::Moved { id, thing, before, after } => {
                self.undone.push(Step::Moved { id, thing, before, after });
                Stepped::Moved(thing, before)
            }
        })
    }

    /// Does the change taken back last again; `None` where there is none.
    pub fn redo(&mut self, office: &mut Office, case: PathCase) -> Option<Stepped> {
        Some(match self.undone.pop()? {
            Step::Office { id, before, after } => {
                *office = Office::joined(&before, &after, office, case);
                self.done.push(Step::Office { id, before, after });
                Stepped::Office
            }
            Step::Renamed { item, other } => Stepped::Renaming(Renaming { item, name: other, course: Course::Redo }),
            Step::Moved { id, thing, before, after } => {
                self.done.push(Step::Moved { id, thing, before, after });
                Stepped::Moved(thing, after)
            }
        })
    }

    /// Files were moved or renamed: a change taken back later must not bring back their old paths.
    pub fn follow(&mut self, moves: &[Move<ItemPath>], case: PathCase) {
        for step in self.done.iter_mut().chain(&mut self.undone) {
            step.follow(moves, case);
        }
    }

    /// The items at `paths` are gone for good: a change taken back later must not bring them back.
    pub fn forget(&mut self, paths: &[ItemPath], case: PathCase) {
        self.done.retain_mut(|step| step.forget(paths, case));
        self.undone.retain_mut(|step| step.forget(paths, case));
    }
}
