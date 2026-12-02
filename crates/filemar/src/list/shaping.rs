//! Building the shown items from the sorted order: hidden items, the filter (with the subfolders a view keeps),
//! the compare chips and the tag chip, in this order. No GPUI; the parts hand over what each stage needs. The groups
//! come after these stages, apart from them: `Grouping` writes its rows for exactly the items that stay.

use crate::list::annotations::{CompareShow, TagMasks};
use filemar_core::tags::TagMask;
use filemar_fs::compare::{self, CompareCounts, CompareMark};
use filemar_fs::listing::{Filter, ItemIx, ItemVec, Listing};
use filemar_view::core::IndexStamp;
use std::collections::HashSet;

/// What the stages after the sort need, handed over by the parts that own it.
pub(in crate::list) struct ShapeInputs<'a> {
    pub(in crate::list) show_hidden: bool,
    pub(in crate::list) filter: Option<Filter>,
    /// Subfolders kept while filtering (a view's matches below them); empty without a filter.
    pub(in crate::list) deep: HashSet<String>,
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
    /// The chip's bit; 0 for a tag beyond the shown ones (nothing stays).
    pub(in crate::list) bit: TagMask,
    pub(in crate::list) masks: &'a TagMasks,
    pub(in crate::list) stamp: IndexStamp,
}

/// Builds `view` from the sorted `order`. Returns the compare totals before the chips hid items.
pub(in crate::list) fn shape(
    listing: &Listing,
    order: &[ItemIx],
    i: &ShapeInputs<'_>,
    view: &mut Vec<ItemIx>,
) -> Option<CompareCounts> {
    let kept = |ix: ItemIx| !i.deep.is_empty() && listing[ix].is_dir() && i.deep.contains(listing.name(ix));
    filemar_fs::listing::shown_order(listing, order, i.show_hidden, i.filter.as_ref(), kept, view);
    let counts = i.compare.as_ref().map(|c| {
        let counts = compare::counts(c.marks, view);
        view.retain(|&ix| c.show.keeps(c.marks.get(ix).copied()));
        counts
    });
    if let Some(t) = &i.tag {
        view.retain(|&ix| t.bit != 0 && t.masks.mask_of(ix, t.stamp) & t.bit != 0);
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_fs::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ItemMeta, QuickFilter};

    const DIR: u32 = ATTR_DIRECTORY;
    const HIDDEN: u32 = ATTR_HIDDEN;

    fn listing(items: &[(&str, u32)]) -> Listing {
        let mut l = Listing::with_capacity(items.len());
        for &(name, attrs) in items {
            l.push_str(name, ItemMeta { attrs, ..Default::default() });
        }
        l
    }

    fn inputs<'a>() -> ShapeInputs<'a> {
        ShapeInputs { show_hidden: true, filter: None, deep: HashSet::new(), compare: None, tag: None }
    }

    fn filter(l: &Listing, text: &str) -> Option<Filter> {
        Some(Filter::new(l, text, &QuickFilter::default()))
    }

    fn run(l: &Listing, i: &ShapeInputs<'_>) -> (Vec<String>, Option<CompareCounts>) {
        let order: Vec<ItemIx> = l.ixs().collect();
        let mut view = vec![ItemIx::from_usize(99)];
        let counts = shape(l, &order, i, &mut view);
        (view.into_iter().map(|ix| l.name(ix).to_owned()).collect(), counts)
    }

    fn names(l: &Listing, i: &ShapeInputs<'_>) -> Vec<String> {
        run(l, i).0
    }

    #[test]
    fn hidden_items_stay_only_when_shown() {
        let l = listing(&[("a", 0), (".h", HIDDEN), ("b", 0)]);
        assert_eq!(names(&l, &inputs()), ["a", ".h", "b"]);
        let i = ShapeInputs { show_hidden: false, ..inputs() };
        assert_eq!(names(&l, &i), ["a", "b"]);
    }

    #[test]
    fn filter_keeps_matches_and_deep_subfolders() {
        let l = listing(&[("photo.jpg", 0), ("notes.txt", 0), ("trip", DIR), ("work", DIR)]);
        let i = ShapeInputs { filter: filter(&l, "jpg"), ..inputs() };
        assert_eq!(names(&l, &i), ["photo.jpg"]);
        let deep = HashSet::from(["trip".to_owned(), "notes.txt".to_owned()]);
        let i = ShapeInputs { filter: filter(&l, "jpg"), deep, ..inputs() };
        // Only folders are kept for their matches below them.
        assert_eq!(names(&l, &i), ["photo.jpg", "trip"]);
    }

    #[test]
    fn compare_counts_before_the_chips_hide() {
        let l = listing(&[("a", 0), ("b", 0), ("c", 0)]);
        let marks = ItemVec::from_vec(vec![CompareMark::Same, CompareMark::Newer, CompareMark::OnlyHere]);
        let show = CompareShow { only: [false, true, false, false], hide_same: false };
        let i = ShapeInputs { compare: Some(CompareStage { show, marks: &marks }), ..inputs() };
        let (shown, counts) = run(&l, &i);
        assert_eq!(shown, ["b"]);
        let counts = counts.unwrap();
        assert_eq!((counts.same, counts.newer, counts.only_here), (1, 1, 1));
        assert_eq!(run(&l, &inputs()).1, None);
    }

    #[test]
    fn items_without_mark_stay_with_active_chips() {
        let l = listing(&[("a", 0), ("b", 0), ("new", 0)]);
        // Marks for the first two items only: `new` came after the comparison.
        let marks = ItemVec::from_vec(vec![CompareMark::Same, CompareMark::Older]);
        let show = CompareShow { only: [false; 4], hide_same: true };
        let i = ShapeInputs { compare: Some(CompareStage { show, marks: &marks }), ..inputs() };
        assert_eq!(names(&l, &i), ["b", "new"]);
    }

    #[test]
    fn tag_chip_keeps_only_tagged_items() {
        let l = listing(&[("a", 0), ("b", 0), ("c", 0)]);
        let stamp = IndexStamp { load: 1, epoch: 2 };
        let masks = TagMasks::for_test(stamp, &[(ItemIx::from_usize(0), 0b01), (ItemIx::from_usize(2), 0b10)]);
        let i = ShapeInputs { tag: Some(TagStage { bit: 0b10, masks: &masks, stamp }), ..inputs() };
        assert_eq!(names(&l, &i), ["c"]);
        let i = ShapeInputs { tag: Some(TagStage { bit: 0, masks: &masks, stamp }), ..inputs() };
        assert!(names(&l, &i).is_empty());
        // Tags read for other items keep nothing.
        let other = IndexStamp { load: 1, epoch: 3 };
        let i = ShapeInputs { tag: Some(TagStage { bit: 0b10, masks: &masks, stamp: other }), ..inputs() };
        assert!(names(&l, &i).is_empty());
    }

    #[test]
    fn filtered_items_do_not_count_in_the_compare_totals() {
        let l = listing(&[("keep.txt", 0), ("drop.bin", 0), ("also.txt", 0)]);
        let marks = ItemVec::from_vec(vec![CompareMark::Newer, CompareMark::Newer, CompareMark::Same]);
        let show = CompareShow { only: [false, true, false, false], hide_same: false };
        let i =
            ShapeInputs { filter: filter(&l, "txt"), compare: Some(CompareStage { show, marks: &marks }), ..inputs() };
        let (shown, counts) = run(&l, &i);
        assert_eq!(shown, ["keep.txt"]);
        let counts = counts.unwrap();
        assert_eq!((counts.newer, counts.same), (1, 1));
    }
}
