//! The random pick: one file by chance out of the shown items ([`Listing::random_file`]).

use super::{ItemIx, Listing};
use std::hash::{BuildHasher as _, RandomState};

impl Listing {
    /// One file of `view` by chance, never a folder; another one than `last` as long as there is one, so that rolling
    /// again always shows something new. `None` without a file.
    pub fn random_file(&self, view: &[ItemIx], last: Option<ItemIx>) -> Option<ItemIx> {
        let mut files: Vec<ItemIx> = view.iter().copied().filter(|&i| !self.item(i).is_dir()).collect();
        if files.len() > 1 {
            files.retain(|&i| Some(i) != last);
        }
        // std's hash keys differ with every `RandomState`: chance enough for a pick.
        let chance = RandomState::new().hash_one(files.len());
        let place = chance.checked_rem(files.len() as u64)?;
        files.get(place as usize).copied()
    }
}
