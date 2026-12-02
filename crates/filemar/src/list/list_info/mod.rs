//! What the views may read of the list beyond [`ListCore`]: where items lie, their names and marks, the search box's
//! filter, messages. [`ListInfo`] borrows these parts of [`FileList`] for one view call; its fields are private, so a
//! view reads them only through the named methods, never as whole structs.

use super::annotations::Annotations;
use super::browsing::Browsing;
use super::finding::Finding;
use super::{FileList, Scope, interaction};
use crate::icons::{ItemAt, LocalItem};
use filemar_core::folder_colors::Rgb;
use filemar_core::tags::TagMask;
use filemar_core::view_sections::ViewSections;
use filemar_fs::compare::CompareMark;
use filemar_fs::compare::CompareResult;
use filemar_fs::listing::FileItem;
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_fs::path::LocalPath;
use filemar_fs::search::SavedSearch;
use filemar_i18n::t;
use filemar_platform::{DiskSpace, TrashEntry};
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_ui_base::theme::metrics as m;
use filemar_view::core::BuiltStamp;
use filemar_view::core::IndexStamp;
use filemar_view::core::ListCore;
use filemar_view::list_facts::ListFacts;
use gpui::Rgba;
use std::path::PathBuf;

mod row_facts;

#[derive(Clone, Copy)]
pub(super) struct ListInfo<'a> {
    /// The search box and the search results.
    finding: &'a Finding,
    /// Folder sizes, media facts, the marks, the compare view, the place's facts and the virtual places' items.
    annotations: &'a Annotations,
    /// The read, its error and message, the free space.
    browsing: &'a Browsing,
    type_ahead: &'a interaction::TypeAhead,
    /// The views' sections of the list's look.
    look: &'a ViewSections,
    /// What an item index means now.
    index: IndexStamp,
}

impl FileList {
    /// The parts of the list a view may read, beside the core.
    #[inline]
    pub(super) fn info(&self) -> ListInfo<'_> {
        ListInfo::of(self)
    }
}

/// Builds a [`ListInfo`] from the fields of a `FileList` expression; a macro, so the borrows stay per field and the
/// core and the view states can be borrowed mutably beside it.
macro_rules! list_info {
    ($list:expr) => {
        $crate::list::list_info::ListInfo::new(
            &$list.finding,
            &$list.annotations,
            &$list.browsing,
            $list.interaction.type_ahead(),
            &$list.look.views,
            $list.core.content().index_stamp(),
        )
    };
}
pub(super) use list_info;

impl<'a> ListInfo<'a> {
    #[inline]
    pub(super) fn new(
        finding: &'a Finding,
        annotations: &'a Annotations,
        browsing: &'a Browsing,
        type_ahead: &'a interaction::TypeAhead,
        look: &'a ViewSections,
        index: IndexStamp,
    ) -> Self {
        ListInfo { finding, annotations, browsing, type_ahead, look, index }
    }

    #[inline]
    fn of(list: &'a FileList) -> Self {
        list_info!(list)
    }

