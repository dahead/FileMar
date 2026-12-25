//! What the views may read of the list beyond [`ListCore`]: where items lie, their names and marks, the search box's
//! filter, messages. [`ListInfo`] borrows these parts of [`FileList`] for one view call; its fields are private, so a
//! view reads them only through the named methods, never as whole structs.

use super::annotations::{Annotations, SourceItem};
use super::browsing::Browsing;
use super::finding::Finding;
use super::finding::Results;
use super::grouping::Grouping;
use super::{FileList, Scope, interaction};
use crate::compared::Shown;
use crate::icons::{ItemAt, LocalItem};
use crate::list::read_error::ReadError;
use filemar_core::folder_colors::Rgb;
use filemar_core::view_sections::ViewSections;
use filemar_fs::archive::FolderFormat;
use filemar_fs::compare::CompareMark;
use filemar_fs::compare::CompareResult;
use filemar_fs::listing::FileItem;
use filemar_fs::listing::{DuplicateGroup, ItemIx, ItemVec};
use filemar_fs::path::{ItemLocation, LocalPath, Place};
use filemar_fs::search::SavedSearch;
use filemar_fs::tags::TagSet;
use filemar_i18n::t;
use filemar_platform::{DiskSpace, TrashEntry};
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_ui_base::theme::metrics as m;
use filemar_view::core::BuiltStamp;
use filemar_view::core::IndexStamp;
use filemar_view::core::ListCore;
use filemar_view::list_facts::{FindQuery, ListFacts, ListStatus};
use gpui::Rgba;
use std::path::PathBuf;

mod row_facts;

