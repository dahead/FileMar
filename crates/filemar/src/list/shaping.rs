//! Building the shown items from the sorted order: hidden items and duplicate entries, the filter (with the subfolders a view keeps),
//! the compare chips and the tag chip, in this order. No GPUI; the parts hand over what each stage needs. The groups
//! come after these stages, apart from them: `Grouping` writes its rows for exactly the items that stay.

use crate::list::annotations::{CompareShow, TagSets};
use filemar_fs::compare::{self, CompareCounts, CompareMark};
use filemar_fs::listing::{Filter, ItemIx, ItemVec, Listing, Visibility};
use filemar_fs::tags::TagBit;
use filemar_view::core::IndexStamp;
use std::collections::HashSet;
use std::ffi::OsString;

/// What the stages after the sort need, handed over by the parts that own it.
pub(in crate::list) struct ShapeInputs<'a> {
    pub(in crate::list) visibility: Visibility,
    pub(in crate::list) filter: Option<Filter>,
    /// Subfolders kept while filtering (a view's matches below them); empty without a filter.
    pub(in crate::list) deep: HashSet<OsString>,
    /// The compare chips with valid marks; `None` while they hide nothing.
    pub(in crate::list) compare: Option<CompareStage<'a>>,
    /// The tag chip; `None` without one.
    pub(in crate::list) tag: Option<TagStage<'a>>,
}

/// The compare chips' stage: which marked items they keep.
pub(in crate::list) struct CompareStage<'a> {
    pub(in crate::list) show: CompareShow,
    pub(in crate::list) marks: &'a ItemVec<CompareMark>,
}

/// The tag chip's stage: only items carrying its tag stay (items whose tags are not read yet neither).
pub(in crate::list) struct TagStage<'a> {
    /// The chip's bit; `None` for a tag beyond the shown ones (nothing stays).
    pub(in crate::list) bit: Option<TagBit>,
    pub(in crate::list) sets: &'a TagSets,
    pub(in crate::list) stamp: IndexStamp,
}

/// Builds `view` from the sorted `order`. Returns the compare totals before the chips hid items.
pub(in crate::list) fn shape(
    listing: &Listing,
    order: &[ItemIx],
    i: &ShapeInputs<'_>,
    view: &mut Vec<ItemIx>,
) -> Option<CompareCounts> {
    let kept = |ix: ItemIx| !i.deep.is_empty() && listing[ix].is_dir() && i.deep.contains(listing.os_name(ix));
    filemar_fs::listing::shown_order(listing, order, i.visibility, i.filter.as_ref(), kept, view);
    let counts = i.compare.as_ref().map(|c| {
        let counts = compare::counts(c.marks, view);
        view.retain(|&ix| c.show.keeps(c.marks.get(ix).copied()));
        counts
    });
    if let Some(t) = &i.tag {
        view.retain(|&ix| t.bit.is_some_and(|bit| t.sets.set_of(ix, t.stamp).contains(bit)));
    }
    counts
}
