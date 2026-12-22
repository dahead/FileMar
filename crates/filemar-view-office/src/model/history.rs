//! `History`: what was done in the office, to take it back and do it again.

use super::office::Office;
use filemar_fs::path::{ItemPath, PathCase};
use filemar_fs::transfer::Move;

/// One change of the office.
#[derive(Clone, Debug)]
struct Step {
    before: Office,
    after: Office,
}

/// The changes made to the office, the newest last, and the ones taken back. Taking one back leaves alone what it did
/// not change: what another filemar process wrote meanwhile stays.
#[derive(Clone, Debug, Default)]
pub struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
}

impl History {
    /// At most this many changes can be taken back.
    const MAX_STEPS: usize = 50;

    /// The office was changed from `before` to `after` by the user; what was taken back until now cannot be done
    /// again. Does nothing when both are the same.
    pub fn record(&mut self, before: Office, after: &Office) {
        if before == *after {
            return;
        }
        self.undone.clear();
        self.done.push(Step { before, after: after.clone() });
        if self.done.len() > Self::MAX_STEPS {
            self.done.remove(0);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Takes back the newest change of `office`; returns whether there was one.
    pub fn undo(&mut self, office: &mut Office, case: PathCase) -> bool {
        let Some(step) = self.done.pop() else { return false };
        *office = Office::joined(&step.after, &step.before, office, case);
        self.undone.push(step);
        true
    }

    /// Does the change taken back last again; returns whether there was one.
    pub fn redo(&mut self, office: &mut Office, case: PathCase) -> bool {
        let Some(step) = self.undone.pop() else { return false };
        *office = Office::joined(&step.before, &step.after, office, case);
        self.done.push(step);
        true
    }

    /// Files were moved or renamed: a change taken back later must not bring back their old paths.
    pub fn follow(&mut self, moves: &[Move<ItemPath>], case: PathCase) {
        for step in self.done.iter_mut().chain(&mut self.undone) {
            step.before.follow(moves, case);
            step.after.follow(moves, case);
        }
    }
}
