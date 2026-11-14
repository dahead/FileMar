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
//! A plugin's nodes are dragged too ([`NodeDrag`]): only into a container of their own root, moved or copied as
//! their types allow (moved unless Ctrl is held; copied where they cannot be moved), by their plugin
//! (`crate::plugins::vfs::ops`). Files are not dropped into a plugin's container.
//!
//! The badge next to the pointer ("Move to Documents · 3 items") is the drag's view ([`DragBadge`]); it shows the
//! target found while painting the previous frame ([`begin_frame`] hands it over, a changed target asks for
//! one more frame).

use filemar_core::file_ops::OpKind;
use filemar_core::paths::PathCase;
use filemar_platform::dnd::{DragKeys, DropEffect};
use filemar_platform::{Location, LocationGroup};
use gpui::{
    App, AppContext as _, Context, Entity, ExternalPaths, InteractiveElement, IntoElement, ParentElement as _, Pixels,
    Point, Render, Rgba, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

/// Real files for items that only exist inside an archive (extracted to a temporary folder), or the error.
pub type Prepared = Arc<OnceLock<Result<Vec<PathBuf>, String>>>;

/// What a list puts on its rows with `.on_drag(list.file_drag().clone(), drop::start_drag)`: one per list,
/// cloned per row (a reference count), filled with the selection when a drag starts.
#[derive(Clone, Default)]
pub struct FileDrag(Rc<RefCell<Option<Arc<Drag>>>>);

/// Where the selection of a drag comes from: the list fills it when [`start_drag`] asks.
pub trait DragSource {
    /// The selected items (path, is folder) and whether they lie inside a ZIP file.
    fn drag_items(&self, cx: &App) -> (Vec<(PathBuf, bool)>, bool);

    /// What the dragged items' types allow when they are a plugin's nodes; `None` for files.
    fn drag_nodes(&self) -> Option<NodeDrag> {
        None
    }
}

/// A drag of a plugin's nodes: what the types of all of them allow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeDrag {
    pub can_copy: bool,
    pub can_move: bool,
}

impl NodeDrag {
    /// The effect of dropping `nodes` into the container `target` with `keys` held.
    fn effect_into(self, nodes: &[PathBuf], target: &Path, keys: DragKeys) -> DropEffect {
        if !crate::plugins::vfs::ops::can_transfer(nodes, target) {
            return DropEffect::None;
        }
        let (copy, moving) = (
            if self.can_copy { DropEffect::Copy } else { DropEffect::None },
            if self.can_move { DropEffect::Move } else { DropEffect::None },
        );
        let here = nodes.first().and_then(|n| crate::plugins::vfs::facts::container(n));
        match (here.as_deref() == Some(target), keys.ctrl, keys.shift) {
            // In the container they come from only a copy does something.
            (true, true, _) | (false, true, _) => copy,
            (true, false, _) => DropEffect::None,
            (false, false, true) => moving,
            (false, false, false) if self.can_move => moving,
            (false, false, false) => copy,
        }
    }
}

impl FileDrag {
    /// An empty drag for one list (filled when a drag starts).
    pub fn new() -> Self {
        FileDrag::default()
    }

    pub fn current(&self) -> Option<Arc<Drag>> {
        self.0.borrow().clone()
    }

    /// Fills the drag with the items being dragged (call from the `on_drag` constructor, see [`start_drag`]).
    pub fn fill(&self, items: Vec<(PathBuf, bool)>, in_archive: bool, nodes: Option<NodeDrag>, cx: &App) -> Arc<Drag> {
        let (paths, dirs): (Vec<PathBuf>, Vec<bool>) = items.into_iter().unzip();
        let prepared = in_archive.then(|| {
            let prepared: Prepared = Default::default();
            let (cell, items) = (prepared.clone(), paths.clone());
            let spawned = std::thread::Builder::new().name("zip-drag".into()).spawn(move || {
                let _ = cell.set(crate::archive::materialize(&items).map_err(|e| e.to_string()));
            });
            if let Err(e) = spawned {
                let _ = prepared.set(Err(e.to_string()));
            }
            prepared
        });
        let mut drag = Drag::new(paths.into(), cx);
        drag.dirs = dirs;
        drag.prepared = prepared;
        drag.nodes = nodes;
        let drag = Arc::new(drag);
        *self.0.borrow_mut() = Some(drag.clone());
        drag
    }
}

/// A file drag: the items, where they come from and what is needed for the move-or-copy rule.
pub struct Drag {
    pub paths: Arc<[PathBuf]>,
    /// Folder flags of `paths` (filled for drags started in filemar).
    pub dirs: Vec<bool>,
    /// Items from a ZIP file: their extracted copies, filled by a worker started with the drag.
    pub prepared: Option<Prepared>,
    volumes: Arc<Vec<PathBuf>>,
    case: PathCase,
    /// Dragged in from another program ([`ExternalPaths`]): moved only with Shift.
    external: bool,
    /// The items are a plugin's nodes.
    pub nodes: Option<NodeDrag>,
}

