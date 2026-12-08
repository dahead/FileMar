//! File drag & drop on GPUI's own drag system. A drag started in a file list carries a [`FileDrag`] (filled with
//! the selection when the drag starts, [`start_drag`]); files dragged in from other applications arrive as GPUI's
//! [`ExternalPaths`]. Every drop target (folder items, the list background, tabs, sidebar entries, breadcrumbs) is
//! made with [`target`]: it highlights while the drag is over it (only where a drop would do something) and runs
//! the copy or move into its folder on release. The innermost target under the pointer wins.
//!
//! Effect rules (Explorer): nothing into one of the dragged folders, nothing into the folder the items come from
//! (except a copy with Ctrl); Ctrl copies, Shift moves; otherwise items move within one drive and are copied to
//! another one. Files from other programs are copied unless Shift is held: GPUI does not say which effects the source
//! allows, and a source that only offers a copy (a viewer, a mail attachment) would lose its file. Items inside a
//! ZIP file are extracted on a worker when the drag starts and can only be copied.
//!
//! The badge next to the pointer ("Move to Documents · 3 items") is the drag's view ([`DragBadge`]); it shows the
//! target found while painting the previous frame ([`begin_frame`] hands it over, a changed target asks for
//! one more frame); both live in the GPUI global `DropHover`.
use crate::app_state::settings_store::SettingsStore;
use crate::remote_files::MaterializeError;
use filemar_fs::listing::ItemKind;
use filemar_fs::path::{Item, ItemLocation, ItemPath, LocalPath, MountPoints, Place};
use filemar_fs::tags::TagId;
use filemar_fs::transfer::TransferMode;
use filemar_platform::dnd::{DragKeys, DropEffect};
use filemar_ui_base::place_label::PlaceLabel as _;
use gpui::{
    App, AppContext as _, Context, Entity, ExternalPaths, InteractiveElement, IntoElement, ParentElement as _, Pixels,
    Point, Render, Rgba, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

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

/// Real files for items that only exist inside an archive (extracted to a temporary folder), or the error.
pub(crate) type Prepared = Arc<Extraction>;

/// The extracted copies of a drag out of an archive, made by a worker started with the drag. Every drag start
/// makes one: a drag that ends without using them (released on the list it came from, Esc) stops the worker and
/// removes its folder, instead of leaving a full copy in the temporary folder until exit.
#[derive(Default)]
pub(crate) struct Extraction {
    copies: Arc<Copies>,
    control: filemar_fs::control::Control,
    used: std::sync::atomic::AtomicBool,
}

/// What the worker fills in.
#[derive(Default)]
struct Copies {
    result: OnceLock<Result<Vec<LocalPath>, MaterializeError>>,
    temp: std::sync::Mutex<Option<PathBuf>>,
}

impl Copies {
    fn remove_temp(&self) {
        if let Some(temp) = self.temp.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = std::fs::remove_dir_all(temp);
        }
    }
}

impl Extraction {
    /// Starts the worker that extracts `items`.
    fn start(items: Vec<ItemLocation>) -> Arc<Extraction> {
        let extraction = Arc::new(Extraction::default());
        let (copies, control) = (extraction.copies.clone(), extraction.control.clone());
        let spawned = filemar_ui_base::worker::start("zip-drag", move || {
            let mut made = |temp: &Path| *copies.temp.lock().unwrap_or_else(|e| e.into_inner()) = Some(temp.into());
            let _ = copies.result.set(crate::remote_files::materialize_with(&items, &control, &mut made));
            // The drag ended unused while this ran (see `Drop`): the copies go.
            if control.is_cancelled() {
                copies.remove_temp();
            }
        });
        if let Err(e) = spawned {
            let _ = extraction.copies.result.set(Err(e.into()));
        }
        extraction
    }

    /// The copies once they are ready.
    pub(crate) fn get(&self) -> Option<&Result<Vec<LocalPath>, MaterializeError>> {
        self.copies.result.get()
    }

    /// Waits for the copies (blocking; from a worker) and keeps them: a copy job reads them.
    pub(crate) fn take(&self) -> Result<Vec<LocalPath>, MaterializeError> {
        self.keep();
        self.copies.result.wait().clone()
    }

