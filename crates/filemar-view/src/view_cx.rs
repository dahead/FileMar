//! What a view works with during a call: the core to read and change, the rest of the list to read through named
//! methods ([`ListFacts`]), and requests for what only the whole list can do (navigate, open, switch the view), run
//! right after the view returns, as do its effects (a repaint, an event for the window, a repaint after a wait).
//! The app's list makes every such call ([`ViewCx::new`]) and runs what it asked afterwards ([`ViewCx::finish`]).

use super::core::BuiltStamp;
use super::core::ListCore;
use super::list_facts::ListFacts;
use super::rows::RowFacts;
use super::scan_job::Feed;
use super::view_host::{ItemAt, LocalItem, ViewHost};
use filemar_core::folder_colors::Rgb;
use filemar_core::settings::ModeId;
use filemar_core::view_sections::ViewSections;
use filemar_fs::compare::CompareMark;
use filemar_fs::listing::FileItem;
use filemar_fs::listing::{DuplicateGroup, ItemIx, ItemVec, Row};
use filemar_fs::path::{ItemAccess, ItemLocation, ItemPath, LocalPath, Place};
use filemar_fs::tags::TagSet;
use filemar_fs::transfer::Measured;
use filemar_fs::transfer::TransferMode;
use filemar_platform::DiskSpace;
use filemar_ui_base::geom::{Rect, V2};
use filemar_ui_base::text::Painter;
use gpui::{Pixels, Point, Rgba};
use std::collections::HashSet;
use std::ffi::OsString;
use std::ops::Deref;
use std::rc::Rc;
use std::time::Duration;

/// What a view asks the whole list to do; runs after the view's call returned, in the order asked.
pub enum ListRequest {
    /// Show `place`; then select the items named `reselect` once it is read.
    Navigate {
        place: Place,
        reselect: Option<Vec<OsString>>,
    },
    GoUp,
    OpenSelected,
    /// Open these files with their default applications.
    OpenFiles(Vec<ItemLocation>),
    SetMode(ModeId),
    /// Change the views' sections of the list's look (a view changes its own through its `Section`).
    EditLook(Box<dyn FnOnce(&mut ViewSections)>),
    /// Build the shown items again (sorting, hiding, filtering).
    RebuildView,
    /// Type-ahead starts over with the next key.
    EndTypeAhead,
    /// What the list keeps among the shown items while it filters, from now on (`None`: nothing beyond the matches).
    KeepWhileFiltering(Option<KeptFolders>),
}

/// The folders a view keeps among the shown items while the list filters, as matches lie below them (the
/// landscape's search beams): the view hands it to the list when what it knows below the folder changes, and the
/// list asks it with its filter's text while it builds the shown items.
pub trait FolderKeep {
    /// The names of the shown folder's subfolders with a match of `text` somewhere below them.
    fn kept(&self, text: &str) -> HashSet<OsString>;
}

/// A [`FolderKeep`] and the mode it applies in.
#[derive(Clone)]
pub struct KeptFolders {
    pub mode: ModeId,
    pub keep: Rc<dyn FolderKeep>,
}

/// What a view tells the window (through the list's events), emitted after the view's call.
pub enum ViewEvent {
    /// Show the item context menu at this window position.
    ContextMenu(Point<Pixels>),
    /// Open this place in a new tab.
    OpenInNewTab(Place),
    /// These files were opened (recent files).
    Opened(Vec<ItemPath>),
    /// Copy or move these items into `target` (`access`: read-only when some lie where nothing can be removed from,
    /// they are only copied).
    Transfer { mode: TransferMode, sources: Vec<ItemLocation>, access: ItemAccess, target: Place },
    /// Move these files to the trash, first asking when `ask`.
    Trash { paths: Vec<LocalPath>, ask: Option<Measured> },
    /// Alt was held for something in the view (the window's menu bar does not open on its release).
    AltUsed,
}

/// The effects a view asked for during a call, run after it: the events before the requests, the repaints after.
#[derive(Default)]
pub struct Effects {
    pub events: Vec<ViewEvent>,
    pub notify: bool,
    /// The longest wait after which the list repaints by itself (a toast that goes away).
    pub repaint_after: Option<Duration>,
}

/// A view's context: `C` is `&mut ListCore` in a call that may change the list ([`ViewMut`]), `&ListCore` in one
/// that only reads it ([`ViewRead`]).
pub struct ViewCx<'a, C> {
    pub core: C,
    facts: &'a dyn ListFacts,
    host: &'static dyn ViewHost,
    requests: Vec<ListRequest>,
    effects: Effects,
}

pub type ViewMut<'a> = ViewCx<'a, &'a mut ListCore>;
pub type ViewRead<'a> = ViewCx<'a, &'a ListCore>;

