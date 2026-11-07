//! Native drag & drop of files between applications: the types shared by the app and the platform
//! implementations ([`crate::Platform::attach_dnd`]).
//!
//! Model: drags inside one window are handled by the app itself (egui). The platform is involved only when files
//! come from outside (another application or another filemar window) and when a drag leaves the window
//! ([`DndWindow::start_drag`]). The drop target never decides on its own: the app looks at the position, computes
//! the effect (copy / move / none) in its next frame and tells the platform with [`DndWindow::set_drop_effect`];
//! the platform answers the drag source with the last effect it was given.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

/// What a drop does with the files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DropEffect {
    /// Not accepted here.
    #[default]
    None,
    Copy,
    Move,
    /// Create links/shortcuts (offered by some sources; filemar does not create links yet).
    Link,
}

/// Effects a drag source allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropEffects {
    pub copy: bool,
    pub move_: bool,
    pub link: bool,
}

impl DropEffects {
    pub const COPY_MOVE: DropEffects = DropEffects { copy: true, move_: true, link: false };
}

/// Modifier keys held during an external drag, where the system reports them (Windows `grfKeyState`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DragKeys {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// A pointer position in the window's client area / surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropPos {
    pub x: f32,
    pub y: f32,
    /// Physical pixels (Windows, X11); otherwise logical pixels (Wayland surface coordinates).
    pub physical: bool,
}

/// Drag & drop events of one window. Delivered on any thread; the app handles them in its next frame.
#[derive(Clone, Debug)]
pub enum DndEvent {
    /// Files dragged from outside entered the window or moved over it. `paths` may be empty while the platform
    /// is still reading the file list (Wayland transfers it asynchronously); a later `Over` brings it.
    /// `keys` is `None` where the system does not report modifier keys (Wayland: the compositor applies them
    /// to the negotiated action instead).
    Over { pos: DropPos, paths: Arc<[PathBuf]>, keys: Option<DragKeys> },
    /// The drag left the window or was cancelled.
    Leave,
    /// Files were dropped. `effect` is what source and target agreed on (the app's last answer, possibly changed
    /// by the source or by modifier keys); `None` if unknown, then the app applies its own last answer.
    Drop { pos: DropPos, paths: Arc<[PathBuf]>, effect: Option<DropEffect> },
    /// A drag started with [`DndWindow::start_drag`] or [`DndWindow::start_tab_drag`] ended: what the target did
    /// (`None` = cancelled or dropped where nobody took it).
    DragEnded(DropEffect),
    /// Tabs dragged out of a filemar window (with [`DndWindow::start_tab_drag`]) are over this window. `from`: the
    /// process id of another filemar process the drag comes from (`None`: this process).
    TabsOver { pos: DropPos, from: Option<u32> },
    /// Those tabs were dropped on this window. The drag source then gets `DragEnded(Move)`; tabs from another
    /// process are taken from it by the app.
    TabsDrop { pos: DropPos, from: Option<u32> },
}

pub type DndCallback = Arc<dyn Fn(DndEvent) + Send + Sync>;

/// Native handles of a window, as `raw-window-handle` provides them.
#[derive(Clone, Copy, Debug)]
pub struct NativeWindow {
    pub window: raw_window_handle::RawWindowHandle,
    pub display: raw_window_handle::RawDisplayHandle,
}

/// Drag & drop connection of one window. Dropping it unregisters the window as a drop target.
pub trait DndWindow {
    /// The effect a drop at the current position would have; the platform answers the drag source with it until
    /// the next call. [`DropEffect::None`] refuses the drop.
    fn set_drop_effect(&self, effect: DropEffect);
    /// Starts dragging `paths` out of the window while the primary pointer button is down. Returns at once;
    /// [`DndEvent::DragEnded`] follows. `Unsupported` where the platform cannot drag files out.
    fn start_drag(&self, paths: &[PathBuf], allowed: DropEffects) -> io::Result<()>;
    /// Hands a tab drag that left the window to the system, so windows of this process can be found under the
    /// pointer where the app cannot tell window positions (Wayland). The windows get [`DndEvent::TabsOver`] /
    /// [`DndEvent::TabsDrop`], this window [`DndEvent::DragEnded`]. `Unsupported` where the app finds the windows
    /// itself.
    fn start_tab_drag(&self) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}
