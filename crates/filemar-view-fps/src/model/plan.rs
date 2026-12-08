//! A folder's rooms: a folder with at most [`ROOM_MAX`] items is one room; a larger one gets a hall with up to
//! [`FAN`] wing doors, each wing a room or again a hall, so no room is ever larger than a few screenfuls of walking.
//! Wings split the items in the view's order, so each holds a stretch of names (or of a sort's values).

use std::ops::Range;

/// The most items (doors and files) one room holds.
pub(crate) const ROOM_MAX: usize = 120;
/// The most wing doors of one hall.
pub(crate) const FAN: usize = 16;

/// A wing of a folder's plan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct WingId(u16);

impl WingId {
    /// The hall the player enters a folder through.
    pub(crate) const HALL: WingId = WingId(0);
}

/// A wing: the items it holds (positions in the view's order), the wing it hangs from and its own wings.
#[derive(Clone, Debug)]
pub(crate) struct Wing {
    pub parent: Option<WingId>,
    pub range: Range<usize>,
    pub children: Vec<WingId>,
}

/// A folder's rooms, the hall first.
#[derive(Clone, Debug, Default)]
pub(crate) struct Plan {
    wings: Vec<Wing>,
}

impl std::ops::Index<WingId> for Plan {
    type Output = Wing;

    fn index(&self, wing: WingId) -> &Wing {
        &self.wings[usize::from(wing.0)]
    }
}

impl Plan {
    /// Whether the plan has wing `wing` (a plan made for fewer items has fewer wings).
    pub(crate) fn holds(&self, wing: WingId) -> bool {
        usize::from(wing.0) < self.wings.len()
    }

    /// The room (wing without wings of its own) that holds view position `pos`.
    pub(crate) fn leaf_of(&self, pos: usize) -> WingId {
        let mut w = WingId::HALL;
        loop {
            match self[w].children.iter().find(|&&c| self[c].range.contains(&pos)) {
                Some(&c) => w = c,
                None => return w,
            }
        }
    }
}

/// Splits `n` items into wings.
pub(crate) fn plan(n: usize) -> Plan {
    let mut plan = Plan { wings: Vec::new() };
    split(&mut plan, 0..n, None);
    plan
}

fn split(plan: &mut Plan, range: Range<usize>, parent: Option<WingId>) -> WingId {
    let index = WingId(plan.wings.len() as u16);
    plan.wings.push(Wing { parent, range: range.clone(), children: Vec::new() });
    let len = range.len();
    if len <= ROOM_MAX {
        return index;
    }
    // Each wing below holds at most `cap` items: rooms as full as they can be, no level more than needed.
    let mut cap = ROOM_MAX;
    while cap * FAN < len {
        cap *= FAN;
    }
    let parts = len.div_ceil(cap);
    let mut children = Vec::with_capacity(parts);
    for k in 0..parts {
        let (a, b) = (range.start + len * k / parts, range.start + len * (k + 1) / parts);
        children.push(split(plan, a..b, Some(index)));
    }
    plan.wings[usize::from(index.0)].children = children;
    index
}

/// The fewest characters a guide word keeps.
pub(crate) const GUIDE_MIN: usize = 6;

/// The shortest start of `name` that tells it apart from `other` (one character more than they share, but at least
/// [`GUIDE_MIN`] characters), at most `max` characters; like the guide words at the top of a dictionary page.
pub(crate) fn guide_word(name: &str, other: Option<&str>, max: usize) -> String {
    let shared =
        other.map_or(0, |o| name.chars().zip(o.chars()).take_while(|(a, b)| a.eq_ignore_ascii_case(b)).count());
    let keep = (shared + 1).max(GUIDE_MIN).min(max.max(1));
    let mut out: String = name.chars().take(keep).collect();
    if name.chars().count() > keep {
        out.push('…');
    }
    out
}