/// Where an item lies ([`ListInfo::spot`]).
#[derive(Clone, Copy)]
enum Spot<'a> {
    /// In the trash: the entry's real path and where it was deleted from.
    Trash(&'a TrashEntry),
    /// At a real path of its own (a tag or compare view's item).
    Real(&'a LocalPath),
    /// A search hit in its folder below the searched one.
    Hit(&'a Results),
    /// In the shown place under its name (also a drive of This PC, named by its root path).
    InPlace,
}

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
    /// "Group by" and the groups of the shown order.
    grouping: &'a Grouping,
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
            &$list.grouping,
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
        grouping: &'a Grouping,
        index: IndexStamp,
    ) -> Self {
        ListInfo { finding, annotations, browsing, type_ahead, look, grouping, index }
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
        match self.annotations.source().item(item) {
            SourceItem::Drive(drive) => &drive.label,
            SourceItem::InPlace | SourceItem::Trash(_) | SourceItem::Real(_) => core.listing().name(item),
        }
    }

    /// Where item `i` lies: at a path of its own (the trash's entries, This PC's drives, the items of tag and compare
    /// views, as their read said), below the searched folder (a search hit) or in the shown place.
    fn spot(&self, i: ItemIx) -> Spot<'a> {
        match (self.annotations.source().item(i), self.finding.results()) {
            (SourceItem::Trash(entry), _) => Spot::Trash(entry),
            (SourceItem::Drive(_), _) => Spot::InPlace,
            (SourceItem::Real(path), _) => Spot::Real(path),
            (SourceItem::InPlace, Some(results)) => Spot::Hit(results),
            (SourceItem::InPlace, None) => Spot::InPlace,
        }
    }

    /// Full path of item `i`: search hits lie in subfolders.
    pub(super) fn item_path(&self, core: &ListCore, i: ItemIx) -> PathBuf {
        match self.spot(i) {
            Spot::Trash(entry) => entry.real.to_path_buf(),
            Spot::Real(path) => path.to_path_buf(),
            Spot::Hit(_) | Spot::InPlace => self.item_at(core, i).path(),
        }
    }

    /// Folder of item `i`.
    pub(super) fn item_folder(&self, core: &ListCore, i: ItemIx) -> PathBuf {
        let parent = match self.spot(i) {
            Spot::Trash(entry) => entry.real.parent(),
            Spot::Real(path) => path.as_path().parent(),
            Spot::Hit(r) => return r.root_path().join(r.folder_of(i).path()),
            Spot::InPlace => None,
        };
        parent.unwrap_or(core.folder()).to_path_buf()
    }

    /// Where item `i` lies, without building its path: search hits in subfolders, the items of the trash and of tag
    /// and compare views at their real paths.
    pub(super) fn item_at<'c>(&self, core: &'c ListCore, i: ItemIx) -> ItemAt<'c>
    where
        'a: 'c,
    {
        let name = core.listing().os_name(i);
        match self.spot(i) {
            Spot::Trash(entry) => ItemAt::of(&entry.real),
            Spot::Real(path) => ItemAt::of(path),
            Spot::Hit(r) => ItemAt::Below(r.root_path(), r.folder_of(i).path(), name),
            Spot::InPlace => ItemAt::In(core.folder(), name),
        }
    }

    /// Item `i` as a file on this computer, whose own icon or thumbnail the system can read: an item of a local
    /// folder, of a search below one, of the trash and of tag and compare views; `None` on a server, inside an
    /// archive and for the drives of This PC and a server's shares.
    pub(super) fn local_item<'c>(&self, core: &'c ListCore, i: ItemIx) -> Option<LocalItem<'c>>
    where
        'a: 'c,
    {
        let name = core.listing().os_name(i);
        match self.spot(i) {
            Spot::Trash(entry) => Some(LocalItem::At(&entry.real)),
            Spot::Real(path) => Some(LocalItem::At(path)),
            Spot::Hit(r) => Some(LocalItem::Below(r.root().local_folder()?, r.folder_of(i).path(), name)),
            Spot::InPlace => Some(LocalItem::In(core.local_folder()?, name)),
        }
    }

    /// The place item `i` opens as when it is entered: a folder, or an archive file that opens as a folder (told from
    /// a real folder named like one by what the folder readers learned); a trash item at its real path; `None` for
    /// any other file and for an item of a place without subfolders.
    pub(super) fn item_place(&self, core: &ListCore, i: ItemIx) -> Option<Place> {
        let name = core.listing().os_name(i);
        // A file inside an archive would otherwise read as a folder of that archive.
        if !core.listing().item(i).is_dir() && name.to_str().and_then(FolderFormat::from_name).is_none() {
            return None;
        }
        let place = match self.spot(i) {
            Spot::Trash(entry) => Place::Folder(entry.real.clone()),
            Spot::Real(path) => Place::Folder(path.clone()),
            Spot::Hit(r) => Place::Folder(r.root().local_folder()?.join(r.folder_of(i).path()).join(name)),
            Spot::InPlace => core.place()?.child(name)?,
        };
        Some(crate::archive::settle(place))
    }

    /// Where item `i` lies as the source of a file operation: a trash item and the items of tag and compare views at
    /// their real paths, a search hit in its folder below the searched one, any other item in the shown place (a
    /// drive of This PC and a share of a share list on this computer); `None` in a place whose items lie nowhere.
    pub(super) fn item_location(&self, core: &ListCore, i: ItemIx) -> Option<ItemLocation> {
        let name = core.listing().os_name(i);
        let place = match self.spot(i) {
            Spot::Trash(entry) => return Some(ItemLocation::Local(entry.real.clone())),
            Spot::Real(path) => return Some(ItemLocation::Local(path.clone())),
            Spot::Hit(r) => r.root().below(r.folder_of(i).path())?.child(name)?,
            Spot::InPlace => core.place()?.child(name)?,
        };
        place.into_item_location()
    }

    /// The text of the "Folder" column for item `i`: the folder it lies in (where a trash item was deleted from),
    /// for the items of the places over many folders; empty elsewhere.
    pub(super) fn folder_label(&self, i: ItemIx, out: &mut String) {
        out.clear();
        match self.spot(i) {
            Spot::Trash(entry) => {
                if let Some(parent) = entry.original.as_deref().and_then(std::path::Path::parent) {
                    out.push_str(&parent.to_string_lossy());
                }
            }
            Spot::Real(path) => {
                if let Some(parent) = path.as_path().parent() {
                    out.push_str(&parent.to_string_lossy());
                }
            }
            Spot::Hit(r) => {
                out.push_str(&filemar_ui_base::format::path_title(r.root_path()));
                let dir = r.folder_of(i);
                if !dir.is_root() {
                    out.push(std::path::MAIN_SEPARATOR);
                    out.push_str(&dir.path().to_string_lossy());
                }
            }
            Spot::InPlace => {}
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
    /// items are faded, and an entry its folder lists a second time.
    pub(super) fn fade(&self, core: &ListCore, item: ItemIx, it: &FileItem) -> f32 {
        let mark = self.compare_marks(core).and_then(|marks| marks.get(item).copied());
        let same = mark == Some(CompareMark::Same);
        let faint = it.is_hidden() || it.is_duplicate_entry();
        if same || faint || self.is_cut(item) || self.annotations.places().is_unreachable(item) {
            m::HIDDEN_OPACITY
        } else {
            1.0
        }
    }

    pub(super) fn folder_color(&self, core: &ListCore, item: ItemIx) -> Option<Rgb> {
        self.annotations.colors().color_of(core, item)
    }

    /// Whether `item` is one of the user's favorites: a folder by the place it opens as, a file by its path.
    pub(super) fn is_favorite(&self, core: &ListCore, item: ItemIx) -> bool {
        let listing = core.listing();
        self.annotations.favorites().marks(listing.os_name(item), || {
            crate::archive::favorite_target(&self.item_path(core, item), listing.item(item).kind())
        })
    }

    /// The tags of `item` read so far.
    pub(super) fn tag_set(&self, item: ItemIx) -> TagSet {
        self.annotations.tags().set_of(item, self.index)
    }

    /// The colors of the tags with a bit, by bit.
    pub(super) fn tag_colors(&self) -> &'a [Rgba] {
        self.annotations.tags().colors()
    }

    /// The shown comparison's result as it stands now, with which item each of its files is.
    pub(super) fn compared(&self, core: &ListCore) -> Option<&'a Shown> {
        if !matches!(core.place(), Some(Place::Compare(_))) {
            return None;
        }
        self.annotations.compared().shown()
    }

    /// The shown comparison's result as it stands now.
    pub(super) fn compare_result(&self, core: &ListCore) -> Option<&'a CompareResult> {
        self.compared(core).map(Shown::result)
    }

    /// Per item: its duplicate group (`None`: a unique file), for "Group by".
    pub(super) fn duplicate_marks(&self, core: &ListCore) -> ItemVec<Option<DuplicateGroup>> {
        let Some(shown) = self.compared(core) else { return ItemVec::new() };
        let r = shown.result();
        let mut marks = ItemVec::filled(r.files.len(), None);
        for (g, group) in r.groups.iter().enumerate() {
            for &f in &group.files {
                marks[shown.item_of(f)] = Some(DuplicateGroup::new(g));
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
            || (matches!(core.place(), Some(Place::SavedSearch(_))) && self.is_search_running())
    }

    /// What a view built once from the items (treemap, calendar or metro map of server folders and search hits)
    /// stands for: the index stamp and, while a search runs, how often its hits doubled, so such a view grows with
    /// the hits but is built only O(log n) times.
    pub(super) fn built_stamp(&self, core: &ListCore) -> BuiltStamp {
        let hits = self.is_search_running().then(|| usize::BITS - core.listing().len().leading_zeros());
        BuiltStamp { index: core.content().index_stamp(), hits }
    }

    /// The folder could not be read.
    pub(super) fn has_error(&self) -> bool {
        self.browsing.error().is_some()
    }

    /// The status bar's message, if it is an error (the first-person and platformer views show it in their HUD).
    pub(super) fn error_message(&self) -> Option<&'a str> {
        self.browsing.message().filter(|m| m.is_error()).map(|m| m.text.as_ref())
    }

    /// Space on the shown folder's drive, if known.
    pub(super) fn disk(&self) -> Option<DiskSpace> {
        self.browsing.disk()
    }

    /// What type-ahead collected while it is being typed.
    pub(super) fn type_ahead(&self) -> Option<&'a str> {
        self.type_ahead.active()
    }

    /// What the views' search marks look for: what type-ahead collects while it is typed, else the filter's text.
    pub(super) fn find_query(&self) -> Option<FindQuery<&'a str>> {
        if let Some(text) = self.type_ahead() {
            return Some(FindQuery::TypeAhead(text));
        }
        self.filter_text().filter(|t| !t.trim().is_empty()).map(FindQuery::Filter)
    }

    /// Paints why the list shows nothing (empty folder, no search results, an error) at the top of `clip`.
    pub(super) fn empty_message(&self, core: &ListCore, painter: &mut Painter, clip: Rect) {
        // A running saved search counts as loading (the tab's spinner) but says "Searching" here; a read whose
        // drive does not answer says so (replaced by the items should they come after all).
        let silent = self.browsing.not_responding();
        // Collapsed groups show no items, but their heads.
        let heads = !core.viewport().layout().groups().is_empty();
        if !core.shown().view().is_empty() || heads || (self.is_loading(core) && !self.is_search_running() && !silent) {
            return;
        }
        let error = match self.browsing.error() {
            _ if silent => Some(t("list.drive_not_responding").to_owned()),
            error => error.map(ToString::to_string),
        };
        let text = match &error {
            Some(e) => e.as_str(),
            None if self.is_search_running() => t("list.searching"),
            None if self.shown_saved_search().is_some() && !self.is_filtered() => t("saved_search.no_results"),
            None if self.finding.in_search() => t("list.no_results_try_shorter"),
            None if self.is_filtered() => t("list.no_items_match_filter"),
            None if matches!(core.place(), Some(Place::Compare(_))) => t("compare.no_duplicates_left"),
            None => t("common.folder_empty"),
        };
        let p = core.palette();
        let color = if error.is_some() { filemar_view::paint::ERROR } else { p.text_tertiary };
        let line_h = painter.line_height(Size::Body);
        let mut pos = v2(clip.center().x, clip.top() + 48.0 + line_h / 2.0);
        for line in painter.wrap(text, Size::Body, clip.width() - 2.0 * m::LIST_MARGIN) {
            painter.text(pos, Align::Center, line, Size::Body, color);
            pos.y += line_h;
        }
        // Below an error the user can do something about: what, one line of the text per line.
        let grant = self.browsing.error().filter(|_| !silent).and_then(ReadError::missing_grant);
        let hint = grant.map_or("", |grant| t(grant.hint()));
        for line in hint.lines() {
            painter.text(pos, Align::Center, line, Size::Body, p.text_secondary);
            pos.y += line_h;
        }
    }
}

