//! What a plugin can make filemar do: show folders and nodes, refresh, open files, notifications. Every action
//! returns at once; results that take time come back as events. Selecting is in [`super::select`], file operations
//! in [`super::ops`], work that takes long in [`super::job`].

use super::FmStr;

/// [`FmNavigate::target`]: the active list of the window the user works in.
pub const NAV_CURRENT: u32 = 0;
/// A new tab of that window.
pub const NAV_NEW_TAB: u32 = 1;
/// A new window.
pub const NAV_NEW_WINDOW: u32 = 2;
/// The second list of that window (opened when it is not shown).
pub const NAV_SECOND: u32 = 3;

/// Shows a folder (a path, a virtual folder such as `trash:`, or the path of a container node). The path of a file
/// that a running viewer provider ([`super::FmHostApi::register_viewer_provider`]) shows, or of a node whose
/// contents filemar can read, opens its own tab instead, with `NAV_CURRENT` or `NAV_NEW_TAB` (a tab of that window
/// already showing it is activated and reads it again); `select` is ignored then.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmNavigate {
    pub size: usize,
    pub path: FmStr,
    /// `NAV_*`.
    pub target: u32,
    /// The item to select once the folder is shown: its full path, or the path of a node
    /// ([`super::FmHostApi::node_path`]); may be empty.
    pub select: FmStr,
}