/// Where a drop would go and what it would do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub folder: PathBuf,
    pub effect: DropEffect,
}

/// Mount points of drives and network locations, longest first, so the first prefix match is the volume.
pub fn volumes(locations: &[Location]) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = locations
        .iter()
        .filter(|l| matches!(l.group, LocationGroup::Drives | LocationGroup::Network))
        .map(|l| l.path.clone())
        .collect();
    v.sort_by_key(|p| std::cmp::Reverse(p.as_os_str().len()));
    v
}

thread_local! {
    /// The target found while painting this frame, and the one the badge shows (found in the previous frame).
    static HOVER: RefCell<(Option<Target>, Option<Target>)> = const { RefCell::new((None, None)) };
}

/// The volumes as they are now, read when a drag starts: a stick mounted a minute ago is a volume of its own
/// (a drop there copies), one that is gone is none any more. The drives come from the network monitor, which
/// follows mounts; the locations read at the start only add what it does not list.
fn current_volumes(cx: &App) -> Arc<Vec<PathBuf>> {
    let shared = crate::shared::Shared::get(cx);
    let net = shared.network.snapshot();
    let mut found = volumes(&net.drives);
    found.extend(volumes(&net.locations));
    if !net.ready {
        found.extend(volumes(shared.locations.get().map(Vec::as_slice).unwrap_or_default()));
    }
    found.sort_by_key(|p| std::cmp::Reverse(p.as_os_str().len()));
    found.dedup();
    Arc::new(found)
}

impl Drag {
    pub fn new(paths: Arc<[PathBuf]>, cx: &App) -> Self {
        let case = crate::shared::Shared::get(cx).platform.path_case();
        let (dirs, volumes) = (Vec::new(), current_volumes(cx));
        Drag { paths, dirs, prepared: None, volumes, case, external: false, nodes: None }
    }

    /// Files dragged in from another program.
    pub fn external(paths: &ExternalPaths, cx: &App) -> Self {
        Drag { external: true, ..Drag::new(paths.paths().into(), cx) }
    }

    /// The effect of dropping into `folder` with `keys` held.
    pub fn effect_into(&self, folder: &Path, keys: DragKeys) -> DropEffect {
        let Some(first) = self.paths.first() else { return DropEffect::None };
        let case = self.case;
        if let Some(nodes) = self.nodes {
            return nodes.effect_into(&self.paths, folder, keys);
        }
        // Files do not go into a plugin's container.
        let node_target = filemar_core::virtual_folder::plugin_folder(folder).is_some();
        if folder.as_os_str().is_empty() || crate::archive::in_archive(folder) || node_target {
            return DropEffect::None;
        }
        let same_folder = first.parent().is_some_and(|p| case.path_key(p) == case.path_key(folder));
        if self.paths.iter().any(|p| case.is_under(folder, p)) {
            return DropEffect::None;
        }
        // Alt or Ctrl+Shift links (Explorer); not to items inside an archive.
        if (keys.alt || (keys.ctrl && keys.shift)) && self.prepared.is_none() {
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
            (false, false) if !self.external && self.volume(first) == self.volume(folder) => DropEffect::Move,
            (false, false) => DropEffect::Copy,
        }
    }

    fn volume(&self, path: &Path) -> Option<usize> {
        self.volumes.iter().position(|v| self.case.is_under(path, v))
    }
}

fn keys(window: &Window) -> DragKeys {
    let m = window.modifiers();
    DragKeys { ctrl: m.control || m.platform, shift: m.shift, alt: m.alt }
}

/// The `on_drag` constructor for file lists: fills the drag from `source` and returns the badge that follows the
/// pointer. `source` is the list entity.
pub fn start_drag<S: DragSource + 'static>(
    source: Entity<S>,
) -> impl Fn(&FileDrag, Point<Pixels>, &mut Window, &mut App) -> Entity<DragBadge> {
    move |drag, offset, window, cx| {
        let (items, in_archive) = source.read(cx).drag_items(cx);
        let nodes = source.read(cx).drag_nodes();
        let filled = drag.fill(items, in_archive, nodes, cx);
        HOVER.with_borrow_mut(|h| *h = (None, None));
        let font = window.root::<crate::app::Root>().flatten().and_then(|r| r.read(cx).ui_font());
        cx.new(|_| DragBadge { drag: Some(filled), offset, font })
    }
}

/// Start of a window's frame: the target found while painting the last frame goes to the badge.
pub fn begin_frame() {
    HOVER.with_borrow_mut(|(found, shown)| *shown = found.take());
}

