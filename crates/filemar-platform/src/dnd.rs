//! Native drag & drop of files between applications: the types shared by the app and the platform.
//!
//! GPUI is the drop target of every window and carries drags inside filemar. The platform only drags files out
//! where GPUI cannot ([`crate::WindowChrome::start_file_drag`], Windows) and lets GPUI's drop target take virtual files
//! ([`crate::WindowChrome::accept_virtual_files`]).

use filemar_core::keys::{Keyboard, Modifiers};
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

/// What the user asks a drop for with the modifier keys held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DropWish {
    /// No key says: what fits the items and the folder.
    #[default]
    Usual,
    Copy,
    Move,
    Link,
}

impl DropWish {
    /// The wish `held` means on `keyboard`: as in Explorer (Ctrl copies, Shift moves, Alt or both link) or as in the
    /// Finder (Option copies, Cmd moves, both link).
    pub fn of(held: Modifiers, keyboard: Keyboard) -> DropWish {
        let (copy, move_, link) = match keyboard {
            Keyboard::Pc => (held.ctrl, held.shift, held.alt || (held.ctrl && held.shift)),
            Keyboard::Mac => (held.alt, held.cmd, held.alt && held.cmd),
        };
        match (link, copy, move_) {
            (true, _, _) => DropWish::Link,
            (false, true, _) => DropWish::Copy,
            (false, false, true) => DropWish::Move,
            (false, false, false) => DropWish::Usual,
        }
    }
}

/// Called (on any thread) when a drag out of filemar ended, with what the target did ([`DropEffect::None`]:
/// cancelled or dropped where nobody took it).
pub(crate) type DragEnded = Arc<dyn Fn(DropEffect) + Send + Sync>;
