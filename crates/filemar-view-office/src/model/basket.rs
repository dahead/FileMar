//! `WasteBasket`: what the user threw away since the program started, to bring it back. It is emptied when filemar ends.

use super::office::{Discarded, Office};
use filemar_fs::path::{ItemPath, PathCase};
use filemar_fs::transfer::Move;

#[derive(Clone, Debug, Default)]
pub struct WasteBasket {
    /// The last one on top. It may hold what was brought back since: only what the office lacks counts as lying here,
    /// so that taking a throw or its way back "back" needs no word to the basket.
    thrown: Vec<Discarded>,
}

impl WasteBasket {
    /// The basket holds this many sheets at most, the oldest go first.
    const MOST: usize = 50;

    pub fn throw(&mut self, discarded: Discarded) {
        self.thrown.retain(|other| other.sheet() != discarded.sheet());
        self.thrown.push(discarded);
        if self.thrown.len() > Self::MOST {
            self.thrown.remove(0);
        }
    }

    /// What lies in it, the last thrown last.
    pub fn lying<'a>(&'a self, office: &'a Office) -> impl DoubleEndedIterator<Item = &'a Discarded> {
        self.thrown.iter().filter(|discarded| !office.has(discarded.sheet()))
    }

    /// Files were moved or renamed: the projects in the basket follow.
    pub fn follow(&mut self, moves: &[Move<ItemPath>], case: PathCase) {
        self.thrown.iter_mut().for_each(|discarded| discarded.follow(moves, case));
    }

    /// The items at `paths` were deleted for good by the user.
    pub fn forget(&mut self, paths: &[ItemPath], case: PathCase) {
        self.thrown.iter_mut().for_each(|discarded| discarded.forget(paths, case));
    }
}