/// A drag over a target whose folder is found by the target itself (the file list): the badge shows the effect.
/// Called from an event handler (not while painting), so it asks for a new frame with `refresh`.
pub fn hover_folder(drag: &Drag, folder: &Path, window: &mut Window) {
    let target = Target { folder: folder.to_path_buf(), effect: drag.effect_into(folder, keys(window)) };
    let changed = HOVER.with_borrow_mut(|(found, shown)| {
        let changed = shown.as_ref() != Some(&target);
        *found = Some(target);
        changed
    });
    if changed {
        window.refresh();
    }
}

fn hover(target: Target, window: &Window) {
    HOVER.with_borrow_mut(|(found, shown)| {
        if shown.as_ref() != Some(&target) {
            window.request_animation_frame();
        }
        *found = Some(target);
    });
}

/// Makes `element` a drop target for files into `folder`: highlighted with `highlight` while a drop there would do
/// something, copying or moving on release. `None` refuses every drop (read-only folders) and hides targets
/// behind it.
pub fn target<E: InteractiveElement>(element: E, folder: Option<PathBuf>, highlight: Rgba) -> E {
    let folder: Rc<Option<PathBuf>> = Rc::new(folder);
    let (f1, f2, f3, f4) = (folder.clone(), folder.clone(), folder.clone(), folder);
    element
        .drag_over::<FileDrag>(move |style, drag, window, _| {
            let Some(d) = drag.current() else { return style };
            over(&d, f1.as_ref().as_deref(), style, highlight, window)
        })
        .drag_over::<ExternalPaths>(move |style, paths, window, cx| {
            let d = Drag::external(paths, cx);
            over(&d, f2.as_ref().as_deref(), style, highlight, window)
        })
        .on_drop::<FileDrag>(move |drag, window, cx| {
            if let (Some(d), Some(folder)) = (drag.current(), f3.as_ref()) {
                drop_into(&d, folder.clone(), window, cx);
            }
        })
        .on_drop::<ExternalPaths>(move |paths, window, cx| {
            if let Some(folder) = f4.as_ref() {
                let d = Drag::external(paths, cx);
                drop_into(&d, folder.clone(), window, cx);
            }
        })
}

fn over(
    drag: &Drag,
    folder: Option<&Path>,
    style: gpui::StyleRefinement,
    highlight: Rgba,
    window: &Window,
) -> gpui::StyleRefinement {
    let effect = folder.map_or(DropEffect::None, |f| drag.effect_into(f, keys(window)));
    hover(Target { folder: folder.map(Path::to_path_buf).unwrap_or_default(), effect }, window);
    if effect == DropEffect::None { style } else { style.bg(highlight) }
}

/// Runs the drop of `drag` into `folder`: a copy or move operation for the window's undo stack. ZIP items are
/// copied from their extracted files (waiting for them in the background if the extraction is still running).
pub fn drop_into(drag: &Drag, folder: PathBuf, window: &mut Window, cx: &mut App) {
    let effect = drag.effect_into(&folder, keys(window));
    if drag.nodes.is_some() {
        // A plugin's nodes: their plugin copies or moves them.
        if matches!(effect, DropEffect::Copy | DropEffect::Move) {
            let (sources, moving) = (drag.paths.to_vec(), effect == DropEffect::Move);
            crate::plugins::vfs::ops::NodeOp::Transfer { sources, target: folder, moving }.start_reporting(cx);
        }
        return;
    }
    let kind = match effect {
        DropEffect::Copy => OpKind::Copy,
        DropEffect::Move => OpKind::Move,
        DropEffect::Link => {
            let Some(root) = window.root::<crate::app::Root>().flatten() else { return };
            let (paths, kind) = (drag.paths.to_vec(), filemar_core::file_ops::links::LinkKind::Symbolic);
            root.update(cx, |root, cx| root.make_links(kind, paths, folder, cx));
            return;
        }
        DropEffect::None => return,
    };
    let Some(root) = window.root::<crate::app::Root>().flatten() else { return };
    let origin = root.read(cx).id.clone();
    let Some(prepared) = drag.prepared.clone() else {
        crate::ops::start(kind, drag.paths.to_vec(), Some(folder), &origin, cx);
        return;
    };
    let (tx, rx) = futures::channel::oneshot::channel();
    let _ = std::thread::Builder::new().name("zip-drop".into()).spawn(move || {
        let _ = tx.send(prepared.wait().clone());
    });
    root.update(cx, |_, cx| {
        cx.spawn(async move |root, cx| {
            let Ok(result) = rx.await else { return };
            let _ = root.update(cx, |root, cx| match result {
                Ok(paths) => crate::ops::start(OpKind::Copy, paths, Some(folder), &origin, cx),
                Err(e) => root.show_message(filemar_core::tf!("Cannot extract from the archive: {}", e), true, cx),
            });
        })
        .detach();
    });
}