/// The list's facts for the views: the same reads, through the port.
impl ListFacts for ListInfo<'_> {
    fn display_name<'c>(&'c self, core: &'c ListCore, item: ItemIx) -> &'c str {
        ListInfo::display_name(self, core, item)
    }

    fn item_location(&self, core: &ListCore, i: ItemIx) -> Option<ItemLocation> {
        ListInfo::item_location(self, core, i)
    }

    fn items_root<'c>(&'c self, core: &'c ListCore) -> Option<&'c Place> {
        match self.finding.results() {
            Some(results) => Some(results.root()),
            None => core.place(),
        }
    }

    fn item_place(&self, core: &ListCore, i: ItemIx) -> Option<Place> {
        ListInfo::item_place(self, core, i)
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

    fn is_favorite(&self, core: &ListCore, item: ItemIx) -> bool {
        ListInfo::is_favorite(self, core, item)
    }

    fn tag_set(&self, item: ItemIx) -> TagSet {
        ListInfo::tag_set(self, item)
    }

    fn duplicate_marks(&self, core: &ListCore) -> ItemVec<Option<DuplicateGroup>> {
        ListInfo::duplicate_marks(self, core)
    }

    fn folder_size_known(&self, item: ItemIx) -> bool {
        ListInfo::folder_size_known(self, item)
    }

    fn is_loading(&self, core: &ListCore) -> bool {
        ListInfo::is_loading(self, core)
    }

    fn built_stamp(&self, core: &ListCore) -> BuiltStamp {
        ListInfo::built_stamp(self, core)
    }

    fn status(&self) -> ListStatus<'_> {
        ListStatus {
            in_search: self.in_search(),
            filtered: self.is_filtered(),
            read_failed: self.has_error(),
            error_message: self.error_message(),
            disk: self.disk(),
            type_ahead: self.type_ahead(),
            find_query: self.find_query(),
            sized_folders: self.sized_count(),
            look: self.look,
            tag_colors: self.tag_colors(),
        }
    }

    fn empty_message(&self, core: &ListCore, painter: &mut Painter, clip: Rect) {
        ListInfo::empty_message(self, core, painter, clip)
    }
}
