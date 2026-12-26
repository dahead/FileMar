//! The file list of one tab: loading (streamed from a worker), sorting and hiding on index vectors, selection,
//! and the views (details, list, tiles, icons, and the drawn ones from the 3D landscape to the icicle), all
//! virtualized – only visible items are painted. The tab's [`ListPane`] shows it on one canvas ([`canvas`]), so
//! every view, the sticky column header, the rubber band and the hover/press/focus states share one geometry
//! ([`layout`]).
//! Navigation, reading and the cache of recently shown folders are in [`browsing`]; what the commands do with the
//! list is in [`actions`]; results of background work arrive in [`receive`].

mod actions;
mod annotations;
pub(crate) mod app_columns;
mod browsing;
pub(crate) use browsing::budget;
mod canvas;
mod columns;
mod compare_select;
mod content;
mod deep;
mod drag;
mod effects;
pub(in crate::list) use effects::Effects;
mod events;
pub(crate) use compare_select::HardLinkPlan;
pub(crate) use events::ListEvent;
mod finding;
mod grouping;
mod interaction;
pub(crate) mod item_targets;
mod keys;
mod lifecycle;
pub(in crate::list) use lifecycle::{Cleared, Lifecycle};
mod links;
mod list_info;
mod loader;
pub(crate) use loader::list_folder;
mod look;
pub(crate) use look::FolderViewState;
mod ops_api;
mod paging;
mod pane;
pub(crate) use pane::{ListPane, ShownList};
mod picks;
pub(crate) use filemar_view::paint::ERROR;
mod pointer;
pub(crate) mod prefetch;
mod pump;
mod read_error;
mod receive;
mod rename;
mod rename_editor;
mod shaping;
mod show;
mod stamp;
mod tag_view;
mod thumbs_ahead;
mod trash;
mod view;
mod view_cx;
mod view_mouse;
pub(crate) mod view_states;
mod worker_link;

// The list's API for the window code (status bar, drag & drop, clipboard, search box).
pub(crate) use actions::PatternAction;
pub(crate) use annotations::{CompareSelection, CompareShow, TagCheck, filter_mark_label, mark_color};
pub(crate) use filemar_view::core::ListingStamp;
pub(crate) use finding::{Scope, SearchKind};

use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use crate::list::view_states::ViewStates;
use crate::network::NetworkMonitor;
use filemar_core::settings::ModeId;
use filemar_core::settings::SortOrder;
use filemar_fs::listing::{DuplicateEntries, Hidden, ItemIx, ItemVec, Visibility};
use filemar_ui_base::page_turn::PageTurn;
use filemar_view::columns::{SortCx, order};
use gpui::{Context, FocusHandle};
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::Path;

pub(crate) struct FileList {
    /// What the views read and change.
    core: filemar_view::core::ListCore,
    /// "Group by" (the folder's look) and the groups of the shown items.
    grouping: grouping::Grouping,
    /// Zoom and columns of the shown folder's look.
    look: look::LookState,
    /// The read of the folder, its status, the cache of recently shown folders.
    browsing: browsing::Browsing,
    /// What the list knows about its items beside the listing: folder sizes, media facts, the cut and compare
    /// marks, the compare view, the place's labels, unreachable drives and cloud state, the trash entries and the
    /// real paths of the views over many folders.
    annotations: annotations::Annotations,
    /// The type-ahead text, the drag of the selection and the folder a drop would go to.
    interaction: interaction::Interaction,
    /// The inline rename (the field drawn by the pane).
    rename: rename_editor::RenameEditor,
    /// What the views need of the app (the views' port).
    host: &'static dyn filemar_view::view_host::ViewHost,
    /// The search box, its delay and the search results.
    finding: finding::Finding,
    /// The channel of the list's workers.
    link: worker_link::WorkerLink,
    /// The workers' results; the pane's task takes them.
    pump: pump::Pump,
    /// How far the thumbnails made ahead are, for the status bar.
    ahead: thumbs_ahead::AheadWatch,
    /// What was shown before giving way to what is shown now.
    page: PageTurn,
}

