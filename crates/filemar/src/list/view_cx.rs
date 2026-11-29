//! What a view works with during a call: the core to read and change, the rest of the list to read through named
//! methods ([`ListInfo`]), and requests for what only the whole list can do (navigate, open, switch the view), run
//! right after the view returns. [`FileList::with_views`] makes every such call.

use super::FileList;
use super::core::BuiltStamp;
use super::core::ListCore;
use super::geom::{Rect, V2};
use super::list_info::{ListInfo, list_info};
use super::text::Painter;
use super::view_states::ViewStates;
use filemar_core::folder_colors::Rgb;
use filemar_core::settings::ViewMode;
use filemar_core::tags::TagMask;
use filemar_fs::compare::CompareMark;
use filemar_fs::listing::FileItem;
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_platform::DiskSpace;
use filemar_scenes::timeline::TimeUnit;
use gpui::{Context, Rgba};
use std::ops::Deref;
use std::path::PathBuf;

/// What a view asks the whole list to do; runs after the view's call returned, in the order asked.
pub(super) enum ListRequest {
    /// Show `path`; then select the items named `reselect` once it is read.
    Navigate {
        path: PathBuf,
        reselect: Option<Vec<String>>,
    },
    GoUp,
    OpenSelected,
    /// Open what the view picked apart from the selection (scanned items in the landscape).
    OpenPicked,
    SetMode(ViewMode),
    /// Save the timeline's unit with the folder's look.
    SetTimelineUnit(TimeUnit),
    /// Build the shown items again (sorting, hiding, filtering).
    RebuildView,
    /// Type-ahead starts over with the next key.
    EndTypeAhead,
}

/// A view's context: `C` is `&mut ListCore` in a call that may change the list ([`ViewMut`]), `&ListCore` in one
/// that only reads it ([`ViewRead`]).
pub(super) struct ViewCx<'a, C> {
    pub(crate) core: C,
    info: ListInfo<'a>,
    requests: Vec<ListRequest>,
}

pub(super) type ViewMut<'a> = ViewCx<'a, &'a mut ListCore>;
pub(super) type ViewRead<'a> = ViewCx<'a, &'a ListCore>;

impl<'a> ViewMut<'a> {
    /// Asks the list to do `request` after the view's call.
    pub(super) fn request(&mut self, request: ListRequest) {
        self.requests.push(request);
    }

    /// The same context for reading only.
    pub(super) fn read(&self) -> ViewRead<'_> {
        ViewCx { core: &*self.core, info: self.info, requests: Vec::new() }
    }

    /// The drop target in a grid of rows (`row_at` finds the row under a window point, after the edge scroll): a
    /// folder row under the pointer (marked as the drop row), else the shown folder; `None` outside the list and
    /// for a folder dropped onto itself.
    pub(super) fn grid_drop_target(
        &mut self,
        p: V2,
        dragged: &[PathBuf],
        row_at: impl FnOnce(&ViewRead<'_>, V2) -> Option<usize>,
    ) -> Option<PathBuf> {
        if !self.core.viewport().body().contains(p) {
            return None;
        }
        self.core.viewport_mut().drag_scroll(p);
        if let Some(row) = row_at(&self.read(), p) {
            let item = self.core.shown().view()[row];
            if self.core.listing().item(item).is_dir() {
                let path = self.item_path(item);
                if dragged.contains(&path) {
                    return None;
                }
                self.core.viewport_mut().set_drop_row(Some(row));
                return Some(path);
            }
        }
        Some(self.core.folder().to_path_buf())
    }
}

