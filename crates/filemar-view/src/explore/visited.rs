//! The folders a view walked through since it was opened, for its map.

use filemar_fs::path::Place;

/// The most folders remembered; the oldest one goes first.
const MAX: usize = 400;

/// The folders walked through, in the order of the first visit.
#[derive(Default)]
pub struct Visited {
    places: Vec<Place>,
}

impl Visited {
    /// Remembers `folder` as walked through.
    pub fn visit(&mut self, folder: &Place) {
        if !self.contains(folder) {
            self.places.push(folder.clone());
            if self.places.len() > MAX {
                self.places.remove(0);
            }
        }
    }

    pub fn contains(&self, folder: &Place) -> bool {
        self.places.contains(folder)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Place> {
        self.places.iter()
    }
}
