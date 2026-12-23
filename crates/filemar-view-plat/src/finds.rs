//! The filter's matches in the level. While the filter has text the level keeps every item (the view marks the
//! matches itself, as the FSN view does), the search dog runs ahead from match to match: when the text changes, the
//! matches in the list are selected and the character warps to the first one; in the level a beam of light stands
//! over every object and opening with a match (a stack has one when a file of it matches) and the rest fades. The
//! matches are found once per text and level; a frame only asks.

use super::course::{BuiltFor, Course};
use super::stacks::Exhibits;
use crate::model::{Facing, Level, Placed};
use filemar_fs::listing::{ItemIx, Row};
use filemar_view::list_facts::FindQuery;
use filemar_view::view_cx::{ViewMut, ViewRead};
use std::collections::HashSet;

/// How the filter's search marks an object or an opening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FindMark {
    /// No search: it looks as always.
    Plain,
    /// It matches: a beam of light over it.
    Match,
    /// It does not match: it fades.
    Miss,
}

impl FindMark {
    /// How opaque it is drawn, as a factor of its own opacity.
    pub(crate) fn opacity(self) -> f32 {
        match self {
            FindMark::Plain | FindMark::Match => 1.0,
            FindMark::Miss => MISS_OPACITY,
        }
    }
}

/// A search for another text began.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NewSearch {
    /// The first match in the list's order: the character starts there.
    pub(crate) first: Option<ItemIx>,
}

/// How opaque what does not match is drawn.
const MISS_OPACITY: f32 = 0.35;

/// The filter's matches: in the level (the front items of objects and the folders of openings) and their number among
/// the shown items, with the text and the level they were found for.
#[derive(Default)]
pub(crate) struct Finds {
    in_level: HashSet<ItemIx>,
    count: usize,
    sought: Option<String>,
    built: Option<BuiltFor>,
}

impl Finds {
    /// Finds the matches again when the filter's text or the level changed; returns the search that
    /// began when the text changed (its matches are selected then).
    pub(crate) fn update(&mut self, vcx: &mut ViewMut<'_>, course: &Course, exhibits: &Exhibits) -> Option<NewSearch> {
        let text = match vcx.status().find_query {
            Some(FindQuery::Filter(text)) => Some(text.to_owned()),
            Some(FindQuery::TypeAhead(_)) | None => None,
        };
        let text_changed = self.sought != text;
        if !text_changed && self.built == course.built {
            return None;
        }
        self.sought = text;
        self.built = course.built;
        self.in_level.clear();
        self.count = 0;
        let text = self.sought.as_deref()?;
        let matches = FindQuery::Filter(text).matcher();
        let shown: Vec<ItemIx> = {
            let r = vcx.read();
            let listing = r.core.listing();
            let shown: Vec<ItemIx> =
                r.core.shown().view().iter().copied().filter(|&i| matches(listing.lower(i))).collect();
            let level = &course.level;
            let objects = level
                .objects
                .iter()
                .map(|o| o.item)
                .filter(|&front| exhibits.members(&r, front).iter().any(|&m| matches(listing.lower(m))));
            let folders = level.openings.iter().map(|o| o.item).filter(|&i| matches(listing.lower(i)));
            self.in_level.extend(objects.chain(folders));
            shown
        };
        self.count = shown.len();
        if !text_changed {
            return None;
        }
        let first = shown.first().copied();
        vcx.core.select().exactly(shown);
        Some(NewSearch { first })
    }

    /// Whether the filter has text.
    pub(crate) fn searching(&self) -> bool {
        self.sought.is_some()
    }

    /// Whether the matches are those of the level `course` has now.
    pub(crate) fn fits(&self, course: &Course) -> bool {
        self.built == course.built
    }

    /// The match after (to the right) or before list row `pos` in the list's order, after the last one the first.
    pub(crate) fn beside(&self, level: &Level, pos: Row, way: Facing) -> Option<Placed> {
        let matches = || level.targets().filter(|t| self.in_level.contains(&t.item));
        match way {
            Facing::Right => {
                matches().filter(|t| t.pos > pos).min_by_key(|t| t.pos).or_else(|| matches().min_by_key(|t| t.pos))
            }
            Facing::Left => {
                matches().filter(|t| t.pos < pos).max_by_key(|t| t.pos).or_else(|| matches().max_by_key(|t| t.pos))
            }
        }
    }

    /// How the search marks the object or opening of `item`.
    pub(crate) fn mark(&self, item: ItemIx) -> FindMark {
        match (&self.sought, self.in_level.contains(&item)) {
            (None, _) => FindMark::Plain,
            (Some(_), true) => FindMark::Match,
            (Some(_), false) => FindMark::Miss,
        }
    }

    /// The number of matches among the shown items, for the filter's summary (`None`: no search).
    pub(crate) fn count(&self, vcx: &ViewRead<'_>) -> Option<usize> {
        (vcx.core.mode() == crate::MODE && self.sought.is_some()).then_some(self.count)
    }
}
