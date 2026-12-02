//! A folder's rooms: a folder with at most [`ROOM_MAX`] items is one room; a larger one gets a hall with up to
//! [`FAN`] wing doors, each wing a room or again a hall, so no room is ever larger than a few screenfuls of walking.
//! Wings split the items in the view's order, so each holds a stretch of names (or of a sort's values).

use std::ops::Range;

/// The most items (doors and files) one room holds.
pub(crate) const ROOM_MAX: usize = 120;
/// The most wing doors of one hall.
pub(crate) const FAN: usize = 16;

/// A wing: the items it holds (positions in the view's order), the wing it hangs from and its own wings.
#[derive(Clone, Debug)]
pub(crate) struct Wing {
    pub parent: Option<u16>,
    pub range: Range<usize>,
    pub children: Vec<u16>,
}

/// A folder's rooms: wing 0 is the hall the player enters.
#[derive(Clone, Debug, Default)]
pub(crate) struct Plan {
    pub wings: Vec<Wing>,
}

impl Plan {
    /// The room (wing without wings of its own) that holds view position `pos`.
    pub(crate) fn leaf_of(&self, pos: usize) -> u16 {
        let mut w = 0u16;
        loop {
            let wing = &self.wings[w as usize];
            match wing.children.iter().find(|&&c| self.wings[c as usize].range.contains(&pos)) {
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

fn split(plan: &mut Plan, range: Range<usize>, parent: Option<u16>) -> u16 {
    let index = plan.wings.len() as u16;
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
    plan.wings[index as usize].children = children;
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