impl FileList {
    fn new(
        settings: &filemar_core::settings::Settings,
        host: &'static dyn filemar_view::view_host::ViewHost,
        wake: loader::Wake,
        views_link: filemar_view::view_link::ViewLink,
        cx: &mut Context<Self>,
    ) -> Self {
        let (pump, async_tx) = pump::Pump::new();
        budget::register(cx.entity().downgrade(), cx);
        let id = cx.entity_id();
        cx.on_release(move |list: &mut FileList, cx| {
            if let Some(generation) = list.core.content().icon_id()
                && cx.has_global::<crate::icons::Icons>()
            {
                cx.global_mut::<crate::icons::Icons>().release(generation);
            }
            crate::watch::FolderWatch::forget(id, cx);
        })
        .detach();
        let defaults = settings.list.default_look();
        FileList {
            core: filemar_view::core::ListCore::new(
                crate::app::views::registry().known(defaults.view),
                defaults.sort,
                Visibility {
                    hidden: Hidden::from_show_hidden(settings.list.show_hidden),
                    duplicates: DuplicateEntries::from_show_duplicate_entries(settings.list.show_duplicate_entries),
                },
                settings.list.folder_placement,
                views_link,
                cx.focus_handle(),
                id,
            ),
            grouping: grouping::Grouping::new(defaults.group_by),
            look: look::LookState::new(defaults),
            browsing: browsing::Browsing::new(),
            annotations: annotations::Annotations::new(
                Discovery::get(cx).locations().clone(),
                NetworkMonitor::get(cx).handle(),
            ),
            interaction: interaction::Interaction::new(),
            rename: rename_editor::RenameEditor::default(),
            host,
            finding: finding::Finding::new(settings),
            link: worker_link::WorkerLink::new(async_tx, wake),
            pump,
            ahead: thumbs_ahead::AheadWatch::default(),
            page: PageTurn::default(),
        }
    }

    pub(crate) fn focus_handle(&self) -> &FocusHandle {
        self.core.focus()
    }

    /// The shown place's text form as a path (empty without a place), for the window code that still takes paths.
    pub(crate) fn folder(&self) -> &Path {
        self.core.folder()
    }

    /// The shown place; none before the first one and while search results stand for no place.
    pub(crate) fn place(&self) -> Option<&filemar_fs::path::Place> {
        self.core.place()
    }

    pub(crate) fn mode(&self) -> ModeId {
        self.core.mode()
    }

    /// Whether the shown view has columns under a header (the details view): only it has its columns sized to fit.
    pub(crate) fn shows_columns(&self) -> bool {
        self.core.mode().classic().is_some_and(|c| c.shows_columns())
    }

    /// The classic view the list paints itself; a mode no view shows is the details view's.
    pub(in crate::list) fn classic_mode(&self) -> filemar_core::settings::ClassicMode {
        self.core.mode().classic().unwrap_or_default()
    }

    /// The items are being read, or will be when the list is shown (dropped for the memory budget).
    pub(crate) fn is_loading(&self) -> bool {
        self.info().is_loading(&self.core)
    }

    /// A read of the folder runs that has just begun, too short to be shown as loading.
    pub(crate) fn just_began_loading(&self) -> bool {
        self.browsing.just_began()
    }

    /// Follows settings changed elsewhere (menu, other windows): hidden items, duplicate entries, folder placement, the folder's look,
    /// the saved search shown, and the views hear of the change; folder colors and the tag list follow at the next
    /// paint (`Annotations::sync`).
    pub(in crate::list) fn sync_settings(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        self.sync_look(views, cx);
        let s = SettingsStore::read(cx);
        let mut fx = Effects::NONE;
        if self.core.shown().show_hidden() != s.list.show_hidden {
            self.core.set_show_hidden(s.list.show_hidden);
            fx |= Effects::REBUILD;
        }
        let duplicates = DuplicateEntries::from_show_duplicate_entries(s.list.show_duplicate_entries);
        if self.core.shown().duplicates() != duplicates {
            self.core.set_duplicates(duplicates);
            fx |= Effects::REBUILD;
        }
        if self.core.shown().folders() != s.list.folder_placement {
            self.core.set_folders(s.list.folder_placement);
            fx |= Effects::RESORT;
        }
        self.reshape(fx);
        self.sync_saved_search(cx);
        self.settings_to_views(views, cx);
    }

