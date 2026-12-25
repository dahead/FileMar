//! File drag & drop on GPUI's own drag system. A drag started in a file list carries a [`FileDrag`] (filled with
//! the selection when the drag starts, [`start_drag`]); files dragged in from other applications arrive as GPUI's
//! [`ExternalPaths`]. Every drop target (folder items, the list background, tabs, sidebar entries, breadcrumbs) is
//! made with [`target`]: it highlights while the drag is over it (only where a drop would do something) and runs
//! the copy or move into its folder on release. The innermost target under the pointer wins. Other targets take
//! the items without moving them: a tag ([`tag_target`]), the shelf ([`shelf_target`]) and the favorites
//! ([`favorites_target`]).
//!
//! Effect rules (Explorer): nothing into one of the dragged folders, nothing into the folder the items come from
//! (except a copy on request); Ctrl copies, Shift moves (on a Mac Option and Cmd); otherwise items move within one drive and are copied to
//! another one. Files from other programs are copied unless a move is asked for: GPUI does not say which effects the source
//! allows, and a source that only offers a copy (a viewer, a mail attachment) would lose its file. Items inside a
//! ZIP file are extracted on a worker when the drag starts and can only be copied.
//!
//! The badge next to the pointer ("Move to Documents · 3 items") is the drag's view ([`DragBadge`]); it shows the
//! target found while painting the previous frame ([`begin_frame`] hands it over, a changed target asks for
//! one more frame); both live in the GPUI global `DropHover`.
use crate::app_state::settings_store::SettingsStore;
use filemar_core::navigation::{Favorite, FavoriteSlot};
use filemar_fs::listing::{ItemKind, stat_std};
use filemar_fs::path::{Item, ItemPath, LocalPath, MountPoints, Place};
use filemar_fs::tags::TagId;
use filemar_fs::transfer::TransferMode;
use filemar_platform::dnd::{DropEffect, DropWish};
use filemar_ui_base::place_label::PlaceLabel as _;
use filemar_view::view_roles::{DraggedItem, DropTaker};
use gpui::{
    App, AppContext as _, Context, Div, Entity, ExternalPaths, InteractiveElement, IntoElement, ParentElement as _,
    Pixels, Point, Render, Rgba, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
mod extraction;
pub(crate) use extraction::{Extraction, Prepared};

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The window's side of drag and drop: what a drop does in the window it lands in. The window layer implements it
/// and installs it once at the start ([`set_host`]); before that, drops do nothing.
pub(crate) trait DropHost {
    /// The UI font of `window`, for the drag's badge.
    fn ui_font(&self, window: &Window, cx: &App) -> Option<gpui::SharedString>;
    /// Whether a drag from outside carries a window's tabs instead of files.
    fn carries_tabs(&self, paths: &ExternalPaths) -> bool;
    /// A drop of `paths` on `window`: when it carries tabs, they come to the window (true: the drop is handled).
    fn drop_tabs(&self, paths: &ExternalPaths, window: &mut Window, cx: &mut App) -> bool;
    /// The dropped `paths` get the tag `tag`.
    fn tag(&self, paths: Vec<PathBuf>, tag: &TagId, window: &mut Window, cx: &mut App);
    /// Links to the dragged items in `folder`.
    fn link(&self, drag: &Drag, folder: LocalPath, window: &mut Window, cx: &mut App);
    /// Copies or moves the dragged items into `folder` as an operation of `window` (items of an archive from their
    /// extracted copies, waiting for them if the extraction still runs).
    fn transfer(&self, mode: TransferMode, drag: &Drag, folder: ItemPath, window: &mut Window, cx: &mut App);
}

struct Host(&'static dyn DropHost);

impl gpui::Global for Host {}

/// Installs the window's side of drag and drop (once, at the start).
pub(crate) fn set_host(host: &'static dyn DropHost, cx: &mut App) {
    cx.set_global(Host(host));
}

fn host(cx: &App) -> Option<&'static dyn DropHost> {
    cx.try_global::<Host>().map(|h| h.0)
}

/// What a list puts on its rows with `.on_drag(list.file_drag().clone(), drop::start_drag)`: one per list,
/// cloned per row (a reference count), filled with the selection when a drag starts.
#[derive(Clone, Default)]
pub(crate) struct FileDrag(Rc<RefCell<Option<Arc<Drag>>>>);

/// Where the selection of a drag comes from: the list fills it when [`start_drag`] asks.
pub(crate) trait DragSource {
    /// What a drag starting now carries.
    fn dragged(&self, cx: &App) -> Dragged;
}

/// What a drag started in filemar carries.
pub(crate) struct Dragged {
    items: Vec<Item>,
    origin: DragOrigin,
}

impl Dragged {
    /// A drag of nothing: every drop target ignores it.
    pub(crate) fn nothing() -> Dragged {
        Dragged::places(Vec::new())
    }

    /// Items of a folder on this computer or on a server.
    pub(crate) fn places(items: Vec<Item>) -> Dragged {
        Dragged { items, origin: DragOrigin::Places }
    }

    /// Items inside an archive: a worker starts extracting their copies now.
    pub(crate) fn archive(items: Vec<Item>) -> Dragged {
        let inside = items.iter().filter_map(|i| crate::archive::item_location(&i.path)).collect();
        Dragged { items, origin: DragOrigin::Archive(Extraction::start(inside)) }
    }

    /// Items of the shelf.
    pub(crate) fn shelf(items: Vec<Item>) -> Dragged {
        Dragged { items, origin: DragOrigin::Shelf }
    }
}

/// Where the items of a drag started in filemar come from.
enum DragOrigin {
    /// A folder on this computer or on a server.
    Places,
    /// Inside an archive: their extracted copies are dropped, and they can only be copied.
    Archive(Arc<Extraction>),
    /// The shelf: wherever they are dropped, they leave it.
    Shelf,
}

/// What a file drag carries.
enum Load {
    /// Items of a list or of the shelf of filemar.
    Own(Dragged),
    /// Files of another program ([`ExternalPaths`]): only their paths, the kinds are not known. Moved only with
    /// Shift.
    External(Arc<[PathBuf]>),
}

impl FileDrag {
    /// An empty drag for one list (filled when a drag starts).
    pub(crate) fn new() -> Self {
        FileDrag::default()
    }

    pub(crate) fn current(&self) -> Option<Arc<Drag>> {
        self.0.borrow().clone()
    }

    /// Fills the drag with the items being dragged (call from the `on_drag` constructor, see [`start_drag`]).
    pub(crate) fn fill(&self, dragged: Dragged, cx: &App) -> Arc<Drag> {
        let drag = Arc::new(Drag::new(Load::Own(dragged), cx));
        *self.0.borrow_mut() = Some(drag.clone());
        drag
    }
}

/// Names one file drag of the process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DragId(u64);

impl DragId {
    fn next() -> DragId {
        static LAST: AtomicU64 = AtomicU64::new(0);
        DragId(LAST.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

/// A file drag: the items, where they come from and what is needed for the move-or-copy rule.
pub(crate) struct Drag {
    id: DragId,
    load: Load,
    /// The dragged items on this computer or on a server, read once when the drag is made; none for items inside an
    /// archive.
    sources: Vec<ItemPath>,
    /// The volumes known when the drag started.
    mounts: Arc<MountPoints>,
}

/// Where a drop would go and what it would do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DropTarget {
    /// Into `folder`, doing `effect` (never [`DropEffect::None`]: that is [`DropTarget::Refused`]).
    Folder { folder: Place, effect: DropEffect },
    /// The shelf takes the items (the badge says so instead of naming a folder).
    Shelf,
    /// The items become favorites.
    Favorites,
    /// Something in a view takes the items; the badge says what it does with them.
    Taker(gpui::SharedString),
    /// Nothing takes the items here.
    Refused,
}

impl DropTarget {
    /// The target of a drop into `folder` doing `effect`.
    fn folder(folder: &Place, effect: DropEffect) -> DropTarget {
        match effect {
            DropEffect::None => DropTarget::Refused,
            effect => DropTarget::Folder { folder: folder.clone(), effect },
        }
    }
}

/// The target found while painting this frame, and the one the badge shows (found in the previous frame).
#[derive(Default)]
struct DropHover {
    found: Option<DropTarget>,
    shown: Option<DropTarget>,
}

impl gpui::Global for DropHover {}

impl Drag {
    /// The items of a drag started in filemar; none for files of another program, whose kinds are not known.
    fn items(&self) -> &[Item] {
        match &self.load {
            Load::Own(dragged) => &dragged.items,
            Load::External(_) => &[],
        }
    }

    fn new(load: Load, cx: &App) -> Self {
        let source = |path: &PathBuf| crate::archive::item_path(path);
        let sources = match &load {
            // Items inside an archive have no path of their own to move, link or take off the shelf.
            Load::Own(Dragged { origin: DragOrigin::Archive(_), .. }) => Vec::new(),
            Load::Own(Dragged { items, origin: DragOrigin::Places | DragOrigin::Shelf }) => {
                items.iter().filter_map(|i| source(&i.path)).collect()
            }
            Load::External(paths) => paths.iter().filter_map(source).collect(),
        };
        Drag { id: DragId::next(), load, sources, mounts: crate::app_state::discovery::current_mounts(cx) }
    }

    /// The paths of the dragged items.
    pub(crate) fn paths(&self) -> Vec<PathBuf> {
        match &self.load {
            Load::Own(dragged) => dragged.items.iter().map(|i| i.path.clone()).collect(),
            Load::External(paths) => paths.to_vec(),
        }
    }

    /// How many items are dragged.
    fn count(&self) -> usize {
        match &self.load {
            Load::Own(dragged) => dragged.items.len(),
            Load::External(paths) => paths.len(),
        }
    }

    /// Where the items of a drag started in filemar come from.
    fn origin(&self) -> Option<&DragOrigin> {
        match &self.load {
            Load::Own(dragged) => Some(&dragged.origin),
            Load::External(_) => None,
        }
    }

    /// The dragged items on this computer or on a server; none for items inside an archive.
    pub(crate) fn sources(&self) -> &[ItemPath] {
        &self.sources
    }

    pub(crate) fn id(&self) -> DragId {
        self.id
    }

    /// The real files the drag hands on, and how far they are.
    pub(crate) fn prepared(&self) -> Prepared<'_> {
        self.extraction().map_or(Prepared::NotNeeded, |e| e.state())
    }

    /// Items from an archive: the extraction of their copies.
    pub(crate) fn extraction(&self) -> Option<&Arc<Extraction>> {
        match self.origin()? {
            DragOrigin::Archive(extraction) => Some(extraction),
            DragOrigin::Places | DragOrigin::Shelf => None,
        }
    }

    /// The extracted copies are handed on (a drop, a drag out of the window): they stay until filemar exits.
    pub(crate) fn keep_copies(&self) {
        if let Some(extraction) = self.extraction() {
            extraction.keep();
        }
    }

    /// Dragged out of the shelf: a drop takes them off it.
    pub(crate) fn is_from_shelf(&self) -> bool {
        matches!(self.origin(), Some(DragOrigin::Shelf))
    }

    /// Whether the shelf takes the items: not its own, nor items inside an archive (they have no path to keep).
    pub(crate) fn shelf_takes(&self) -> bool {
        let takes = match self.origin() {
            Some(DragOrigin::Places) | None => true,
            Some(DragOrigin::Archive(_) | DragOrigin::Shelf) => false,
        };
        takes && self.count() > 0
    }

    /// Whether the items can become favorites: not items inside an archive (no favorite points into one).
    fn favorites_take(&self) -> bool {
        self.extraction().is_none() && self.count() > 0
    }

    /// Files dragged in from another program.
    pub(crate) fn external(paths: &ExternalPaths, cx: &App) -> Self {
        Drag::new(Load::External(paths.paths().into()), cx)
    }

    /// The effect of a drop no key says more about, into a folder on the items' drive (`same_drive`) or
    /// on another one.
    fn plain_effect(&self, same_drive: bool) -> DropEffect {
        match self.origin() {
            Some(DragOrigin::Places | DragOrigin::Shelf) if same_drive => DropEffect::Move,
            Some(DragOrigin::Places | DragOrigin::Shelf) => DropEffect::Copy,
            // The archive itself stays as it is.
            Some(DragOrigin::Archive(_)) => DropEffect::Copy,
            // The program the files come from may only offer a copy.
            None => DropEffect::Copy,
        }
    }

    /// The effect of dropping into `folder` when the keys held ask for `wish`.
    pub(crate) fn effect_into(&self, folder: &Place, wish: DropWish) -> DropEffect {
        // Only a folder on this computer or a server takes items.
        let Some(target) = folder.item_path() else { return DropEffect::None };
        if self.count() == 0 {
            return DropEffect::None;
        }
        let case = self.mounts.case();
        if self.sources.iter().any(|source| target.is_under(source, case)) {
            return DropEffect::None;
        }
        let first = self.sources.first();
        let same_folder = first.and_then(ItemPath::parent).is_some_and(|p| p.same(&target, case));
        // Links only from items on this computer into a folder on it: not to items inside an archive, nor to or from
        // a server.
        let in_archive = self.extraction().is_some();
        let linkable = !in_archive && folder.items_local() && first.is_some_and(ItemPath::is_local);
        if wish == DropWish::Link && linkable {
            return DropEffect::Link;
        }
        if in_archive {
            // Items of an archive are copied out; the archive itself stays as it is.
            return if same_folder { DropEffect::None } else { DropEffect::Copy };
        }
        if same_folder {
            // A copy asked for duplicates in place ("name - Copy"); anything else would do nothing.
            return if wish == DropWish::Copy { DropEffect::Copy } else { DropEffect::None };
        }
        match wish {
            DropWish::Copy => DropEffect::Copy,
            DropWish::Move => DropEffect::Move,
            DropWish::Usual | DropWish::Link => {
                self.plain_effect(first.is_some_and(|first| self.same_drive(first, &target)))
            }
        }
    }

    /// Both paths are on one known volume, or on one server (a move there is a rename). Paths on no known volume
    /// (an unmapped share, a volume that came after the drag started) may be on two different ones, so they never
    /// count as one: such a drop copies.
    fn same_drive(&self, a: &ItemPath, b: &ItemPath) -> bool {
        match (a, b) {
            (ItemPath::Local(a), ItemPath::Local(b)) => self.mounts.same_volume(a, b),
            (ItemPath::Remote(a), ItemPath::Remote(b)) => a.server == b.server,
            (ItemPath::Local(_), ItemPath::Remote(_)) | (ItemPath::Remote(_), ItemPath::Local(_)) => false,
        }
    }
}

fn wish(window: &Window) -> DropWish {
    let held = filemar_ui_base::keys::modifiers(&window.modifiers());
    DropWish::of(held, filemar_ui_base::keys::keyboard())
}

/// The `on_drag` constructor for file lists: fills the drag from `source` and returns the badge that follows the
/// pointer. `source` is the list entity.
pub(crate) fn start_drag<S: DragSource + 'static>(
    source: Entity<S>,
) -> impl Fn(&FileDrag, Point<Pixels>, &mut Window, &mut App) -> Entity<DragBadge> {
    move |drag, offset, window, cx| {
        let dragged = source.read(cx).dragged(cx);
        begin(drag, dragged, offset, window, cx)
    }
}

/// Fills `drag` with what is dragged and returns the badge that follows the pointer, which holds the dragged element
/// at `offset`.
fn begin(
    drag: &FileDrag,
    dragged: Dragged,
    offset: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<DragBadge> {
    let filled = drag.fill(dragged, cx);
    *cx.default_global::<DropHover>() = DropHover::default();
    let font = host(cx).and_then(|h| h.ui_font(window, cx));
    cx.new(|_| DragBadge { drag: Some(filled), offset, font })
}

/// Makes `element` of a view something to drag files out with: `items` says which when the drag starts.
pub(crate) fn drag_out(element: Stateful<Div>, items: impl Fn(&App) -> Vec<DraggedItem> + 'static) -> Stateful<Div> {
    element
        .on_drag(FileDrag::new(), move |drag, offset, window, cx| {
            let items = items(cx).into_iter().map(|item| Item::new(item.path.into_path_buf(), item.kind)).collect();
            begin(drag, Dragged::places(items), offset, window, cx)
        })
        .external_drag_payload::<FileDrag>(external_payload)
}

/// Start of a window's frame: the target found while painting the last frame goes to the badge.
pub(crate) fn begin_frame(cx: &mut App) {
    let hover = cx.default_global::<DropHover>();
    hover.shown = hover.found.take();
}

/// Whether a drag from outside carries a window's tabs instead of files.
pub(crate) fn carries_tabs(paths: &ExternalPaths, cx: &App) -> bool {
    host(cx).is_some_and(|h| h.carries_tabs(paths))
}

/// Where a drop on the file list goes: the list finds it while the drag moves over it and keeps it for the drop.
#[derive(Clone)]
pub(crate) enum DropGoal {
    /// Copied, moved or linked into this folder.
    Folder(Place),
    /// Something in the shown view takes the items itself.
    Taker(Rc<dyn DropTaker>),
}

impl DropGoal {
    /// `drag` is over it: the badge shows what a drop does. Called from an event handler (not while painting), so it
    /// asks for a new frame with `refresh`.
    pub(crate) fn hover(&self, drag: &Drag, window: &mut Window, cx: &mut App) {
        let target = match self {
            DropGoal::Folder(folder) => DropTarget::folder(folder, drag.effect_into(folder, wish(window))),
            DropGoal::Taker(taker) => DropTarget::Taker(taker.label()),
        };
        let hover = cx.default_global::<DropHover>();
        let changed = hover.shown.as_ref() != Some(&target);
        hover.found = Some(target);
        if changed {
            window.refresh();
        }
    }

    /// `drag` is dropped on it.
    pub(crate) fn take(self, drag: &Drag, window: &mut Window, cx: &mut App) {
        match self {
            DropGoal::Folder(folder) => drop_into(drag, &folder, window, cx),
            DropGoal::Taker(taker) => match &drag.load {
                Load::Own(dragged) => {
                    let items = dragged.items.iter().cloned().filter_map(dragged_item).collect();
                    taker.take(items, cx);
                }
                Load::External(paths) => read_kinds(paths.to_vec(), cx, move |items, cx| {
                    taker.take(items.into_iter().filter_map(dragged_item).collect(), cx);
                }),
            },
        }
    }
}

fn dragged_item(item: Item) -> Option<DraggedItem> {
    Some(DraggedItem { path: crate::archive::item_path(&item.path)?, kind: item.kind })
}

/// Hands another program's files to `done` once a worker has read their kinds.
fn read_kinds(paths: Vec<PathBuf>, cx: &mut App, done: impl FnOnce(Vec<Item>, &mut App) + 'static) {
    let item = |p: PathBuf| Item { kind: stat_std(&p).map_or(ItemKind::File, |m| m.kind), path: p };
    let task = cx.background_executor().spawn(async move { paths.into_iter().map(item).collect::<Vec<_>>() });
    cx.spawn(async move |cx| {
        let items = task.await;
        cx.update(|cx| done(items, cx));
    })
    .detach();
}

fn hover(target: DropTarget, window: &Window, cx: &mut App) {
    let hover = cx.default_global::<DropHover>();
    if hover.shown.as_ref() != Some(&target) {
        window.request_animation_frame();
    }
    hover.found = Some(target);
}

/// Makes `element` a drop target for files into `folder`: highlighted with `highlight` while a drop there would do
/// something, copying or moving on release. `None` refuses every drop (read-only folders) and hides targets
/// behind it.
pub(crate) fn target<E: InteractiveElement>(element: E, folder: Option<Place>, highlight: Rgba) -> E {
    let folder: Rc<Option<Place>> = Rc::new(folder);
    let (f1, f2, f3, f4) = (folder.clone(), folder.clone(), folder.clone(), folder);
    element
        .drag_over::<FileDrag>(move |style, drag, window, cx| {
            let Some(d) = drag.current() else { return style };
            over(&d, f1.as_ref().as_ref(), style, highlight, window, cx)
        })
        .drag_over::<ExternalPaths>(move |style, paths, window, cx| {
            // Tabs another window's drag carries are no files.
            if host(cx).is_some_and(|h| h.carries_tabs(paths)) {
                return style;
            }
            let d = Drag::external(paths, cx);
            over(&d, f2.as_ref().as_ref(), style, highlight, window, cx)
        })
        .on_drop::<FileDrag>(move |drag, window, cx| {
            if let (Some(d), Some(folder)) = (drag.current(), f3.as_ref()) {
                drop_into(&d, folder, window, cx);
            }
        })
        .on_drop::<ExternalPaths>(move |paths, window, cx| {
            if host(cx).is_some_and(|h| h.drop_tabs(paths, window, cx)) {
                return;
            }
            if let Some(folder) = f4.as_ref() {
                let d = Drag::external(paths, cx);
                drop_into(&d, folder, window, cx);
            }
        })
}

/// A drop target that gives the dropped items the tag `tag` (the navigation pane's Tags section).
pub(crate) fn tag_target<E: InteractiveElement>(element: E, tag: TagId, highlight: Rgba) -> E {
    let tag = Rc::new(tag);
    let other = tag.clone();
    element
        .drag_over::<FileDrag>(
            move |style, drag, _, _| if drag.current().is_some() { style.bg(highlight) } else { style },
        )
        .drag_over::<ExternalPaths>(move |style, paths, _, cx| {
            if host(cx).is_some_and(|h| h.carries_tabs(paths)) { style } else { style.bg(highlight) }
        })
        .on_drop::<FileDrag>(move |drag, window, cx| {
            if let Some(d) = drag.current() {
                tag_dropped(d.paths(), &tag, window, cx);
            }
        })
        .on_drop::<ExternalPaths>(move |paths, window, cx| {
            if !host(cx).is_some_and(|h| h.drop_tabs(paths, window, cx)) {
                tag_dropped(paths.paths().to_vec(), &other, window, cx);
            }
        })
}

/// A drop target that puts the dropped items on the shelf (its button, drop zone and panel), highlighted with
/// `highlight` while a drop there would add something. Items inside a ZIP file and items dragged out of the shelf
/// itself are refused.
pub(crate) fn shelf_target<E: InteractiveElement>(element: E, highlight: Rgba) -> E {
    let shelf = |window: &Window, cx: &mut App| {
        hover(DropTarget::Shelf, window, cx);
    };
    element
        .drag_over::<FileDrag>(move |style, drag, window, cx| match drag.current() {
            Some(d) if d.shelf_takes() => {
                shelf(window, cx);
                style.bg(highlight)
            }
            _ => style,
        })
        .drag_over::<ExternalPaths>(move |style, paths, window, cx| {
            if host(cx).is_some_and(|h| h.carries_tabs(paths)) {
                return style;
            }
            shelf(window, cx);
            style.bg(highlight)
        })
        .on_drop::<FileDrag>(move |drag, _, cx| {
            if let Some(d) = drag.current().filter(|d| d.shelf_takes()) {
                crate::shelf::add(d.items().to_vec(), cx);
            }
        })
        .on_drop::<ExternalPaths>(move |paths, window, cx| {
            if !host(cx).is_some_and(|h| h.drop_tabs(paths, window, cx)) {
                crate::shelf::add_unknown(paths.paths().to_vec(), cx);
            }
        })
}

/// A drop target that makes the dropped folders and files favorites at `slot` (the navigation pane's Favorites
/// section: its header, the line of the empty section, the gaps between its rows), drawn with `mark` while a drop
/// there would add something. Items inside an archive are refused; items that are favorites already stay where
/// they are.
pub(crate) fn favorites_target<E: InteractiveElement>(
    element: E,
    slot: FavoriteSlot,
    mark: impl Fn(gpui::StyleRefinement) -> gpui::StyleRefinement + Clone + 'static,
) -> E {
    let other = mark.clone();
    element
        .drag_over::<FileDrag>(move |style, drag, window, cx| match drag.current() {
            Some(d) if d.favorites_take() => {
                hover(DropTarget::Favorites, window, cx);
                mark(style)
            }
            _ => style,
        })
        .drag_over::<ExternalPaths>(move |style, paths, window, cx| {
            if host(cx).is_some_and(|h| h.carries_tabs(paths)) {
                return style;
            }
            hover(DropTarget::Favorites, window, cx);
            other(style)
        })
        .on_drop::<FileDrag>(move |drag, _, cx| {
            if let Some(d) = drag.current().filter(|d| d.favorites_take()) {
                add_favorites(d.items(), slot, cx);
            }
        })
        .on_drop::<ExternalPaths>(move |paths, window, cx| {
            if host(cx).is_some_and(|h| h.drop_tabs(paths, window, cx)) {
                return;
            }
            read_kinds(paths.paths().to_vec(), cx, move |items, cx| add_favorites(&items, slot, cx));
        })
}

/// Makes `items` favorites at `slot`, in their order.
fn add_favorites(items: &[Item], slot: FavoriteSlot, cx: &mut App) {
    let targets: Vec<_> = items.iter().filter_map(|i| crate::archive::favorite_target(&i.path, i.kind)).collect();
    let case = filemar_platform::current().path_case();
    let added = SettingsStore::change_if(cx, |s| {
        let list = &mut s.navigation.favorites;
        targets.into_iter().filter(|target| list.insert(Favorite::new(target.clone()), slot, case)).count() > 0
    });
    if added {
        cx.refresh_windows();
    }
}

fn tag_dropped(paths: Vec<PathBuf>, tag: &TagId, window: &mut Window, cx: &mut App) {
    if let Some(host) = host(cx) {
        host.tag(paths, tag, window, cx);
    }
}

fn over(
    drag: &Drag,
    folder: Option<&Place>,
    style: gpui::StyleRefinement,
    highlight: Rgba,
    window: &Window,
    cx: &mut App,
) -> gpui::StyleRefinement {
    let target = match folder {
        Some(folder) => DropTarget::folder(folder, drag.effect_into(folder, wish(window))),
        None => DropTarget::Refused,
    };
    let takes = target != DropTarget::Refused;
    // A gap between two favorites lies over the edges of their rows and is painted after them: while the last
    // frame found the drop there, the row leaves the marking to the gap. Whether the gap still has the pointer
    // shows once this frame is painted.
    let hovered = cx.default_global::<DropHover>();
    if hovered.shown == Some(DropTarget::Favorites) {
        hovered.found = Some(target);
        window.defer(cx, |window, cx| {
            let hovered = cx.default_global::<DropHover>();
            if hovered.found != hovered.shown {
                window.refresh();
            }
        });
        return style;
    }
    hover(target, window, cx);
    if takes { style.bg(highlight) } else { style }
}

/// Runs the drop of `drag` into `folder`: a copy or move operation for the window's undo stack. ZIP items are
/// copied from their extracted files (waiting for them in the background if the extraction is still running).
pub(crate) fn drop_into(drag: &Drag, folder: &Place, window: &mut Window, cx: &mut App) {
    let effect = drag.effect_into(folder, wish(window));
    if drag.is_from_shelf() && effect != DropEffect::None {
        crate::shelf::remove(&drag.sources, cx);
    }
    let Some(host) = host(cx) else { return };
    let mode = match (effect, folder) {
        (DropEffect::Copy, _) => TransferMode::Copy,
        (DropEffect::Move, _) => TransferMode::Move,
        (DropEffect::Link, Place::Folder(folder)) => return host.link(drag, folder.clone(), window, cx),
        (DropEffect::Link | DropEffect::None, _) => return,
    };
    if let Some(folder) = folder.item_path() {
        host.transfer(mode, drag, folder, window, cx);
    }
}

/// For `.external_drag_payload::<FileDrag>(crate::drop::external_payload)` on list rows: what GPUI hands to the
/// system when the drag leaves the window (Wayland, macOS). ZIP items go as their extracted copies once ready.
pub(crate) fn external_payload(drag: &FileDrag, _: &mut Window, _: &mut App) -> Option<gpui::ExternalDragPayload> {
    let drag = drag.current()?;
    let files: Vec<Item> = match drag.prepared() {
        Prepared::NotNeeded => drag.items().to_vec(),
        Prepared::Ready(paths) => {
            drag.keep_copies();
            let kind = |p: &LocalPath| if p.is_dir() { ItemKind::Folder } else { ItemKind::File };
            paths.iter().map(|p| Item::new(p.to_path_buf(), kind(p))).collect()
        }
        Prepared::Pending | Prepared::Failed => return None,
    };
    // The system's drag takes each path with whether it is a folder.
    let entries: Vec<(PathBuf, bool)> = files.into_iter().map(|i| (i.path, i.kind.is_folder())).collect();
    Some(gpui::ExternalDragPayload::Files(gpui::FileDragPaths::new(entries)))
}

/// The view that follows the pointer during a drag: "Move to Documents · 3 items" for the target under it.
pub(crate) struct DragBadge {
    drag: Option<Arc<Drag>>,
    /// Pointer position inside the dragged row (the view is placed at the row's origin).
    offset: Point<Pixels>,
    font: Option<gpui::SharedString>,
}

impl Render for DragBadge {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let target = cx.try_global::<DropHover>().and_then(|h| h.shown.clone());
        let n = self.drag.as_ref().map_or(0, |d| d.count());
        let label = target.and_then(|t| match t {
            DropTarget::Folder { folder, effect } => effect_label(effect, &folder),
            DropTarget::Shelf => Some(filemar_i18n::t("shelf.drop_label").to_owned()),
            DropTarget::Favorites => Some(filemar_i18n::t("common.add_favorites").to_owned()),
            DropTarget::Taker(label) => Some(label.to_string()),
            DropTarget::Refused => None,
        });
        let Some(label) = label else { return div() };
        let text = if n == 1 { label } else { filemar_i18n::tn!("ops.items", n, label, n) };
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        use filemar_ui_base::theme::look::{Dress as _, Part, State};
        use filemar_ui_base::theme::metrics as m;
        div().pl(self.offset.x + px(16.0)).pt(self.offset.y + px(20.0)).child(
            div()
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .border_1()
                .dress(&p.surface(Part::Popup, State::Rest))
                .text_size(px(m::FONT_SMALL))
                .text_color(p.text)
                .whitespace_nowrap()
                .when_some(self.font.clone(), |d, font| d.font_family(font))
                .child(text),
        )
    }
}

/// Text for the drag badge: "Move to Documents" / "Copy to Documents".
fn effect_label(effect: DropEffect, folder: &Place) -> Option<String> {
    // A folder that takes items is no saved search: no saved search names it.
    let name = folder.label(&[]);
    match effect {
        DropEffect::Copy => Some(filemar_i18n::tf!("ops.copy_to_x", name)),
        DropEffect::Move => Some(filemar_i18n::tf!("ops.move_to_x", name)),
        DropEffect::Link => Some(filemar_i18n::tf!("ops.create_link", name)),
        DropEffect::None => None,
    }
}