impl<C: Deref<Target = ListCore>> ViewCx<'_, C> {
    /// The name shown for `item`: a drive's label in This PC, else its name.
    pub(super) fn display_name(&self, item: ItemIx) -> &str {
        self.info.display_name(&self.core, item)
    }

    /// Full path of item `i`: search hits lie in subfolders.
    pub(super) fn item_path(&self, i: ItemIx) -> PathBuf {
        self.info.item_path(&self.core, i)
    }

    /// Where item `i` lies, without building its path (for the icon cache).
    pub(super) fn item_at(&self, i: ItemIx) -> crate::icons::ItemAt<'_> {
        self.info.item_at(&self.core, i)
    }

    /// Item `i` as a file on this computer, for its own icon or thumbnail; `None` on a server, inside an archive and
    /// in This PC.
    pub(super) fn local_item(&self, i: ItemIx) -> Option<crate::icons::LocalItem<'_>> {
        self.info.local_item(&self.core, i)
    }

    /// The place an item is (drive, user folder), which picks its icon.
    pub(super) fn place(&self, item: ItemIx) -> Option<filemar_platform::PlaceIcon> {
        self.info.place(&self.core, item)
    }

    /// A network drive of This PC that does not answer.
    pub(super) fn is_unreachable(&self, item: ItemIx) -> bool {
        self.info.is_unreachable(item)
    }

    /// Opacity of an item: hidden, cut, unreachable and (while comparing) unchanged items are faded.
    pub(super) fn fade(&self, item: ItemIx, it: &FileItem) -> f32 {
        self.info.fade(&self.core, item, it)
    }

    pub(super) fn is_cut(&self, item: ItemIx) -> bool {
        self.info.is_cut(item)
    }

    /// The compare marks, while their item indices still mean the shown items.
    pub(super) fn compare_marks(&self) -> Option<&ItemVec<CompareMark>> {
        self.info.compare_marks(&self.core)
    }

    pub(super) fn folder_color(&self, item: ItemIx) -> Option<Rgb> {
        self.info.folder_color(&self.core, item)
    }

    /// The tags of `item` as bits by tag list position.
    pub(super) fn tag_mask(&self, item: ItemIx) -> TagMask {
        self.info.tag_mask(item)
    }

    /// Colors of the tag list positions.
    pub(super) fn tag_colors(&self) -> &[Rgba] {
        self.info.tag_colors()
    }

    /// Per item: its duplicate group's index + 1, 0 for unique files.
    pub(super) fn duplicate_marks(&self) -> ItemVec<u64> {
        self.info.duplicate_marks(&self.core)
    }

    /// Whether the size of folder `item` was calculated.
    pub(super) fn folder_size_known(&self, item: ItemIx) -> bool {
        self.info.folder_size_known(item)
    }

    /// Number of folders whose size is known.
    pub(super) fn sized_count(&self) -> usize {
        self.info.sized_count()
    }

    /// The search box filters the shown items (its text in the folder scope, or a quick filter).
    pub(super) fn is_filtered(&self) -> bool {
        self.info.is_filtered()
    }

    /// The search box's text while it filters the folder (it may be blank).
    pub(super) fn filter_text(&self) -> Option<&str> {
        self.info.filter_text()
    }

    /// A quick filter chip is on.
    pub(super) fn has_quick_filter(&self) -> bool {
        self.info.has_quick_filter()
    }

    /// Search results are shown instead of the folder's items.
    pub(super) fn in_search(&self) -> bool {
        self.info.in_search()
    }

    /// The items are being read, or will be when the list is shown; a running saved search counts too.
    pub(super) fn is_loading(&self) -> bool {
        self.info.is_loading(&self.core)
    }

    /// What a view built once from the items stands for (the index stamp and a running search's growth).
    pub(super) fn built_stamp(&self) -> BuiltStamp {
        self.info.built_stamp(&self.core)
    }

    /// The folder could not be read.
    pub(super) fn has_error(&self) -> bool {
        self.info.has_error()
    }

    /// The status bar's message, if it is an error.
    pub(super) fn error_message(&self) -> Option<&str> {
        self.info.error_message()
    }

    /// Space on the shown folder's drive, if known.
    pub(super) fn disk(&self) -> Option<DiskSpace> {
        self.info.disk()
    }

    /// What type-ahead collected while it is being typed.
    pub(super) fn type_ahead(&self) -> Option<&str> {
        self.info.type_ahead()
    }

    /// The text the search marks look for and whether it is a prefix (type-ahead), else the filter's text.
    pub(super) fn beam_query(&self) -> Option<(&str, bool)> {
        self.info.beam_query()
    }

    /// The timeline's unit saved with the folder's look (`None`: automatic).
    pub(super) fn timeline_unit(&self) -> Option<TimeUnit> {
        self.info.timeline_unit()
    }

    /// Paints why the list shows nothing (empty folder, no search results, an error) at the top of `clip`.
    pub(super) fn empty_message(&self, painter: &mut Painter, clip: Rect) {
        self.info.empty_message(&self.core, painter, clip);
    }
}

impl FileList {
    /// Makes a call into the views: `f` gets the view states, the view context and `cx`; the requests it made run
    /// afterwards. Every call of view code goes through here, and nothing else runs requests.
    pub(super) fn with_views<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut ViewStates, &mut ViewMut<'_>, &mut Context<Self>) -> R,
    ) -> R {
        let info = list_info!(self);
        let mut vcx = ViewCx { core: &mut self.core, info, requests: Vec::new() };
        let result = f(&mut self.views, &mut vcx, cx);
        let requests = vcx.requests;
        self.run_requests(requests, cx);
        result
    }

    /// The same for a call that only reads the list (tooltips, anchors, hit tests).
    pub(super) fn read_views<R>(&self, f: impl FnOnce(&ViewStates, &ViewRead<'_>) -> R) -> R {
        f(&self.views, &self.view_read())
    }

    /// The list as the views read it, for painting helpers the list shares with them (icons).
    pub(super) fn view_read(&self) -> ViewRead<'_> {
        ViewCx { core: &self.core, info: self.info(), requests: Vec::new() }
    }

    fn run_requests(&mut self, requests: Vec<ListRequest>, cx: &mut Context<Self>) {
        for request in requests {
            match request {
                ListRequest::Navigate { path, reselect } => {
                    self.navigate(path, cx);
                    if let Some(names) = reselect {
                        self.browsing.reselect(names);
                    }
                }
                ListRequest::GoUp => self.go_up(cx),
                ListRequest::OpenSelected => self.open_selected(cx),
                ListRequest::OpenPicked => self.open_picked(false, cx),
                ListRequest::SetMode(mode) => self.set_mode(mode, cx),
                ListRequest::SetTimelineUnit(unit) => self.edit_look(cx, |l| l.timeline_unit = Some(unit)),
                ListRequest::RebuildView => self.rebuild_view(),
                ListRequest::EndTypeAhead => self.interaction.type_ahead_mut().reset(),
            }
        }
    }
}