    /// The list's sort order.
    pub(crate) fn sort(&self) -> SortOrder {
        self.core.shown().sort()
    }

    /// Sorts the list by `sort` for this list only ([`Self::sort_by_user`] remembers it for the folder).
    pub(crate) fn set_sort(&mut self, sort: SortOrder, cx: &mut Context<Self>) {
        if self.core.shown().sort() != sort {
            self.core.set_sort(sort);
            self.apply(Effects::RESORT | Effects::NOTIFY, cx);
        }
    }

    pub(super) fn resort(&mut self) {
        let _span = filemar_ui_base::trace::span("sort");
        let ranks = self.sort_ranks();
        let (sort, folders) = (self.core.shown().sort(), self.core.shown().folders());
        self.core.change_order(|listing, order| {
            filemar_fs::listing::sort_indices(listing, order, &ranks, sort.direction, folders);
        });
        self.rebuild_view();
    }

    /// Every item's rank in the order of the column the list is sorted by, read with the list's facts.
    pub(super) fn sort_ranks(&self) -> ItemVec<u64> {
        let key = self.core.shown().sort().key;
        self.view_read(|view| {
            let cx = SortCx { listing: view.core.listing(), list: Some((view, view.row_facts())) };
            order::ranks(crate::app::columns::registry(), key, &cx)
        })
    }

    pub(super) fn rebuild_view(&mut self) {
        let mut view = self.core.take_shown();
        let filter = self.compiled_filter();
        let now = self.core.content().index_stamp();
        let inputs = shaping::ShapeInputs {
            visibility: Visibility {
                hidden: Hidden::from_show_hidden(self.core.shown().show_hidden() || self.saved_shows_hidden()),
                duplicates: self.core.shown().duplicates(),
            },
            // A view may keep subfolders with matches below them (the landscape's search beams).
            deep: if filter.is_some() { self.finding.kept_while_filtering(self.core.mode()) } else { HashSet::new() },
            filter,
            compare: self.annotations.compare().stage(now),
            tag: self.annotations.tag_stage(self.finding.find().quick().tag.as_ref(), now),
        };
        let counts = shaping::shape(self.core.listing(), self.core.shown().order(), &inputs, &mut view);
        self.annotations.compare_mut().set_filtered(counts);
        // Groups after the chips: `Grouping` writes its rows for exactly the items that stay.
        self.apply_groups(&mut view);
        // What is not shown leaves the selection.
        self.core.set_shown(view);
    }

    /// Selects these names once the running reload is done (new items from extract or compress).
    pub(crate) fn reselect_names(&mut self, names: Vec<OsString>) {
        if !names.is_empty() {
            self.browsing.reselect(names);
        }
    }

    fn apply_reselect(&mut self, cx: &mut Context<Self>) {
        let Some(names) = self.browsing.take_reselect() else { return };
        let rename = self.rename.take_after_reselect();
        if names.is_empty() {
            return;
        }
        let listing = self.core.listing();
        let by_name: HashMap<&OsStr, ItemIx> =
            self.core.shown().view().iter().map(|&i| (listing.os_name(i), i)).collect();
        let items: Vec<ItemIx> = names.iter().filter_map(|name| by_name.get(name.as_os_str()).copied()).collect();
        let first = items.first().copied();
        self.core.select().exactly(items);
        if first.is_none() {
            // All of them are gone (deleted): the cursor stays where the read put it, at the nearest item left.
            return;
        }
        self.core.select().set_cursor(first);
        self.core.select().set_anchor(first);
        self.core.viewport_mut().scroll_mut().to_item = first;
        if rename && first.is_some() {
            self.begin_listed_rename(cx);
        }
    }
}