impl<'a, C> ViewCx<'a, C> {
    /// A context for one call into the views over `core`.
    pub fn new(core: C, facts: &'a dyn ListFacts, host: &'static dyn ViewHost) -> Self {
        ViewCx { core, facts, host, requests: Vec::new(), effects: Effects::default() }
    }

    /// What the call asked for: the requests to the list in order, and its effects.
    pub fn finish(self) -> (Vec<ListRequest>, Effects) {
        (self.requests, self.effects)
    }
}

impl<'a> ViewMut<'a> {
    /// Asks the list to do `request` after the view's call.
    pub fn request(&mut self, request: ListRequest) {
        self.requests.push(request);
    }

    /// The list repaints after the call.
    pub fn notify(&mut self) {
        self.effects.notify = true;
    }

    /// Tells the window `event` after the call.
    pub fn emit(&mut self, event: ViewEvent) {
        self.effects.events.push(event);
    }

    /// The list repaints by itself after `wait` (a message that goes away); the longest wait asked in a call counts.
    pub fn repaint_after(&mut self, wait: Duration) {
        self.effects.repaint_after = Some(self.effects.repaint_after.map_or(wait, |w| w.max(wait)));
    }

    /// A context for a call that asks the list for nothing (the rows component's paint).
    pub fn quiet(core: &'a mut ListCore, facts: &'a dyn ListFacts, host: &'static dyn ViewHost) -> Self {
        ViewCx { core, facts, host, requests: Vec::new(), effects: Effects::default() }
    }

    /// Whether the call asked the list for nothing.
    pub fn is_quiet(&self) -> bool {
        let e = &self.effects;
        self.requests.is_empty() && e.events.is_empty() && !e.notify && e.repaint_after.is_none()
    }

    /// The same context for reading only.
    pub fn read(&self) -> ViewRead<'_> {
        ViewCx {
            core: &*self.core,
            facts: self.facts,
            host: self.host,
            requests: Vec::new(),
            effects: Effects::default(),
        }
    }

    /// The drop target in a grid of rows (`row_at` finds the row under a window point, after the edge scroll): a
    /// folder row under the pointer (marked as the drop row), else the shown place; `None` outside the list and
    /// for a folder dropped onto itself.
    pub fn grid_drop_target(
        &mut self,
        p: V2,
        dragged: &[ItemPath],
        row_at: impl FnOnce(&ViewRead<'_>, V2) -> Option<Row>,
    ) -> Option<Place> {
        if !self.core.viewport().body().contains(p) {
            return None;
        }
        self.core.viewport_mut().drag_scroll(p);
        if let Some(row) = row_at(&self.read(), p) {
            let item = self.core.shown().view()[row];
            if self.core.listing().item(item).is_dir()
                && let Some(place) = self.item_place(item)
            {
                if crate::view_parts::into_itself(&place, dragged, self.host.path_case()) {
                    return None;
                }
                self.core.viewport_mut().set_drop_row(Some(row));
                return Some(place);
            }
        }
        self.core.place().cloned()
    }
}