    /// The name shown for `item`: a drive's label in This PC, else its name.
    pub(super) fn display_name<'b>(&self, core: &'b ListCore, item: ItemIx) -> &'b str
    where
        'a: 'b,
    {
        self.annotations.places().display_name(core, item)
    }

    /// The trash entry of item `i` (only while the trash is shown).
    pub(super) fn trash_entry(&self, core: &ListCore, i: ItemIx) -> Option<&'a TrashEntry> {
        self.annotations.virtual_items().trash_entry(core, i)
    }

    /// The real path of item `i` of a tag view or a compare view.
    pub(super) fn tagged_path(&self, core: &ListCore, i: ItemIx) -> Option<&'a LocalPath> {
        self.annotations.virtual_items().tagged_path(core, i)
    }

    /// Full path of item `i`: search hits lie in subfolders.
    pub(super) fn item_path(&self, core: &ListCore, i: ItemIx) -> PathBuf {
        if let Some(entry) = self.trash_entry(core, i) {
            return entry.real.to_path_buf();
        }
        if let Some(path) = self.tagged_path(core, i) {
            return path.to_path_buf();
        }
        self.item_at(core, i).path()
    }

    /// Folder of item `i`.
    pub(super) fn item_folder(&self, core: &ListCore, i: ItemIx) -> PathBuf {
        if let Some(parent) = self.trash_entry(core, i).and_then(|e| e.real.parent()) {
            return parent.to_path_buf();
        }
        if let Some(parent) = self.tagged_path(core, i).and_then(|p| p.as_path().parent()) {
            return parent.to_path_buf();
        }
        match self.finding.results() {
            Some(r) => r.root().path().join(r.folder_of(i)),
            None => core.folder().to_path_buf(),
        }
    }

    /// Where item `i` lies, without building its path: search hits in subfolders, the items of the trash and of tag
    /// and compare views at their real paths.
    pub(super) fn item_at<'c>(&self, core: &'c ListCore, i: ItemIx) -> ItemAt<'c>
    where
        'a: 'c,
    {
        if let Some(entry) = self.trash_entry(core, i) {
            return ItemAt::of(&entry.real);
        }
        if let Some(path) = self.tagged_path(core, i) {
            return ItemAt::of(path);
        }
        let name = core.listing().os_name(i);
        match self.finding.results() {
            Some(r) => ItemAt::Below(r.root().path(), r.folder_of(i), name),
            None => ItemAt::In(core.folder(), name),
        }
    }

    /// Item `i` as a file on this computer, whose own icon or thumbnail the system can read: an item of a local
    /// folder, of a search below one, of the trash and of tag and compare views; `None` on a server, inside an
    /// archive and for the drives of This PC and a server's shares.
    pub(super) fn local_item<'c>(&self, core: &'c ListCore, i: ItemIx) -> Option<LocalItem<'c>>
    where
        'a: 'c,
    {
        if let Some(entry) = self.trash_entry(core, i) {
            return Some(LocalItem::At(&entry.real));
        }
        if let Some(path) = self.tagged_path(core, i) {
            return Some(LocalItem::At(path));
        }
        let name = core.listing().os_name(i);
        match self.finding.results() {
            Some(r) => Some(LocalItem::Below(r.root().local_folder()?, r.folder_of(i), name)),
            None => Some(LocalItem::In(core.place().local_folder()?, name)),
        }
    }

    /// The place an item is (drive in This PC, Documents in the home folder), which picks its icon.
    pub(super) fn place(&self, core: &ListCore, item: ItemIx) -> Option<filemar_platform::PlaceIcon> {
        self.annotations.colors().place_of(core, item)
    }

    /// A network drive of This PC that does not answer.
    pub(super) fn is_unreachable(&self, item: ItemIx) -> bool {
        self.annotations.places().is_unreachable(item)
    }

    /// The compare marks, while their item indices still mean the shown items (a change in place keeps them until
    /// new marks arrive, so nothing flickers; another folder or a re-read with other names drops them).
    pub(super) fn compare_marks(&self, core: &ListCore) -> Option<&'a ItemVec<CompareMark>> {
        self.annotations.compare().valid(core.content().index_stamp())
    }

    pub(super) fn is_cut(&self, item: ItemIx) -> bool {
        self.annotations.cut().is_cut(item)
    }

    /// Opacity of an item: hidden, cut, unreachable (network drives in This PC) and (while comparing) unchanged
    /// items are faded.
    pub(super) fn fade(&self, core: &ListCore, item: ItemIx, it: &FileItem) -> f32 {
        let mark = self.compare_marks(core).and_then(|marks| marks.get(item).copied());
        let same = mark == Some(CompareMark::Same);
        if same || it.is_hidden() || self.is_cut(item) || self.annotations.places().is_unreachable(item) {
            m::HIDDEN_OPACITY
        } else {
            1.0
        }
    }

    pub(super) fn folder_color(&self, core: &ListCore, item: ItemIx) -> Option<Rgb> {
        self.annotations.colors().color_of(core, item)
    }

    /// The tags of `item` as bits by tag list position (0: none or not read yet).
    pub(super) fn tag_mask(&self, item: ItemIx) -> TagMask {
        self.annotations.tags().mask_of(item, self.index)
    }

    /// Colors of the tag list positions.
    pub(super) fn tag_colors(&self) -> &'a [Rgba] {
        self.annotations.tags().colors()
    }

    /// The shown comparison's result as it stands now.
    pub(super) fn compare_result(&self, core: &ListCore) -> Option<&'a CompareResult> {
        if !core.place().kind().compare_job().is_some() {
            return None;
        }
        self.annotations.compared().result()
    }

    /// The item of file `f` of the shown compare result (a duplicate group's file).
    pub(super) fn compared_item(&self, core: &ListCore, f: u32) -> ItemIx {
        // `read_compared` pushes one item per file of the result, in its order, so file `f` is item `f`.
        let i = ItemIx::new(f);
        debug_assert!(
            self.compare_result(core).is_none_or(|r| {
                let path = &r.files[f as usize].path;
                // Items still loading are not there yet.
                !core.listing().contains(i) || core.listing().os_name(i) == path.file_name().unwrap_or(path.as_os_str())
            }),
            "file {f} of the compare result is not item {f}"
        );
        i
    }

    /// Per item: its duplicate group's index + 1, 0 for unique files (for "Group by").
    pub(super) fn duplicate_marks(&self, core: &ListCore) -> ItemVec<u64> {
        let Some(r) = self.compare_result(core) else { return ItemVec::new() };
        let mut marks = ItemVec::filled(r.files.len(), 0u64);
        for (g, group) in r.groups.iter().enumerate() {
            for &f in &group.files {
                marks[self.compared_item(core, f)] = g as u64 + 1;
            }
        }
        marks
    }

    /// Whether the size of folder `item` was calculated (its size is then the total of its contents).
    pub(super) fn folder_size_known(&self, item: ItemIx) -> bool {
        self.annotations.facts().size_known(self.index.load, item)
    }

    /// Number of folders whose size is known.
    pub(super) fn sized_count(&self) -> usize {
        self.annotations.facts().sized_count()
    }

    /// The search box filters the shown items (its text in the folder scope, or a quick filter).
    pub(super) fn is_filtered(&self) -> bool {
        let find = self.finding.find();
        (find.scope() == Scope::Folder && !find.text().trim().is_empty()) || !find.quick().is_empty()
    }

    /// The search box's text while it filters the folder (it may be blank).
    pub(super) fn filter_text(&self) -> Option<&'a str> {
        let find = self.finding.find();
        (find.scope() == Scope::Folder).then_some(find.text())
    }

    /// A quick filter chip is on.
    pub(super) fn has_quick_filter(&self) -> bool {
        !self.finding.find().quick().is_empty()
    }

    /// Search results are shown instead of the folder's items.
    pub(super) fn in_search(&self) -> bool {
        self.finding.in_search()
    }

    pub(super) fn is_search_running(&self) -> bool {
        self.finding.results().is_some_and(super::finding::Results::is_running)
    }

    /// The saved search whose results the list shows, as it was when they were searched.
    pub(super) fn shown_saved_search(&self) -> Option<&'a SavedSearch> {
        self.finding.results()?.saved()
    }

    /// The items are being read, or will be when the list is shown (dropped for the memory budget); a running saved
    /// search counts too.
    pub(super) fn is_loading(&self, core: &ListCore) -> bool {
        let b = self.browsing;
        // A load runs, or the listing was dropped for the memory budget.
        b.is_reading()
            || b.is_unloaded()
            || (*core.place().kind() == filemar_fs::path::PlaceKind::Search && self.is_search_running())
    }

    /// What a view built once from the items (treemap, calendar or metro map of server folders and search hits)
    /// stands for: the index stamp and, while a search runs, how often its hits doubled, so such a view grows with
    /// the hits but is built only O(log n) times; `u32::MAX` once the search is done.
    pub(super) fn built_stamp(&self, core: &ListCore) -> BuiltStamp {
        let hits = match self.is_search_running() {
            true => usize::BITS - core.listing().len().leading_zeros(),
            false => u32::MAX,
        };
        BuiltStamp { index: core.content().index_stamp(), hits }
    }

    /// The folder could not be read.
    pub(super) fn has_error(&self) -> bool {
        self.browsing.error().is_some()
    }

    /// The status bar's message, if it is an error (the first-person and platformer views show it in their HUD).
    pub(super) fn error_message(&self) -> Option<&'a str> {
        match self.browsing.message() {
            Some((msg, true)) => Some(msg.as_str()),
            _ => None,
        }
    }

    /// Space on the shown folder's drive, if known.
    pub(super) fn disk(&self) -> Option<DiskSpace> {
        self.browsing.disk()
    }

    /// What type-ahead collected while it is being typed.
    pub(super) fn type_ahead(&self) -> Option<&'a str> {
        self.type_ahead.active()
    }

    /// The text the views' search marks look for and whether it is a prefix: what type-ahead collects while it is
    /// typed, else the filter's text.
    pub(super) fn find_query(&self) -> Option<(&'a str, bool)> {
        if let Some(text) = self.type_ahead() {
            return Some((text, true));
        }
        self.filter_text().filter(|t| !t.trim().is_empty()).map(|t| (t, false))
    }

    /// Paints why the list shows nothing (empty folder, no search results, an error) at the top of `clip`.
    pub(super) fn empty_message(&self, core: &ListCore, painter: &mut Painter, clip: Rect) {
        // A running saved search counts as loading (the tab's spinner) but says "Searching" here; a read whose
        // drive does not answer says so (replaced by the items should they come after all).
        let silent = self.browsing.not_responding();
        if !core.shown().view().is_empty() || (self.is_loading(core) && !self.is_search_running() && !silent) {
            return;
        }
        let error = if silent { Some(t("list.drive_not_responding")) } else { self.browsing.error() };
        let text = match error {
            Some(e) => e,
            None if self.is_search_running() => t("list.searching"),
            None if self.shown_saved_search().is_some() && !self.is_filtered() => t("saved_search.no_results"),
            None if self.finding.in_search() => t("list.no_results_try_shorter"),
            None if self.is_filtered() => t("list.no_items_match_filter"),
            None if core.place().kind().compare_job().is_some() => t("compare.no_duplicates_left"),
            None => t("common.folder_empty"),
        };
        let p = core.palette();
        let color = if error.is_some() { filemar_view::paint::ERROR } else { p.text_tertiary };
        let pos = v2(clip.center().x, clip.top() + 48.0 + painter.line_height(Size::Body) / 2.0);
        painter.text(pos, Align::Center, text, Size::Body, color);
    }
}

