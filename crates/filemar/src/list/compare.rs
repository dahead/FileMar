//! Compare marks of the two lists (View → Compare the two lists): a colored bar at each item that differs from
//! the other list's folder, items that are the same faded, totals in the status bar, and "Select differences".

use super::FileList;
use super::content::ListingStamp;
use super::geom::{Rect, v2};
use super::text::Painter;
use crate::theme::{Palette, metrics as m};
use filemar_core::compare::CompareMark;
use gpui::Rgba;

/// The compare marks of a list and the listing they were computed from.
#[derive(Default)]
pub(super) struct Marks {
    marks: Option<(ListingStamp, Vec<CompareMark>)>,
    /// Bumped whenever marks are set or removed (status bar, bars).
    pub(super) version: u64,
}

impl FileList {
    /// Sets (or with `None` removes) the compare marks, computed from the listing `stamp` describes.
    pub fn set_compare(&mut self, marks: Option<(ListingStamp, Vec<CompareMark>)>, cx: &mut gpui::Context<Self>) {
        self.compare.marks = marks;
        self.compare.version += 1;
        cx.notify();
    }

    /// The marks, while their item indices still mean the shown items (a change in place keeps them until new
    /// marks arrive, so nothing flickers; another folder or a re-read with other names drops them).
    pub(super) fn marks(&self) -> Option<&[CompareMark]> {
        let (stamp, marks) = self.compare.marks.as_ref()?;
        stamp.same_indices(self.listing_stamp()).then_some(marks.as_slice())
    }

    pub fn is_comparing(&self) -> bool {
        self.marks().is_some()
    }

    /// Items added after the marks were computed have none until the next comparison.
    pub(super) fn compare_mark(&self, item: u32) -> Option<CompareMark> {
        self.marks()?.get(item as usize).copied()
    }

    /// Selects the items that are only here, newer or different (the ones to copy to the other list).
    pub fn select_differences(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(marks) = self.marks() else { return };
        let items: Vec<u32> =
            self.view.iter().copied().filter(|&i| marks.get(i as usize).is_some_and(|k| k.differs())).collect();
        self.sel.clear();
        for item in items {
            self.sel.set(item, true);
        }
        cx.notify();
    }

    /// "Compare: 2 only here · 1 newer" for the status bar, or "Compare: same contents".
    pub(super) fn compare_summary(&self, out: &mut String) {
        let Some(c) = self.compare_counts() else { return };
        out.push_str("  ·  ");
        let parts = [
            (c.only_here, filemar_core::tf!("list.only_here", c.only_here)),
            (c.newer, filemar_core::tf!("list.newer", c.newer)),
            (c.older, filemar_core::tf!("list.older", c.older)),
            (c.different, filemar_core::tf!("list.different", c.different)),
        ];
        let shown: Vec<&str> = parts.iter().filter(|(n, _)| *n > 0).map(|(_, s)| s.as_str()).collect();
        if shown.is_empty() {
            out.push_str(filemar_core::i18n::t("list.compare_same_contents"));
        } else {
            out.push_str(&filemar_core::tf!("list.compare", shown.join(" · ")));
        }
    }
}

/// Color of a compare mark (none for items that are the same).
pub(super) fn color(mark: CompareMark, p: &Palette) -> Option<Rgba> {
    match mark {
        CompareMark::Same => None,
        CompareMark::OnlyHere => Some(gpui::rgb(0x3CA05A)),
        CompareMark::Newer => Some(p.accent),
        CompareMark::Older => Some(p.text_tertiary),
        CompareMark::Different => Some(gpui::rgb(0xD29922)),
    }
}

/// The bar at the left edge of an item that differs.
pub(super) fn bar(painter: &mut Painter, rect: Rect, mark: Option<CompareMark>, p: &Palette) {
    let Some(color) = mark.and_then(|k| color(k, p)) else { return };
    let r = Rect::from_min_max(v2(rect.left() + 1.0, rect.top() + 4.0), v2(rect.left() + 4.0, rect.bottom() - 4.0));
    painter.rect(r, m::RADIUS_CONTROL as f32 / 2.0, color);
}
