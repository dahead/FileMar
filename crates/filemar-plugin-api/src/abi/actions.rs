//! What a plugin can make filemar do: show folders, refresh, open files, notifications and progress. Every action
//! returns at once; results that take time come back as events. Selecting is in [`super::select`] (API 0.5), file
//! operations in [`super::ops`].

use super::FmStr;

/// [`FmNavigate::target`]: the active list of the window the user works in.
pub const NAV_CURRENT: u32 = 0;
/// A new tab of that window.
pub const NAV_NEW_TAB: u32 = 1;
/// A new window.
pub const NAV_NEW_WINDOW: u32 = 2;
/// The second list of that window (opened when it is not shown).
pub const NAV_SECOND: u32 = 3;

/// Shows a folder (a path, or a virtual folder such as `trash:`). API 0.8: the path of a file that a running viewer
/// provider ([`super::PROVIDER_VIEWER`]) shows opens the file's own tab instead, with `NAV_CURRENT` or `NAV_NEW_TAB`
/// (a tab of that window already showing the file is activated and reads it again); `select` is ignored then.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmNavigate {
    pub size: usize,
    pub path: FmStr,
    /// `NAV_*`.
    pub target: u32,
    /// The item to select once the folder is shown; may be empty. From a plugin of API 0.9 its full path or entry
    /// address ([`super::FmHostApi::entries_path`]); from an older one its name.
    pub select: FmStr,
}

/// `progress_start` flags: the progress can be cancelled (a Cancel button on the card, a ✕ in the status bar).
pub const PROGRESS_CANCELLABLE: u32 = 1 << 0;
/// `progress_start` flags (API 0.5): the progress shows as a slim bar with its text in the status bar of every
/// window, next to the file operations' progress, instead of as a card. Several at once show as "2 tasks" with a
/// tooltip listing them.
pub const PROGRESS_STATUS_BAR: u32 = 1 << 1;
/// All progress flags this API version knows.
pub const PROGRESS_ALL: u32 = PROGRESS_CANCELLABLE | PROGRESS_STATUS_BAR;