    /// The copies are handed on (a drop, a drag out of the window): they stay until filemar exits.
    pub(crate) fn keep(&self) {
        self.used.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Drop for Extraction {
    fn drop(&mut self) {
        if self.used.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        // A worker still running sees the cancel and removes its folder itself; one that is done is cleaned here.
        self.control.cancel();
        if self.copies.result.get().is_some() {
            let copies = self.copies.clone();
            filemar_ui_base::worker::detach("zip-drag-clean", move || copies.remove_temp());
        }
    }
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
    pub(crate) items: Vec<Item>,
    pub(crate) origin: DragOrigin,
}

impl Dragged {
    /// A drag of nothing: every drop target ignores it.
    pub(crate) fn nothing() -> Dragged {
        Dragged { items: Vec::new(), origin: DragOrigin::Places }
    }
}

/// Where the items of a drag started in filemar come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DragOrigin {
    /// A folder on this computer or on a server.
    Places,
    /// Inside an archive: they are extracted for the drop and can only be copied.
    Archive,
    /// The shelf: wherever they are dropped, they leave it.
    Shelf,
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
        let Dragged { items, origin } = dragged;
        let (in_archive, from_shelf) = (origin == DragOrigin::Archive, origin == DragOrigin::Shelf);
        let (paths, kinds): (Vec<PathBuf>, Vec<ItemKind>) = items.into_iter().map(|i| (i.path, i.kind)).unzip();
        let extraction = in_archive
            .then(|| Extraction::start(paths.iter().filter_map(|p| crate::archive::item_location(p)).collect()));
        let mut drag = Drag::new(paths.into(), cx);
        // Items inside an archive have no path of their own to move, link or take off the shelf.
        if in_archive {
            drag.sources.clear();
        }
        drag.kinds = kinds;
        drag.prepared = extraction;
        drag.from_shelf = from_shelf;
        let drag = Arc::new(drag);
        *self.0.borrow_mut() = Some(drag.clone());
        drag
    }
}

/// A file drag: the items, where they come from and what is needed for the move-or-copy rule.
pub(crate) struct Drag {
    paths: Arc<[PathBuf]>,
    /// The kinds of `paths` (filled for drags started in filemar).
    kinds: Vec<ItemKind>,
    /// The dragged items on this computer or on a server, read once when the drag is made; none for items inside an
    /// archive.
    sources: Vec<ItemPath>,
    /// Items from a ZIP file: their extracted copies, filled by a worker started with the drag.
    prepared: Option<Prepared>,
    /// Dragged out of the shelf: a drop takes them off it.
    from_shelf: bool,
    /// The volumes known when the drag started.
    mounts: Arc<MountPoints>,
    /// Dragged in from another program ([`ExternalPaths`]): moved only with Shift.
    external: bool,
}

