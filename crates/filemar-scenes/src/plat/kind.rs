//! What kind of folder a level shows, which picks its theme family: a code repository (it holds `.git`) is a
//! factory on a circuit board, the user's Downloads folder a warehouse, a folder mostly of images a gallery, one
//! mostly of audio a stage, anything else the outdoor default. The shares switch with hysteresis: a folder becomes
//! a gallery above [`ENTER`] of its files being images and stays one until they fall below [`LEAVE`], so a few
//! files of another kind never flip the theme. The kind a folder had is remembered in the session ([`Remembered`]),
//! so it looks the same the next time too unless its content clearly changed.

use serde::{Deserialize, Serialize};

/// The share of a kind's files a folder needs to become that kind, and the share below which it stops being it.
pub(super) const ENTER: f32 = 0.6;
pub(super) const LEAVE: f32 = 0.4;
/// The fewest files a folder needs to be judged by its content.
pub(crate) const MIN_FILES: u32 = 3;
/// The most folders whose kind the session remembers (the least recently shown are forgotten).
pub(crate) const REMEMBERED: usize = 400;

/// A theme family.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Family {
    #[default]
    Outdoor,
    Gallery,
    Stage,
    Warehouse,
    Factory,
}

/// What a folder holds, as far as its kind goes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Content {
    pub files: u32,
    pub images: u32,
    pub audio: u32,
    /// It holds a `.git` folder or file.
    pub repository: bool,
    /// It is the user's Downloads folder.
    pub downloads: bool,
}

/// The family of a folder with `content` that had family `before` the last time (`None`: never seen).
pub fn classify(content: &Content, before: Option<Family>) -> Family {
    if content.repository {
        return Family::Factory;
    }
    if content.downloads {
        return Family::Warehouse;
    }
    let share = |n: u32| if content.files == 0 { 0.0 } else { n as f32 / content.files as f32 };
    for (family, n) in [(Family::Gallery, content.images), (Family::Stage, content.audio)] {
        if before == Some(family) && share(n) >= LEAVE {
            return family;
        }
    }
    if content.files >= MIN_FILES {
        for (family, n) in [(Family::Gallery, content.images), (Family::Stage, content.audio)] {
            if share(n) > ENTER {
                return family;
            }
        }
    }
    Family::Outdoor
}

/// The families of the folders shown last, by path key (newest last).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Remembered {
    pub folders: Vec<(String, Family)>,
}

impl Remembered {
    pub fn get(&self, key: &str) -> Option<Family> {
        self.folders.iter().rev().find(|(k, _)| k == key).map(|&(_, f)| f)
    }

    /// Remembers `family` for `key`; returns whether anything changed.
    pub fn set(&mut self, key: &str, family: Family) -> bool {
        if self.folders.last().is_some_and(|(k, f)| k == key && *f == family) {
            return false;
        }
        self.folders.retain(|(k, _)| k != key);
        self.folders.push((key.to_owned(), family));
        if self.folders.len() > REMEMBERED {
            let extra = self.folders.len() - REMEMBERED;
            self.folders.drain(..extra);
        }
        true
    }
}
