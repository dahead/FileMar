//! Compare marks of the two lists (View → Compare the two lists): a colored bar and a symbol on the icon at each
//! item that differs from the other list's folder, items that are the same faded, totals in the status bar, and
//! "Select differences".

use super::FileList;
use super::content::ListingStamp;
use super::geom::{Rect, V2, v2};
use super::text::Painter;
use crate::theme::{Palette, metrics as m};
use filemar_core::compare::{self, CompareCounts, CompareMark};
use filemar_core::listing::ItemIx;
use gpui::Rgba;

/// The compare marks of a list and the listing they were computed from.
#[derive(Default)]
pub(super) struct Marks {
    marks: Option<(ListingStamp, Vec<CompareMark>)>,
    /// Content mode: files compared byte by byte so far, of how many.
    progress: Option<(usize, usize)>,
    /// Which marked items are shown (the compare chips).
    show: CompareShow,
    /// Totals before `show` hid items (`None` while it hides nothing).
    filtered: Option<CompareCounts>,
    /// Bumped whenever marks or progress change (status bar, bars).
    pub(super) version: u64,
}

/// The marks the compare chips filter by, in chip order.
pub const FILTER_MARKS: [CompareMark; 4] =
    [CompareMark::OnlyHere, CompareMark::Newer, CompareMark::Older, CompareMark::Different];

/// Which items a list shows while comparing: with marks chosen only those, and without same items when asked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompareShow {
    /// Chosen marks, by index in [`FILTER_MARKS`] (none chosen: every mark).
    pub only: [bool; 4],
    pub hide_same: bool,
}

impl CompareShow {
    pub fn is_active(self) -> bool {
        self.hide_same || self.only.contains(&true)
    }

    /// Items without a mark (added after the comparison) stay shown until the next one.
    fn keeps(self, mark: Option<CompareMark>) -> bool {
        let chosen = self.only.contains(&true);
        match mark {
            None => true,
            Some(CompareMark::Same) => !self.hide_same && !chosen,
            Some(m) => !chosen || FILTER_MARKS.iter().zip(self.only).any(|(&k, on)| on && k == m),
        }
    }
}

impl Marks {
    /// The marks, if they were made for the items of `stamp` (same indices).
    pub(super) fn valid(&self, stamp: ListingStamp) -> Option<&[CompareMark]> {
        let (made, marks) = self.marks.as_ref()?;
        made.same_indices(stamp).then_some(marks.as_slice())
    }
}

impl FileList {
    /// Sets (or with `None` removes, which also shows every item again) the compare marks, computed from the
    /// listing `stamp` describes.
    pub fn set_compare(&mut self, marks: Option<(ListingStamp, Vec<CompareMark>)>, cx: &mut gpui::Context<Self>) {
        let filtering = self.compare.show.is_active();
        if marks.is_none() {
            self.compare.show = CompareShow::default();
        }
        self.compare.marks = marks;
        self.compare.version += 1;
        if self.core.sort.key == filemar_core::listing::sort::SortKey::Compare {
            self.resort();
        } else if filtering {
            self.rebuild_view();
        }
        cx.notify();
    }

    /// Sort ranks of the marks by item index while sorted by them (else empty: sorting by them is by name).
    pub(super) fn compare_ranks(&self) -> Vec<u64> {
        if self.core.sort.key != filemar_core::listing::sort::SortKey::Compare {
            return Vec::new();
        }
        self.marks().map(|marks| marks.iter().map(|m| u64::from(m.rank())).collect()).unwrap_or_default()
    }

    pub fn compare_show(&self) -> CompareShow {
        self.compare.show
    }

    /// Shows only the items `show` keeps (the compare chips).
    pub fn set_compare_show(&mut self, show: CompareShow, cx: &mut gpui::Context<Self>) {
        if self.compare.show != show {
            self.compare.show = show;
            self.compare.version += 1;
            self.rebuild_view();
            cx.notify();
        }
    }

    /// Part of building the shown items: drops what the compare chips hide, counting the marks before.
    pub(super) fn apply_compare_filter(&mut self) {
        self.compare.filtered = None;
        let show = self.compare.show;
        if !show.is_active() {
            return;
        }
        let now = self.listing_stamp();
        let Some((_, marks)) = self.compare.marks.as_ref().filter(|(stamp, _)| stamp.same_indices(now)) else {
            return;
        };
        self.compare.filtered = Some(compare::counts(marks, self.core.view()));
        self.core.view_mut().retain(|&i| show.keeps(marks.get(i.as_usize()).copied()));
    }