/// The list's facts for the views: the same reads, through the port.
impl ListFacts for ListInfo<'_> {
    fn look_sections(&self) -> &ViewSections {
        self.look
    }

    fn display_name<'c>(&'c self, core: &'c ListCore, item: ItemIx) -> &'c str {
        ListInfo::display_name(self, core, item)
    }

    fn item_path(&self, core: &ListCore, i: ItemIx) -> PathBuf {
        ListInfo::item_path(self, core, i)
    }

    fn item_at<'c>(&'c self, core: &'c ListCore, i: ItemIx) -> ItemAt<'c> {
        ListInfo::item_at(self, core, i)
    }

    fn local_item<'c>(&'c self, core: &'c ListCore, i: ItemIx) -> Option<LocalItem<'c>> {
        ListInfo::local_item(self, core, i)
    }

    fn place(&self, core: &ListCore, item: ItemIx) -> Option<filemar_platform::PlaceIcon> {
        ListInfo::place(self, core, item)
    }

    fn is_unreachable(&self, item: ItemIx) -> bool {
        ListInfo::is_unreachable(self, item)
    }

    fn fade(&self, core: &ListCore, item: ItemIx, it: &FileItem) -> f32 {
        ListInfo::fade(self, core, item, it)
    }

    fn is_cut(&self, item: ItemIx) -> bool {
        ListInfo::is_cut(self, item)
    }

    fn compare_marks(&self, core: &ListCore) -> Option<&ItemVec<CompareMark>> {
        ListInfo::compare_marks(self, core)
    }

    fn folder_color(&self, core: &ListCore, item: ItemIx) -> Option<Rgb> {
        ListInfo::folder_color(self, core, item)
    }

    fn tag_mask(&self, item: ItemIx) -> TagMask {
        ListInfo::tag_mask(self, item)
    }

    fn tag_colors(&self) -> &[Rgba] {
        ListInfo::tag_colors(self)
    }

    fn duplicate_marks(&self, core: &ListCore) -> ItemVec<u64> {
        ListInfo::duplicate_marks(self, core)
    }

    fn folder_size_known(&self, item: ItemIx) -> bool {
        ListInfo::folder_size_known(self, item)
    }

    fn sized_count(&self) -> usize {
        ListInfo::sized_count(self)
    }

    fn is_filtered(&self) -> bool {
        ListInfo::is_filtered(self)
    }

    fn filter_text(&self) -> Option<&str> {
        ListInfo::filter_text(self)
    }

    fn has_quick_filter(&self) -> bool {
        ListInfo::has_quick_filter(self)
    }

    fn in_search(&self) -> bool {
        ListInfo::in_search(self)
    }

    fn is_loading(&self, core: &ListCore) -> bool {
        ListInfo::is_loading(self, core)
    }

    fn built_stamp(&self, core: &ListCore) -> BuiltStamp {
        ListInfo::built_stamp(self, core)
    }

    fn has_error(&self) -> bool {
        ListInfo::has_error(self)
    }

    fn error_message(&self) -> Option<&str> {
        ListInfo::error_message(self)
    }

    fn disk(&self) -> Option<DiskSpace> {
        ListInfo::disk(self)
    }

    fn type_ahead(&self) -> Option<&str> {
        ListInfo::type_ahead(self)
    }

    fn find_query(&self) -> Option<(&str, bool)> {
        ListInfo::find_query(self)
    }

    fn empty_message(&self, core: &ListCore, painter: &mut Painter, clip: Rect) {
        ListInfo::empty_message(self, core, painter, clip)
    }
}