/// Where a drop would go and what it would do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DropTarget {
    /// Into `folder`, doing `effect` (never [`DropEffect::None`]: that is [`DropTarget::Refused`]).
    Folder { folder: Place, effect: DropEffect },
    /// The shelf takes the items (the badge says so instead of naming a folder).
    Shelf,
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
    /// The dragged items; a kind not known (dragged in from another program) is a file's.
    fn items(&self) -> Vec<Item> {
        let kinds = self.kinds.iter().copied().chain(std::iter::repeat(ItemKind::File));
        self.paths.iter().zip(kinds).map(|(path, kind)| Item::new(path, kind)).collect()
    }

    pub(crate) fn new(paths: Arc<[PathBuf]>, cx: &App) -> Self {
        let sources = paths.iter().filter_map(|p| crate::archive::item_path(p)).collect();
        Drag {
            paths,
            kinds: Vec::new(),
            sources,
            prepared: None,
            from_shelf: false,
            mounts: crate::app_state::discovery::current_mounts(cx),
            external: false,
        }
    }

    /// The dragged items.
    pub(crate) fn paths(&self) -> &Arc<[PathBuf]> {
        &self.paths
    }

    /// The dragged items on this computer or on a server; none for items inside an archive.
    pub(crate) fn sources(&self) -> &[ItemPath] {
        &self.sources
    }

    /// Items from a ZIP file: their extracted copies.
    pub(crate) fn prepared(&self) -> Option<&Prepared> {
        self.prepared.as_ref()
    }

    /// Dragged out of the shelf: a drop takes them off it.
    pub(crate) fn is_from_shelf(&self) -> bool {
        self.from_shelf
    }

    /// Files dragged in from another program.
    pub(crate) fn external(paths: &ExternalPaths, cx: &App) -> Self {
        Drag { external: true, ..Drag::new(paths.paths().into(), cx) }
    }

    /// The effect of dropping into `folder` with `keys` held.
    pub(crate) fn effect_into(&self, folder: &Place, keys: DragKeys) -> DropEffect {
        // Only a folder on this computer or a server takes items.
        let Some(target) = folder.item_path() else { return DropEffect::None };
        if self.paths.is_empty() {
            return DropEffect::None;
        }
        let case = self.mounts.case();
        if self.sources.iter().any(|source| target.is_under(source, case)) {
            return DropEffect::None;
        }
        let first = self.sources.first();
        let same_folder = first.and_then(ItemPath::parent).is_some_and(|p| p.same(&target, case));
        // Alt or Ctrl+Shift links (Explorer), only items on this computer into a folder on it: not to items inside
        // an archive, nor to or from a server.
        let linkable = self.prepared.is_none() && folder.items_local() && first.is_some_and(ItemPath::is_local);
        if (keys.alt || (keys.ctrl && keys.shift)) && linkable {
            return DropEffect::Link;
        }
        if self.prepared.is_some() {
            // Items of an archive are copied out; the archive itself stays as it is.
            return if same_folder { DropEffect::None } else { DropEffect::Copy };
        }
        if same_folder {
            // Ctrl duplicates in place ("name - Copy"); anything else would do nothing.
            return if keys.ctrl { DropEffect::Copy } else { DropEffect::None };
        }
        match (keys.ctrl, keys.shift) {
            (true, _) => DropEffect::Copy,
            (false, true) => DropEffect::Move,
            (false, false) if !self.external && first.is_some_and(|first| self.same_drive(first, &target)) => {
                DropEffect::Move
            }
            (false, false) => DropEffect::Copy,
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

fn keys(window: &Window) -> DragKeys {
    let m = window.modifiers();
    DragKeys { ctrl: m.control || m.platform, shift: m.shift, alt: m.alt }
}

/// The `on_drag` constructor for file lists: fills the drag from `source` and returns the badge that follows the
/// pointer. `source` is the list entity.
pub(crate) fn start_drag<S: DragSource + 'static>(
    source: Entity<S>,
) -> impl Fn(&FileDrag, Point<Pixels>, &mut Window, &mut App) -> Entity<DragBadge> {
    move |drag, offset, window, cx| {
        let source = source.read(cx);
        let filled = drag.fill(source.dragged(cx), cx);
        *cx.default_global::<DropHover>() = DropHover::default();
        let font = host(cx).and_then(|h| h.ui_font(window, cx));
        cx.new(|_| DragBadge { drag: Some(filled), offset, font })
    }
}

/// Start of a window's frame: the target found while painting the last frame goes to the badge.
pub(crate) fn begin_frame(cx: &mut App) {
    let hover = cx.default_global::<DropHover>();
    hover.shown = hover.found.take();
}

/// A drag over a target whose folder is found by the target itself (the file list): the badge shows the effect.
/// Called from an event handler (not while painting), so it asks for a new frame with `refresh`.
pub(crate) fn hover_folder(drag: &Drag, folder: &Place, window: &mut Window, cx: &mut App) {
    let target = DropTarget::folder(folder, drag.effect_into(folder, keys(window)));
    let hover = cx.default_global::<DropHover>();
    let changed = hover.shown.as_ref() != Some(&target);
    hover.found = Some(target);
    if changed {
        window.refresh();
    }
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
                tag_dropped(d.paths.to_vec(), &tag, window, cx);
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
    let takes = |d: &Drag| d.prepared.is_none() && !d.from_shelf && !d.paths.is_empty();
    let shelf = |window: &Window, cx: &mut App| {
        hover(DropTarget::Shelf, window, cx);
    };
    element
        .drag_over::<FileDrag>(move |style, drag, window, cx| match drag.current() {
            Some(d) if takes(&d) => {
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
            if let Some(d) = drag.current().filter(|d| takes(d)) {
                crate::shelf::add(d.items(), cx);
            }
        })
        .on_drop::<ExternalPaths>(move |paths, window, cx| {
            if !host(cx).is_some_and(|h| h.drop_tabs(paths, window, cx)) {
                crate::shelf::add_unknown(paths.paths().to_vec(), cx);
            }
        })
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
        Some(folder) => DropTarget::folder(folder, drag.effect_into(folder, keys(window))),
        None => DropTarget::Refused,
    };
    let takes = target != DropTarget::Refused;
    hover(target, window, cx);
    if takes { style.bg(highlight) } else { style }
}

/// Runs the drop of `drag` into `folder`: a copy or move operation for the window's undo stack. ZIP items are
/// copied from their extracted files (waiting for them in the background if the extraction is still running).
pub(crate) fn drop_into(drag: &Drag, folder: &Place, window: &mut Window, cx: &mut App) {
    let effect = drag.effect_into(folder, keys(window));
    if drag.from_shelf && effect != DropEffect::None {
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
/// system when the drag leaves the window (Wayland). ZIP items go as their extracted copies once ready.
pub(crate) fn external_payload(drag: &FileDrag, _: &mut Window, _: &mut App) -> Option<gpui::ExternalDragPayload> {
    let drag = drag.current()?;
    let entries: Vec<(std::path::PathBuf, bool)> = match drag.prepared.as_ref().map(|p| p.get()) {
        None => drag.items().into_iter().map(|i| (i.path, i.kind.is_folder())).collect(),
        Some(Some(Ok(paths))) => {
            if let Some(p) = &drag.prepared {
                p.keep();
            }
            paths.iter().map(|p| (p.to_path_buf(), p.is_dir())).collect()
        }
        Some(_) => return None,
    };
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
        let n = self.drag.as_ref().map_or(0, |d| d.paths.len());
        let label = target.and_then(|t| match t {
            DropTarget::Folder { folder, effect } => effect_label(effect, &folder),
            DropTarget::Shelf => Some(filemar_i18n::t("shelf.drop_label").to_owned()),
            DropTarget::Refused => None,
        });
        let Some(label) = label else { return div() };
        let text = if n == 1 { label } else { filemar_i18n::tn!("ops.items", n, label, n) };
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        use filemar_ui_base::theme::metrics as m;
        div().pl(self.offset.x + px(16.0)).pt(self.offset.y + px(20.0)).child(
            div()
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .bg(p.popup)
                .border_1()
                .border_color(p.divider)
                .text_size(px(m::FONT_SMALL))
                .text_color(p.text)
                .whitespace_nowrap()
                .shadow_md()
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