/// The view that follows the pointer during a drag: "Move to Documents · 3 items" for the target under it.
pub struct DragBadge {
    drag: Option<Arc<Drag>>,
    /// Pointer position inside the dragged row (the view is placed at the row's origin).
    offset: Point<Pixels>,
    font: Option<gpui::SharedString>,
}

impl Render for DragBadge {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let target = HOVER.with_borrow(|(_, shown)| shown.clone());
        let n = self.drag.as_ref().map_or(0, |d| d.paths.len());
        let label = target.and_then(|t| effect_label(t.effect, &t.folder));
        let Some(label) = label else { return div() };
        let text = if n == 1 { label } else { filemar_core::tn!("{}  ·  {} item", "{}  ·  {} items", n, label, n) };
        let p = crate::theme::palette(crate::shared::Shared::get(cx).settings.theme, window);
        use crate::theme::metrics as m;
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
pub fn effect_label(effect: DropEffect, folder: &Path) -> Option<String> {
    let name = match filemar_core::virtual_folder::vfs_level(folder) {
        // A plugin's container goes by the title its plugin gave it, else by its id.
        Some(level) => {
            let title = folder.to_str().and_then(crate::plugins::vfs::levels::title);
            let id = || filemar_core::chain::last(level.argument).map(std::borrow::Cow::into_owned);
            title.or_else(id).unwrap_or_else(|| level.folder.to_owned()).into()
        }
        None => folder.file_name().map_or_else(|| folder.to_string_lossy(), |n| n.to_string_lossy()),
    };
    match effect {
        DropEffect::Copy => Some(filemar_core::tf!("Copy to {}", name)),
        DropEffect::Move => Some(filemar_core::tf!("Move to {}", name)),
        DropEffect::Link => Some(filemar_core::tf!("Create link in {}", name)),
        DropEffect::None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drag(paths: &[&str], external: bool) -> Drag {
        let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        let volumes = Arc::new(vec![PathBuf::from("/")]);
        let (dirs, case) = (Vec::new(), PathCase::Sensitive);
        Drag { paths: paths.into(), dirs, prepared: None, volumes, case, external, nodes: None }
    }

    #[test]
    fn nodes_move_inside_their_root_copy_with_ctrl_and_never_leave_it() {
        let node = |ids: &[&str]| PathBuf::from(filemar_core::chain::path("p", "db", ids));
        let mut d = drag(&[], false);
        d.paths = vec![node(&["t", "a"])].into();
        d.nodes = Some(NodeDrag { can_copy: true, can_move: true });
        let ctrl = DragKeys { ctrl: true, ..DragKeys::default() };
        assert_eq!(d.effect_into(&node(&["u"]), DragKeys::default()), DropEffect::Move);
        assert_eq!(d.effect_into(&node(&["u"]), ctrl), DropEffect::Copy);
        assert_eq!(d.effect_into(&node(&["t"]), DragKeys::default()), DropEffect::None, "where it is");
        assert_eq!(d.effect_into(&node(&["t"]), ctrl), DropEffect::Copy);
        assert_eq!(d.effect_into(&node(&["t", "a"]), DragKeys::default()), DropEffect::None, "into itself");
        assert_eq!(d.effect_into(Path::new("/data"), DragKeys::default()), DropEffect::None, "out of its root");
        d.nodes = Some(NodeDrag { can_copy: true, can_move: false });
        assert_eq!(d.effect_into(&node(&["u"]), DragKeys::default()), DropEffect::Copy);
        let shift = DragKeys { shift: true, ..DragKeys::default() };
        assert_eq!(d.effect_into(&node(&["u"]), shift), DropEffect::None, "it cannot be moved");
        let files = drag(&["/home/a.txt"], false);
        assert_eq!(files.effect_into(&node(&["u"]), DragKeys::default()), DropEffect::None, "a file into a container");
    }

    #[test]
    fn a_drag_inside_filemar_moves_within_one_drive() {
        let effect = drag(&["/home/a.txt"], false).effect_into(Path::new("/data"), DragKeys::default());
        assert_eq!(effect, DropEffect::Move);
    }

    #[test]
    fn files_from_other_programs_are_copied_within_one_drive() {
        let d = drag(&["/tmp/attachment.pdf"], true);
        assert_eq!(d.effect_into(Path::new("/data"), DragKeys::default()), DropEffect::Copy);
        let shift = DragKeys { shift: true, ..DragKeys::default() };
        assert_eq!(d.effect_into(Path::new("/data"), shift), DropEffect::Move);
    }
}
