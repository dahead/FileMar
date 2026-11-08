//! What a plugin can make filemar do: show folders, select items, refresh, open files, file operations through
//! filemar's engine (with its progress, conflict questions and undo), notifications and progress cards. Every
//! action returns at once; results that take time come back as events.

use super::{FmStr, FmStrList};

/// [`FmNavigate::target`]: the active list of the window the user works in.
pub const NAV_CURRENT: u32 = 0;
/// A new tab of that window.
pub const NAV_NEW_TAB: u32 = 1;
/// A new window.
pub const NAV_NEW_WINDOW: u32 = 2;
/// The second list of that window (opened when it is not shown).
pub const NAV_SECOND: u32 = 3;

/// Shows a folder (a path, or a virtual folder such as `trash:`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmNavigate {
    pub size: usize,
    pub path: FmStr,
    /// `NAV_*`.
    pub target: u32,
    /// Name of an item to select once the folder is shown; may be empty.
    pub select: FmStr,
}

/// Selects items of a list (the others are deselected).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSelect {
    pub size: usize,
    /// The list's folder: the active list of the window the user works in must show it. Empty: that list,
    /// whatever it shows.
    pub folder: FmStr,
    /// Names (not paths) of the items to select; empty: none.
    pub names: FmStrList,
    /// Name of the item to focus and scroll to; empty: the first selected.
    pub focus: FmStr,
}

/// [`FmFileOperation::kind`]: copy `sources` into the folder `target`.
pub const OP_COPY: u32 = 1;
/// Move `sources` into the folder `target`.
pub const OP_MOVE: u32 = 2;
/// Move `sources` to the trash (undoable).
pub const OP_TRASH: u32 = 3;
/// Delete `sources` permanently (not undoable; filemar asks the user first).
pub const OP_DELETE: u32 = 4;
/// Rename the one item in `sources` to the name `target` (undoable).
pub const OP_RENAME: u32 = 5;

/// A file operation run by filemar: it shows in the file operations panel, asks about conflicts and goes on the
/// undo stack of the window the user works in.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmFileOperation {
    pub size: usize,
    /// `OP_*`.
    pub kind: u32,
    /// Full paths.
    pub sources: FmStrList,
    /// The target folder (copy, move) or the new name (rename).
    pub target: FmStr,
}

/// `progress_start` flags: the card has a Cancel button.
pub const PROGRESS_CANCELLABLE: u32 = 1 << 0;
