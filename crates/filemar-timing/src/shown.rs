//! The list's model since M7a0 (fs `listing::shown`): the shown order's rebuild and the selection's changes. Behind
//! the default feature `shown`, so this tool's source also builds against the libraries of the commits before M7a0
//! (`--no-default-features`), and their timing is made with the same source as the newer commits'.

use crate::measure::Bench;
use filemar_fs::listing::{Filter, ItemIx, Listing, QuickFilter, Selection, shown_order};

/// The shown order and the selection over the listing `l` sorted as `sorted`.
pub(crate) fn run(b: &mut Bench, l: &Listing, sorted: &[ItemIx]) {
    // The shown order as the list rebuilds it: hidden items out, the filter "re".
    let size = l.len();
    let none = QuickFilter::default();
    let filter = Filter::new(l, "re", &none);
    b.time(
        "shown order",
        size,
        || Vec::with_capacity(sorted.len()),
        |mut shown: Vec<ItemIx>| {
            shown_order(l, sorted, false, Some(&filter), |_| false, &mut shown);
            shown
        },
    );
    selection(b, l, sorted);
}

/// The selection's changes over the shown order (all items): select all, a Shift range over the middle half, invert,
/// and keeping only the shown items after a filter left every other one out.
fn selection(b: &mut Bench, l: &Listing, shown: &[ItemIx]) {
    let size = l.len();
    let empty = || {
        let mut sel = Selection::default();
        sel.reset(l.len());
        sel
    };
    b.time("select all", size, empty, |mut sel| {
        sel.select_all(shown);
        sel
    });
    let (from, to) = (shown.len() / 4, shown.len() * 3 / 4);
    b.time(
        "select range",
        size,
        || {
            let mut sel = empty();
            sel.select_only(shown[from]);
            sel
        },
        |mut sel| {
            sel.select_range(shown, to, false);
            sel
        },
    );
    let half = || {
        let mut sel = empty();
        shown.iter().step_by(2).for_each(|&i| sel.set(i, true));
        sel
    };
    b.time("select invert", size, half, |mut sel| {
        sel.invert(shown);
        sel
    });
    let filtered: Vec<ItemIx> = shown.iter().copied().skip(1).step_by(2).collect();
    b.time(
        "selection keep shown",
        size,
        || {
            let mut sel = empty();
            sel.select_all(shown);
            sel
        },
        |mut sel| {
            sel.keep_only(&filtered);
            sel
        },
    );
}