    /// The totals before the compare chips hid items (they show the counts of what they hide too).
    pub(super) fn compare_filtered_counts(&self) -> Option<CompareCounts> {
        self.compare.filtered
    }

    /// Totals of the marks over the shown items, for the compare chips.
    pub fn compare_totals(&self) -> Option<CompareCounts> {
        self.compare_counts()
    }

    /// `(done, total)` of a running byte comparison.
    pub fn compare_progress(&self) -> Option<(usize, usize)> {
        self.compare.progress
    }

    /// Shows how far the byte comparison is (`None` when it is not running).
    pub fn set_compare_progress(&mut self, progress: Option<(usize, usize)>, cx: &mut gpui::Context<Self>) {
        if self.compare.progress != progress {
            self.compare.progress = progress;
            self.compare.version += 1;
            cx.notify();
        }
    }

    /// The shown folder when its files can be read directly (not in an archive, a virtual folder or search
    /// results): what the folder watcher and the byte comparison work on.
    pub fn plain_folder(&self) -> Option<&std::path::Path> {
        let f = &self.core.folder;
        let plain = !f.as_os_str().is_empty()
            && !crate::archive::in_archive(f)
            && !filemar_core::virtual_folder::is_virtual(f)
            && !filemar_core::remote::is_remote(f)
            && self.search.is_none();
        plain.then_some(f.as_path())
    }

    /// The marks, while their item indices still mean the shown items (a change in place keeps them until new
    /// marks arrive, so nothing flickers; another folder or a re-read with other names drops them).
    pub(super) fn marks(&self) -> Option<&[CompareMark]> {
        self.info().compare_marks(&self.core)
    }

    pub fn is_comparing(&self) -> bool {
        self.marks().is_some()
    }

    /// Items added after the marks were computed have none until the next comparison.
    pub(super) fn compare_mark(&self, item: ItemIx) -> Option<CompareMark> {
        self.marks()?.get(item.as_usize()).copied()
    }

    /// Selects the next (`forward`) or previous shown item that differs from the other list, counted from the cursor
    /// (from the start or end without one), and scrolls it into view; says so in the status bar when there is none.
    pub fn go_to_difference(&mut self, forward: bool, cx: &mut gpui::Context<Self>) {
        let Some(marks) = self.marks() else { return };
        let differs = |r: &usize| marks.get(self.core.view()[*r].as_usize()).is_some_and(|&k| k != CompareMark::Same);
        let at = self.core.sel.cursor.and_then(|item| super::selection::row_of(self.core.view(), item));
        let found = if forward {
            (at.map_or(0, |r| r + 1)..self.core.view().len()).find(differs)
        } else {
            (0..at.unwrap_or(self.core.view().len())).rev().find(differs)
        };
        match found {
            Some(row) => {
                let item = self.core.view()[row];
                self.core.sel.select_only(item);
                self.core.scroll.to_item = Some(item);
                self.core.keyboard_focus = true;
                cx.notify();
            }
            None => self.show_message(filemar_core::i18n::t("list.no_more_differences").to_owned(), false, cx),
        }
    }

    /// This folder's subfolder called `name` (the case as the platform's paths compare), for navigating together.
    pub fn subfolder_named(&self, name: &str, case: filemar_core::paths::PathCase) -> Option<std::path::PathBuf> {
        let l = &self.core.listing;
        let i = l.ixs().find(|&i| l[i].is_dir() && !l[i].is_removed() && case.eq(l.name(i), name))?;
        Some(self.core.folder.join(l.os_name(i)))
    }

    /// Paths of the shown items worth copying to the other side (only here, newer, different).
    pub fn difference_paths(&self) -> Vec<std::path::PathBuf> {
        let Some(marks) = self.marks() else { return Vec::new() };
        let differs = |i: &ItemIx| marks.get(i.as_usize()).is_some_and(|k| k.differs());
        self.core.view().iter().copied().filter(differs).map(|i| self.item_path(i)).collect()
    }

    /// Selects the items that are only here, newer or different (the ones to copy to the other list).
    pub fn select_differences(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(marks) = self.marks() else { return };
        let items: Vec<ItemIx> = self
            .core
            .view()
            .iter()
            .copied()
            .filter(|&i| marks.get(i.as_usize()).is_some_and(|k| k.differs()))
            .collect();
        self.core.sel.clear();
        for item in items {
            self.core.sel.set(item, true);
        }
        cx.notify();
    }

