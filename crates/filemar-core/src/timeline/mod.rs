//! The timeline view (`ViewMode::Timeline`), UI-free: the shown items on one continuous time axis, oldest first.
//! There are no modes: one zoom value (pixels per second) drives everything, and each region of the axis shows the
//! finest grouping that fits its room — single files, or clusters of a calendar unit (decade down to minute).
//! Empty stretches never take more than a small gap marker, which names their real duration.
//!
//! [`calendar`] finds local calendar boundaries and writes labels, [`groups`] precomputes the calendar hierarchy of
//! the sorted items once (aggregates per group, type counts as prefix sums), [`layout`] places clusters, file
//! columns and gaps for one zoom value and maps time to position and back, [`goto`] reads a typed date.

pub mod calendar;
pub mod goto;
pub mod groups;
pub mod layout;

use crate::scape::class::FileClass;
use crate::tr_mark;
use serde::{Deserialize, Serialize};

/// The calendar units the items are grouped by, coarsest first. Weeks are cut at month boundaries, so every unit
/// lies inside the next coarser one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Level {
    Decade,
    Year,
    Quarter,
    Month,
    Week,
    Day,
    Hour,
    Minute,
}

/// Number of [`Level`]s.
pub const LEVELS: usize = 8;

impl Level {
    pub const ALL: [Level; LEVELS] =
        [Level::Decade, Level::Year, Level::Quarter, Level::Month, Level::Week, Level::Day, Level::Hour, Level::Minute];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn finer(self) -> Option<Level> {
        Level::ALL.get(self.index() + 1).copied()
    }

    pub fn coarser(self) -> Option<Level> {
        self.index().checked_sub(1).map(|i| Level::ALL[i])
    }
}

/// Which time of an item the timeline shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DateField {
    #[default]
    Modified,
    Created,
    Accessed,
    /// Last metadata change (Linux `ctime`, Windows `ChangeTime`).
    Changed,
}

impl DateField {
    pub const ALL: [DateField; 4] = [DateField::Modified, DateField::Created, DateField::Accessed, DateField::Changed];

    /// The name shown in the menus and on the timeline (message id, translated with `t`).
    pub fn label(self) -> &'static str {
        match self {
            DateField::Modified => tr_mark!("common.date_modified"),
            DateField::Created => tr_mark!("common.date_created"),
            DateField::Accessed => tr_mark!("common.date_accessed"),
            DateField::Changed => tr_mark!("common.date_changed"),
        }
    }
}

/// Where the timeline of a folder was left: zoom (pixels per second) and the time in the middle of the view.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub zoom: f64,
    pub at: i64,
}

/// How a folder's timeline looks: remembered per folder like the rest of its look. The defaults hold no spot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimelineLook {
    /// Time runs top to bottom, newest on top (else left to right, newest right).
    pub vertical: bool,
    pub date: DateField,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spot: Option<Spot>,
}

impl TimelineLook {
    /// The look without its spot (what the defaults may hold).
    pub fn without_spot(self) -> TimelineLook {
        TimelineLook { spot: None, ..self }
    }
}

/// The kinds of items a cluster counts: the colors of its type bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Folder,
    Document,
    Image,
    Code,
    Media,
    Archive,
    Other,
}

/// Number of [`Kind`]s.
pub const KINDS: usize = 7;

impl Kind {
    pub const ALL: [Kind; KINDS] =
        [Kind::Folder, Kind::Document, Kind::Image, Kind::Code, Kind::Media, Kind::Archive, Kind::Other];

    /// The kind of a file of class `class`.
    pub fn of_class(class: FileClass) -> Kind {
        match class {
            FileClass::Document => Kind::Document,
            FileClass::Image => Kind::Image,
            FileClass::Code => Kind::Code,
            FileClass::Audio | FileClass::Video => Kind::Media,
            FileClass::Archive => Kind::Archive,
            FileClass::Binary | FileClass::Other => Kind::Other,
        }
    }

    /// The name in a cluster's tooltip (message id, translated with `t`).
    pub fn label(self) -> &'static str {
        match self {
            Kind::Folder => tr_mark!("timeline.kind_folders"),
            Kind::Document => tr_mark!("timeline.kind_documents"),
            Kind::Image => tr_mark!("timeline.kind_images"),
            Kind::Code => tr_mark!("timeline.kind_code"),
            Kind::Media => tr_mark!("timeline.kind_media"),
            Kind::Archive => tr_mark!("timeline.kind_archives"),
            Kind::Other => tr_mark!("timeline.kind_other"),
        }
    }
}

/// Times before this (1971-01-01) are taken as unknown: a file system's zero date, a reset clock.
pub const PLAUSIBLE_FROM: i64 = 365 * 86_400;
/// Times further in the future than this are taken as wrong.
pub const FUTURE_LIMIT: i64 = 366 * 86_400;

/// Whether `t` is a believable time at `now`; the others go to the "Undated" bucket outside the axis.
pub fn plausible(t: i64, now: i64) -> bool {
    (PLAUSIBLE_FROM..=now + FUTURE_LIMIT).contains(&t)
}