impl<'a, C: Deref<Target = ListCore>> ViewCx<'a, C> {
    /// What the rows' cells show ([`RowFacts`]), for a view that paints rows; not a borrow of the context.
    pub fn row_facts(&self) -> &'a dyn RowFacts {
        self.facts
    }

    /// The date format in effect (set with the UI language at the start and on every change of the settings).
    pub fn date_format(&self) -> std::sync::Arc<filemar_fs::listing::DateFormat> {
        filemar_ui_base::format::date_format()
    }

    /// What the view may ask of the app ([`ViewHost`]); `'static`, so it is kept apart from the borrow of the context
    /// (and can go to the view's worker threads).
    pub fn host(&self) -> &'static dyn ViewHost {
        self.host
    }

    /// The name shown for `item`: a drive's label in This PC, else its name.
    pub fn display_name(&self, item: ItemIx) -> &str {
        self.facts.display_name(&self.core, item)
    }

    /// Where item `i` lies as the source of a file operation: on this computer, on a server or inside an archive;
    /// `None` in a place whose items lie nowhere.
    pub fn item_location(&self, i: ItemIx) -> Option<ItemLocation> {
        self.facts.item_location(&self.core, i)
    }

    /// The place of a folder a view's own model names by its path: the place the items lie at or below (the shown
    /// place, a search's folder), a folder below it, or one below a folder above it (a scan's tree, a walked chain);
    /// `None` for a path outside them. The models' paths are made from these places' text forms
    /// ([`Place::to_path`]), so they are compared in that form and the rest is gone down by name.
    pub fn place_at(&self, path: &std::path::Path) -> Option<Place> {
        let mut base = self.facts.items_root(&self.core)?.clone();
        loop {
            if let Ok(rest) = path.strip_prefix(base.to_path()) {
                return base.below(rest);
            }
            base = base.parent(true)?;
        }
    }

    /// The place item `i` opens as when it is entered: a folder, or an archive file that opens as one (its kind
    /// tells which); `None` in a place without subfolders.
    pub fn item_place(&self, i: ItemIx) -> Option<Place> {
        self.facts.item_place(&self.core, i)
    }

    /// Where item `i` lies, without building its path (for the icon cache).
    pub fn item_at(&self, i: ItemIx) -> ItemAt<'_> {
        self.facts.item_at(&self.core, i)
    }

    /// Item `i` as a file on this computer, for its own icon or thumbnail; `None` on a server, inside an archive and
    /// in This PC.
    pub fn local_item(&self, i: ItemIx) -> Option<LocalItem<'_>> {
        self.facts.local_item(&self.core, i)
    }

    /// The place an item is (drive, user folder), which picks its icon.
    pub fn place(&self, item: ItemIx) -> Option<filemar_platform::PlaceIcon> {
        self.facts.place(&self.core, item)
    }

    /// A network drive of This PC that does not answer.
    pub fn is_unreachable(&self, item: ItemIx) -> bool {
        self.facts.is_unreachable(item)
    }

    /// Opacity of an item: hidden, cut, unreachable and (while comparing) unchanged items are faded.
    pub fn fade(&self, item: ItemIx, it: &FileItem) -> f32 {
        self.facts.fade(&self.core, item, it)
    }

    pub fn is_cut(&self, item: ItemIx) -> bool {
        self.facts.is_cut(item)
    }

    /// The compare marks, while their item indices still mean the shown items.
    pub fn compare_marks(&self) -> Option<&ItemVec<CompareMark>> {
        self.facts.compare_marks(&self.core)
    }

    pub fn folder_color(&self, item: ItemIx) -> Option<Rgb> {
        self.facts.folder_color(&self.core, item)
    }

    /// The tags of `item` read so far.
    pub fn tag_set(&self, item: ItemIx) -> TagSet {
        self.facts.tag_set(item)
    }

    /// The colors of the tags with a bit, by bit.
    pub fn tag_colors(&self) -> &[Rgba] {
        self.facts.tag_colors()
    }

    /// Per item: its duplicate group (`None`: a unique file).
    pub fn duplicate_marks(&self) -> ItemVec<Option<DuplicateGroup>> {
        self.facts.duplicate_marks(&self.core)
    }

    /// Whether the size of folder `item` was calculated.
    pub fn folder_size_known(&self, item: ItemIx) -> bool {
        self.facts.folder_size_known(item)
    }

    /// Number of folders whose size is known.
    pub fn sized_count(&self) -> usize {
        self.facts.sized_count()
    }

    /// The search box filters the shown items (its text in the folder scope, or a quick filter).
    pub fn is_filtered(&self) -> bool {
        self.facts.is_filtered()
    }

    /// The search box's text while it filters the folder (it may be blank).
    pub fn filter_text(&self) -> Option<&str> {
        self.facts.filter_text()
    }

    /// A quick filter chip is on.
    pub fn has_quick_filter(&self) -> bool {
        self.facts.has_quick_filter()
    }

    /// Search results are shown instead of the folder's items.
    pub fn in_search(&self) -> bool {
        self.facts.in_search()
    }

    /// Where a drawn view gets the tree below the shown folder: from disk for a local folder's own items, else
    /// from the list.
    pub fn feed(&self) -> Feed {
        if !self.in_search() && self.core.place_is(Place::items_local) { Feed::Disk } else { Feed::List }
    }

    /// The items are being read, or will be when the list is shown; a running saved search counts too.
    pub fn is_loading(&self) -> bool {
        self.facts.is_loading(&self.core)
    }

    /// What a view built once from the items stands for (the index stamp and a running search's growth).
    pub fn built_stamp(&self) -> BuiltStamp {
        self.facts.built_stamp(&self.core)
    }

    /// The folder could not be read.
    pub fn has_error(&self) -> bool {
        self.facts.has_error()
    }

    /// The status bar's message, if it is an error.
    pub fn error_message(&self) -> Option<&str> {
        self.facts.error_message()
    }

    /// Space on the shown folder's drive, if known.
    pub fn disk(&self) -> Option<DiskSpace> {
        self.facts.disk()
    }

    /// What type-ahead collected while it is being typed.
    pub fn type_ahead(&self) -> Option<&str> {
        self.facts.type_ahead()
    }

    /// What the search marks look for: what type-ahead collects while it is typed, else the filter's text.
    pub fn find_query(&self) -> Option<crate::list_facts::FindQuery<&str>> {
        self.facts.find_query()
    }

    /// The views' sections of the list's look.
    pub fn look_sections(&self) -> &ViewSections {
        self.facts.look_sections()
    }

    /// Paints why the list shows nothing (empty folder, no search results, an error) at the top of `clip`.
    pub fn empty_message(&self, painter: &mut Painter, clip: Rect) {
        self.facts.empty_message(&self.core, painter, clip);
    }
}