    /// "Compare: 2 only here · 1 newer" for the status bar, or "Compare: same contents".
    pub(super) fn compare_summary(&self, out: &mut String) {
        let progress =
            self.compare.progress.map(|(done, total)| filemar_core::tf!("list.compare_contents", done, total));
        let Some(c) = self.compare_counts() else {
            if let Some(progress) = progress {
                out.push_str(&filemar_core::tf!("list.compare", progress));
            }
            return;
        };
        let parts = [
            (c.only_here, filemar_core::tf!("list.only_here", c.only_here)),
            (c.newer, filemar_core::tf!("list.newer", c.newer)),
            (c.older, filemar_core::tf!("list.older", c.older)),
            (c.different, filemar_core::tf!("list.different", c.different)),
        ];
        let mut shown: Vec<&str> = parts.iter().filter(|(n, _)| *n > 0).map(|(_, s)| s.as_str()).collect();
        shown.extend(progress.as_deref());
        if shown.is_empty() {
            out.push_str(filemar_core::i18n::t("list.compare_same_contents"));
        } else {
            out.push_str(&filemar_core::tf!("list.compare", shown.join(" · ")));
        }
    }
}

/// The compare column's text of a mark.
pub(super) fn mark_text(mark: CompareMark) -> &'static str {
    filemar_core::i18n::t(match mark {
        CompareMark::Same => filemar_core::tr_mark!("list.mark_same"),
        CompareMark::OnlyHere => filemar_core::tr_mark!("list.mark_only_here"),
        CompareMark::Newer => filemar_core::tr_mark!("list.mark_newer"),
        CompareMark::Older => filemar_core::tr_mark!("list.mark_older"),
        CompareMark::Different => filemar_core::tr_mark!("list.mark_different"),
    })
}

/// Color of a compare mark (none for items that are the same).
pub fn color(mark: CompareMark, p: &Palette) -> Option<Rgba> {
    match mark {
        CompareMark::Same => None,
        CompareMark::OnlyHere => Some(p.success),
        CompareMark::Newer => Some(p.accent),
        CompareMark::Older => Some(p.text_tertiary),
        CompareMark::Different => Some(p.caution),
    }
}

/// The bar at the left edge of an item that differs.
pub(super) fn bar(painter: &mut Painter, rect: Rect, mark: Option<CompareMark>, p: &Palette) {
    let Some(color) = mark.and_then(|k| color(k, p)) else { return };
    let r = Rect::from_min_max(v2(rect.left() + 1.0, rect.top() + 4.0), v2(rect.left() + 4.0, rect.bottom() - 4.0));
    painter.rect(r, m::RADIUS_CONTROL as f32 / 2.0, color);
}

/// The mark as a symbol at the upper right corner of the icon in `icon`, so it reads without telling colors
/// apart: `+` only here, an arrow up / down for newer / older, `≠` different (the lower corners hold the link and
/// unreachable marks).
pub(super) fn badge(painter: &mut Painter, icon: Rect, mark: Option<CompareMark>, p: &Palette) {
    let Some((mark, fill)) = mark.and_then(|k| Some((k, color(k, p)?))) else { return };
    let r = (icon.width() * 0.28).clamp(5.0, 10.0);
    let c = V2 { x: icon.max.x - r * 0.8, y: icon.min.y + r * 0.8 };
    painter.circle_filled(c, r + 1.0, p.content);
    painter.circle_filled(c, r, fill);
    let luma = 0.299 * fill.r + 0.587 * fill.g + 0.114 * fill.b;
    let ink: Rgba = if luma > 0.6 { gpui::rgb(0x1A1A1A) } else { gpui::white().into() };
    let (d, w) = (r * 0.5, (r / 4.0).max(1.2));
    match mark {
        CompareMark::Same => {}
        CompareMark::OnlyHere => {
            painter.polyline(&[c - v2(d, 0.0), c + v2(d, 0.0)], w, ink);
            painter.polyline(&[c - v2(0.0, d), c + v2(0.0, d)], w, ink);
        }
        CompareMark::Newer => {
            painter.polyline(&[c + v2(-d, d * 0.5), c - v2(0.0, d * 0.6), c + v2(d, d * 0.5)], w, ink)
        }
        CompareMark::Older => {
            painter.polyline(&[c - v2(d, d * 0.5), c + v2(0.0, d * 0.6), c + v2(d, -d * 0.5)], w, ink)
        }
        CompareMark::Different => {
            // Thin lines: three strokes in a small circle.
            let (gap, thin) = (d * 0.5, (w * 0.75).max(1.0));
            painter.polyline(&[c - v2(d, gap), c + v2(d, -gap)], thin, ink);
            painter.polyline(&[c + v2(-d, gap), c + v2(d, gap)], thin, ink);
            painter.polyline(&[c + v2(-d * 0.35, d * 1.1), c + v2(d * 0.35, -d * 1.1)], thin, ink);
        }
    }
}
