//! Compare marks of the two lists (View → Compare the two lists): a colored bar at each item that differs from
//! the other list's folder, items that are the same faded, totals in the status bar, and "Select differences".

use super::FileList;
use super::geom::{Rect, v2};
use super::text::Painter;
use crate::theme::{Palette, metrics as m};
use filemar_core::compare::{self, CompareMark};
use filemar_core::listing::Listing;
use gpui::Rgba;

impl FileList {
    /// Changes whenever other items are shown (navigation, reload, watcher changes, sorting, filtering).
    pub fn listing_version(&self) -> (u64, u64) {
        (self.load_generation, self.view_version)
    }

    pub fn listing(&self) -> &Listing {
        &self.listing
    }

    /// Sets (or with `None` removes) the compare marks, indexed like the listing.
    pub fn set_compare(&mut self, marks: Option<Vec<CompareMark>>, cx: &mut gpui::Context<Self>) {
        self.compare = marks;
        self.compare_version += 1;
        cx.notify();
    }

    pub fn is_comparing(&self) -> bool {
        self.compare.is_some()
    }

    pub(super) fn compare_mark(&self, item: u32) -> Option<CompareMark> {
        self.compare.as_ref()?.get(item as usize).copied()
    }

    /// Selects the items that are only here, newer or different (the ones to copy to the other list).
    pub fn select_differences(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(marks) = &self.compare else { return };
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
        let Some(marks) = &self.compare else { return };
        let c = compare::counts(marks, &self.view);
        out.push_str("  ·  ");
        let parts = [
            (c.only_here, filemar_core::tf!("{} only here", c.only_here)),
            (c.newer, filemar_core::tf!("{} newer", c.newer)),
            (c.older, filemar_core::tf!("{} older", c.older)),
            (c.different, filemar_core::tf!("{} different", c.different)),
        ];
        let shown: Vec<&str> = parts.iter().filter(|(n, _)| *n > 0).map(|(_, s)| s.as_str()).collect();
        if shown.is_empty() {
            out.push_str(filemar_core::i18n::t("Compare: same contents"));
        } else {
            out.push_str(&filemar_core::tf!("Compare: {}", shown.join(" · ")));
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
