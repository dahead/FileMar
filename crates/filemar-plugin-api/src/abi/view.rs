//! API 0.2: what a plugin shows in filemar's lists and navigation pane – columns, item marks with per-folder data,
//! icons for drives – and the events it can subscribe to.
//!
//! The API works per folder, never per row: a plugin hands over the marks of a whole folder at once
//! ([`FmFolderData`]); filemar caches them and paints from the cache.

use super::{FmStr, FmStrList};

/// [`super::FmMenuItem::drive_kinds`], [`FmIcon::drive_kinds`]: internal disks and partitions.
pub const DRIVE_FIXED: u32 = 1 << 0;
/// Removable drives (USB sticks, memory cards, external disks).
pub const DRIVE_REMOVABLE: u32 = 1 << 1;
/// Optical drives (CD, DVD, Blu-ray).
pub const DRIVE_OPTICAL: u32 = 1 << 2;
/// Network drives and network mounts.
pub const DRIVE_NETWORK: u32 = 1 << 3;
/// All drive kinds this API version knows.
pub const DRIVE_ALL: u32 = DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_OPTICAL | DRIVE_NETWORK;

/// [`super::FmHostApi::subscribe`], [`FmEvent::kind`]: a folder was shown, refreshed or changed on disk.
pub const EVENT_FOLDER: u32 = 1 << 0;
/// All events this API version knows.
pub const EVENT_ALL: u32 = EVENT_FOLDER;

/// [`FmEvent::reason`] of [`EVENT_FOLDER`]: a list started showing the folder.
pub const FOLDER_SHOWN: u32 = 1;
/// The user refreshed the folder (F5).
pub const FOLDER_REFRESHED: u32 = 2;
/// The folder watcher saw items of the folder change.
pub const FOLDER_CHANGED: u32 = 3;

/// [`FmColumn::align`]: text at the left edge of the cell.
pub const ALIGN_LEFT: u32 = 0;
pub const ALIGN_CENTER: u32 = 1;
pub const ALIGN_RIGHT: u32 = 2;

/// [`FmMark::flags`]: the item's name is drawn in the mark's color in every view.
pub const MARK_COLOR_NAME: u32 = 1 << 0;
/// All mark flags this API version knows.
pub const MARK_ALL: u32 = MARK_COLOR_NAME;

/// Largest width and height of an [`FmIcon`] in pixels.
pub const ICON_MAX_SIZE: u32 = 256;

/// A column of the details view.
///
/// It is shown in the folders the plugin set data for ([`FmFolderData`], even without marks), after the built-in
/// columns; the user can hide and move it. A cell shows the text of the item's mark for this column ([`FmMark`]).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmColumn {
    pub size: usize,
    pub id: FmStr,
    /// Header text, in filemar's language.
    pub title: FmStr,
    /// Longer text for the column menu's tooltip; may be empty.
    pub description: FmStr,
    /// Default width in points; 0: filemar's default.
    pub width: u32,
    /// `ALIGN_*`.
    pub align: u32,
}

/// A mark: what folder data assigns to an item. Shown as text in its column (with the label as tooltip) and, with
/// [`MARK_COLOR_NAME`], as the color of the item's name in every view.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmMark {
    pub size: usize,
    pub id: FmStr,
    /// Id of a column of this plugin the mark's text is shown in; empty: no column.
    pub column: FmStr,
    /// Short text in the column (e.g. `"M"`); may be empty.
    pub text: FmStr,
    /// What the mark means (tooltip of the cell, e.g. `"Modified"`), in filemar's language; may be empty.
    pub label: FmStr,
    /// Color as `0xAARRGGBB` for light themes; alpha 0: the theme's text color.
    pub color: u32,
    /// Color for dark themes; alpha 0: `color` in dark themes too.
    pub color_dark: u32,
    /// `MARK_*` flags.
    pub flags: u32,
}

/// An icon in straight (not premultiplied) RGBA, 8 bits per channel, rows top to bottom, no padding. filemar scales
/// it to the size it needs: hand over the largest size that looks good (e.g. 64 × 64).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmIcon {
    pub size: usize,
    pub id: FmStr,
    /// 1 to [`ICON_MAX_SIZE`].
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes, copied during the call.
    pub rgba: *const u8,
    /// Drives shown with this icon in the navigation pane and This PC (`DRIVE_*` flags); 0: none. When several
    /// icons name a kind, the first one registered wins.
    pub drive_kinds: u32,
}

/// The plugin's data of one folder: the marks of its items and a status bar text.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmFolderData {
    pub size: usize,
    /// Full path of the folder, as in [`FmEvent::folder`].
    pub folder: FmStr,
    /// Names of items in the folder (not paths). An item missing here has no mark.
    pub names: FmStrList,
    /// Id of a registered mark per name; as many as `names`. Unknown ids are ignored.
    pub marks: FmStrList,
    /// Shown in the status bar while the folder is shown (e.g. `"Git: main"`); may be empty.
    pub status: FmStr,
}

/// Something happened that the plugin subscribed to.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmEvent {
    pub size: usize,
    /// One `EVENT_*` flag.
    pub kind: u32,
    /// For [`EVENT_FOLDER`]: `FOLDER_*`.
    pub reason: u32,
    /// For [`EVENT_FOLDER`]: full path of the folder. Virtual folders, archives and search results send no events.
    pub folder: FmStr,
}
