//! The picture frames on the desk ([`PictureFrames`]): how many there are ([`FrameCount`]) and which picture is in each
//! [`Frame`]. Where they stand is part of the furnishings' arrangement.

use super::furnishing::Furnishing;
use super::join;
use filemar_fs::path::{ItemPath, PathCase};
use filemar_fs::transfer::Move;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One of the picture frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frame {
    First,
    Second,
    Third,
}

impl Frame {
    pub const ALL: [Frame; 3] = [Frame::First, Frame::Second, Frame::Third];

    /// Its number as the user counts, from 1.
    pub fn number(self) -> u8 {
        match self {
            Frame::First => 1,
            Frame::Second => 2,
            Frame::Third => 3,
        }
    }

    /// What it is among the things on the desk.
    pub fn furnishing(self) -> Furnishing {
        match self {
            Frame::First => Furnishing::FirstFrame,
            Frame::Second => Furnishing::SecondFrame,
            Frame::Third => Furnishing::ThirdFrame,
        }
    }
}

/// How many picture frames stand on the desk: none up to all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub struct FrameCount(u8);

impl FrameCount {
    const MOST: u8 = Frame::ALL.len() as u8;

    /// All there can be, from none on.
    pub fn all() -> impl Iterator<Item = FrameCount> {
        (0..=Self::MOST).map(FrameCount)
    }

    pub fn count(self) -> u8 {
        self.0
    }

    /// The frames there are.
    pub fn frames(self) -> impl Iterator<Item = Frame> {
        Frame::ALL.into_iter().filter(move |frame| frame.number() <= self.0)
    }

    /// Whether `thing` is in the room: all are but the frames beyond this many.
    pub fn is_there(self, thing: Furnishing) -> bool {
        thing.frame().is_none_or(|frame| frame.number() <= self.0)
    }
}

impl From<u8> for FrameCount {
    /// As many of `count` as there can be.
    fn from(count: u8) -> FrameCount {
        FrameCount(count.min(Self::MOST))
    }
}

impl From<FrameCount> for u8 {
    fn from(count: FrameCount) -> u8 {
        count.0
    }
}

/// The picture frames with their pictures.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PictureFrames {
    pub count: FrameCount,
    /// Also those of frames that are not there now: they come back with them.
    pictures: BTreeMap<Frame, ItemPath>,
}

impl PictureFrames {
    pub fn picture(&self, frame: Frame) -> Option<&ItemPath> {
        self.pictures.get(&frame)
    }

    /// Puts `picture` into `frame`, in place of the one before.
    pub fn put(&mut self, frame: Frame, picture: ItemPath) {
        self.pictures.insert(frame, picture);
    }

    /// Takes the picture out of `frame`.
    pub fn empty(&mut self, frame: Frame) {
        self.pictures.remove(&frame);
    }

    /// Files were moved or renamed; returns whether a picture was among them.
    pub(super) fn follow(&mut self, moves: &[Move<ItemPath>], case: PathCase) -> bool {
        let mut followed = false;
        for picture in self.pictures.values_mut() {
            if let Some(now) = Move::follow(moves, picture, case) {
                *picture = now;
                followed = true;
            }
        }
        followed
    }

    /// The items at `paths` are gone for good; returns whether a picture was among them.
    pub(super) fn forget(&mut self, paths: &[ItemPath], case: PathCase) -> bool {
        let before = self.pictures.len();
        self.pictures
            .retain(|_, picture| !paths.iter().any(|path| picture.same(path, case) || picture.is_under(path, case)));
        self.pictures.len() != before
    }

    /// Three versions joined, the number and each picture by itself.
    pub(super) fn joined(base: &PictureFrames, mine: &PictureFrames, theirs: &PictureFrames) -> PictureFrames {
        let picture = |frame: Frame| {
            let of = |frames: &PictureFrames| frames.picture(frame).cloned();
            Some((frame, join::value(&of(base), &of(mine), &of(theirs))?))
        };
        PictureFrames {
            count: join::value(&base.count, &mine.count, &theirs.count),
            pictures: Frame::ALL.into_iter().filter_map(picture).collect(),
        }
    }
}
