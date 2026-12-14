//! What the list shows beside its canvas: the overlays the pane draws on top (the inline rename field,
//! the tooltips of shortened names) and the status bar text of the list ([`FileList::status_text`]).

use super::FileList;
use crate::list::view_states::ViewStates;
use crate::widgets::TextInput;
use filemar_fs::listing::DuplicateEntries;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::geom::{Rect, V2};
use filemar_ui_base::notice::Shown;
use filemar_ui_base::theme::Palette;
use filemar_view::view_roles::ViewTip;
use gpui::{Context, Entity, FocusHandle, SharedString, Window};

/// What the window's status bar shows for the list.
pub(crate) struct StatusText {
    /// "1,234 items  ·  3 selected  ·  2.1 MB  ·  12 GB free".
    pub(crate) main: String,
    /// The last message.
    pub(crate) message: Option<Shown>,
    /// "Compare: 2 only here · 1 newer" while comparing (a click selects the differences).
    pub(crate) compare: Option<String>,
    /// "5 selected in subfolders" while the library's books below the folder are selected (a click shows the
    /// library).
    pub(crate) below: Option<String>,
    /// What a drawn view says of itself: "Timeline: Date created · months" (the date and unit the timeline
    /// shows), the sizes a space view shows.
    pub(crate) view: Option<String>,
    /// "Thumbnails ahead: 120 of 450" while thumbnails are made ahead.
    pub(crate) thumbnails: Option<String>,
    /// "Searching … 120 results · src", "461 results in 9.6 s" while search results are shown.
    pub(crate) search: Option<String>,
}

/// A tooltip over the list: the shown view's own, or the full name of a shortened one.
pub(super) enum Tip {
    View(ViewTip),
    Name { rect: Rect, item: usize, text: SharedString },
}

/// What the pane draws over the list's canvas, in window coordinates.
pub(super) struct Overlays {
    /// Where the list's element starts.
    pub(super) origin: V2,
    /// The list's focus, tracked by the pane's element.
    pub(super) focus: FocusHandle,
    pub(super) tip: Option<Tip>,
    /// The inline rename field: where it goes, the field and the reason its text is no valid name.
    pub(super) rename: Option<(Rect, Entity<TextInput>, Option<&'static str>)>,
}

impl FileList {
    /// Takes the palette of this render, makes a requested rename field and tells the pane what goes over the
    /// canvas.
    pub(super) fn overlays(
        &mut self,
        views: &mut ViewStates,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Overlays {
        self.core.set_palette(p);
        self.ensure_rename_input(window, cx);
        let (origin, tip) = self.read_view(views, |v, vcx| (v.origin(vcx), v.tip(vcx)));
        let tip = tip.map(Tip::View).or_else(|| {
            let (rect, item) =
                self.core.pointer().tip.and_then(|(rect, r)| Some((rect, self.core.content().resolve(r)?)))?;
            let text = self.read_view(views, |v, vcx| v.item_tip(vcx, item));
            Some(Tip::Name { rect, item: item.as_usize(), text })
        });
        let rename =
            self.rename_rect(views).and_then(|rect| Some((rect, self.rename.input()?.clone(), self.rename.problem())));
        Overlays { origin, focus: self.core.focus().clone(), tip, rename }
    }
}

impl FileList {
    /// Status bar text: item count, selection with total size, loading state, free space, compare state, the
    /// timeline's date and unit, the thumbnails made ahead, how far a search is and the last message.
    pub(in crate::list) fn status_text(&self, views: &ViewStates) -> StatusText {
        let mut number = String::new();
        filemar_ui_base::format::thousands(self.core.shown().view().len() as u64, &mut number);
        let mut text = filemar_i18n::tn!("common.items", self.core.shown().view().len(), number);
        if self.is_loading() {
            text.push_str(t("list.loading_suffix"));
        }
        let duplicates = match self.core.shown().duplicates() {
            DuplicateEntries::Hide => self.core.listing().duplicate_entries(),
            DuplicateEntries::Show => 0,
        };
        if duplicates > 0 {
            number.clear();
            filemar_ui_base::format::thousands(duplicates as u64, &mut number);
            text.push_str("  ·  ");
            text.push_str(&filemar_i18n::tn!("list.duplicate_entries_hidden", duplicates, number));
        }
        let count = self.core.sel().count();
        if count > 0 {
            number.clear();
            filemar_ui_base::format::thousands(count as u64, &mut number);
            text.push_str("  ·  ");
            text.push_str(&tf!("list.selected", number));
            let summary = self.selection_summary();
            if summary.files > 0 {
                let mut size = String::new();
                filemar_ui_base::format::size_human(summary.bytes, &mut size);
                text.push_str("  ·  ");
                text.push_str(&size);
            }
        }
        if let Some(disk) = self.browsing.disk() {
            let mut free = String::new();
            filemar_ui_base::format::size_human(disk.free, &mut free);
            text.push_str("  ·  ");
            text.push_str(&tf!("list.free", free));
        }
        let mut compare = String::new();
        self.compare_summary(&mut compare);
        StatusText {
            main: text,
            message: self.browsing.message().cloned(),
            compare: (!compare.is_empty()).then_some(compare),
            below: self.deep_status(),
            view: self.read_view(views, |v, vcx| v.status(vcx)),
            thumbnails: self.ahead.status(),
            search: self.search_status(),
        }
    }
}
