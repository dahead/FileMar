//! The SDK's plain types: what a plugin registers and hands over.

use crate::abi::{self, FmStatus};
use std::fmt;

/// A command; see [`crate::abi::FmCommand`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Command<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    /// Default shortcut in GPUI's keystroke notation (`"ctrl-shift-t"`); empty for none.
    pub shortcut: &'a str,
}

/// A context menu entry; see [`crate::abi::FmMenuItem`].
#[derive(Clone, Copy, Debug, Default)]
pub struct MenuItem<'a> {
    pub id: &'a str,
    /// Id of a command this plugin registered.
    pub command: &'a str,
    pub targets: MenuTargets,
    /// For files: only when every selected file has one of these extensions (no dot). Empty: all files.
    pub extensions: &'a [&'a str],
    /// For drives: only drives of these kinds. Empty: every drive.
    pub drive_kinds: DriveKinds,
}

/// Where a [`MenuItem`] appears; combine with `|`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MenuTargets(pub u32);

impl MenuTargets {
    pub const FILES: MenuTargets = MenuTargets(abi::MENU_FILES);
    pub const FOLDERS: MenuTargets = MenuTargets(abi::MENU_FOLDERS);
    pub const BACKGROUND: MenuTargets = MenuTargets(abi::MENU_BACKGROUND);
    pub const DRIVES: MenuTargets = MenuTargets(abi::MENU_DRIVES);
    pub const SIDEBAR: MenuTargets = MenuTargets(abi::MENU_SIDEBAR);
    /// The plugin's own navigation pane entries ([`crate::SidebarEntry`]).
    pub const OWN_ENTRIES: MenuTargets = MenuTargets(abi::MENU_OWN_ENTRIES);
    /// Files and folders.
    pub const ITEMS: MenuTargets = MenuTargets(abi::MENU_FILES | abi::MENU_FOLDERS);

    /// Whether every flag of `other` is set.
    pub const fn contains(self, other: MenuTargets) -> bool {
        self.0 & other.0 == other.0
    }
}

/// Kinds of drives ([`MenuItem::drive_kinds`], [`Icon::drive_kinds`]); combine with `|`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DriveKinds(pub u32);

impl DriveKinds {
    pub const NONE: DriveKinds = DriveKinds(0);
    pub const FIXED: DriveKinds = DriveKinds(abi::DRIVE_FIXED);
    pub const REMOVABLE: DriveKinds = DriveKinds(abi::DRIVE_REMOVABLE);
    pub const OPTICAL: DriveKinds = DriveKinds(abi::DRIVE_OPTICAL);
    pub const NETWORK: DriveKinds = DriveKinds(abi::DRIVE_NETWORK);
}

/// Events a plugin subscribes to ([`crate::Host::subscribe`]); combine with `|`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Events(pub u32);

impl Events {
    pub const NONE: Events = Events(0);
    /// [`crate::Event::Folder`].
    pub const FOLDER: Events = Events(abi::EVENT_FOLDER);
    /// [`crate::Event::Selection`].
    pub const SELECTION: Events = Events(abi::EVENT_SELECTION);
    /// [`crate::Event::Tab`].
    pub const TAB: Events = Events(abi::EVENT_TAB);
    /// [`crate::Event::Theme`].
    pub const THEME: Events = Events(abi::EVENT_THEME);
    /// [`crate::Event::Language`].
    pub const LANGUAGE: Events = Events(abi::EVENT_LANGUAGE);
    /// [`crate::Event::App`].
    pub const APP: Events = Events(abi::EVENT_APP);
    /// [`crate::Event::OperationProgress`], for a plugin whose manifest says API 0.8.
    pub const OPERATION_PROGRESS: Events = Events(abi::EVENT_OPERATION_PROGRESS);
    /// [`crate::Event::JobProgress`] (API 0.9).
    pub const JOB_PROGRESS: Events = Events(abi::EVENT_JOB_PROGRESS);
}

/// How [`crate::Host::progress_start`] shows a progress; combine with `|`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ProgressFlags(pub u32);

impl ProgressFlags {
    /// A card that cannot be cancelled.
    pub const NONE: ProgressFlags = ProgressFlags(0);
    /// The user can cancel it ([`crate::Event::ProgressCancelled`]).
    pub const CANCELLABLE: ProgressFlags = ProgressFlags(abi::PROGRESS_CANCELLABLE);
    /// A bar in the status bar of every window instead of a card (API 0.5).
    pub const STATUS_BAR: ProgressFlags = ProgressFlags(abi::PROGRESS_STATUS_BAR);
}

macro_rules! bit_or {
    ($($t:ident),*) => {$(
        impl std::ops::BitOr for $t {
            type Output = $t;
            fn bitor(self, rhs: $t) -> $t {
                $t(self.0 | rhs.0)
            }
        }
    )*};
}

bit_or!(MenuTargets, DriveKinds, Events, ProgressFlags);

/// A column of the details view; see [`crate::abi::FmColumn`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Column<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    /// Default width in points; 0: filemar's default.
    pub width: u32,
    pub align: Align,
    /// "Sort by" this column (API 0.4, [`crate::abi::COLUMN_SORT`]).
    pub sort: bool,
    /// "Group by" this column ([`crate::abi::COLUMN_GROUP`]).
    pub group: bool,
    /// A quick filter chip for this column's marks ([`crate::abi::COLUMN_FILTER`]).
    pub filter: bool,
}

/// Where a column's text sits in its cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u32)]
pub enum Align {
    #[default]
    Left = abi::ALIGN_LEFT,
    Center = abi::ALIGN_CENTER,
    Right = abi::ALIGN_RIGHT,
}

/// A color for light and dark themes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Color {
    /// `0xAARRGGBB`; alpha 0: the theme's text color.
    pub light: u32,
    /// `0xAARRGGBB` for dark themes; alpha 0: `light`.
    pub dark: u32,
}

impl Color {
    /// The theme's text color.
    pub const TEXT: Color = Color { light: 0, dark: 0 };

    /// One opaque color (`0xRRGGBB`) for every theme.
    pub const fn rgb(rgb: u32) -> Color {
        Color { light: 0xFF00_0000 | rgb, dark: 0 }
    }

    /// Opaque colors (`0xRRGGBB`) for light and dark themes.
    pub const fn themed(light: u32, dark: u32) -> Color {
        Color { light: 0xFF00_0000 | light, dark: 0xFF00_0000 | dark }
    }
}

/// A mark that folder data assigns to items; see [`crate::abi::FmMark`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Mark<'a> {
    pub id: &'a str,
    /// Id of one of the plugin's columns the text is shown in; empty: none.
    pub column: &'a str,
    /// Short text in the column.
    pub text: &'a str,
    /// What the mark means (tooltip).
    pub label: &'a str,
    pub color: Color,
    /// Draw the item's name in the mark's color in every view.
    pub color_name: bool,
    /// Tint the item's row with the mark's color (API 0.5, [`crate::abi::MARK_TINT_ROW`]).
    pub tint_row: bool,
    /// Id of one of the plugin's icons drawn instead of the item's icon; empty: none.
    pub icon: &'a str,
    /// Id of one of the plugin's icons drawn small over the item's icon; empty: none.
    pub overlay: &'a str,
}

/// One image of an icon in straight RGBA; see [`crate::abi::FmIcon`]. Registering the id again with another
/// size, or with `dark`, adds that image to the icon.
#[derive(Clone, Copy, Debug, Default)]
pub struct Icon<'a> {
    pub id: &'a str,
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes, rows top to bottom.
    pub rgba: &'a [u8],
    /// Drives shown with this icon (a plugin built for API 0.8; API 0.9: [`crate::Host::set_drive_icon`]).
    pub drive_kinds: DriveKinds,
    /// The image is for dark themes.
    pub dark: bool,
}

/// The plugin's data of one folder; see [`crate::abi::FmFolderData`].
#[derive(Clone, Copy, Debug, Default)]
pub struct FolderData<'a> {
    /// Full path of the folder.
    pub folder: &'a str,
    /// (item name, mark id) pairs; a name may come several times (several marks). In a virtual folder of the
    /// plugin the names are the items' full paths.
    pub marks: &'a [(&'a str, &'a str)],
    /// (item name, column id, text) triples: per-item values in the plugin's columns (API 0.5); a cell text takes
    /// the place of the marks' texts in its column, for showing, sorting, grouping and filtering.
    pub cells: &'a [(&'a str, &'a str, &'a str)],
    /// Status bar text while the folder is shown; may be empty.
    pub status: &'a str,
}

/// Log levels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum LogLevel {
    Error = abi::LOG_ERROR,
    Warn = abi::LOG_WARN,
    Info = abi::LOG_INFO,
    Debug = abi::LOG_DEBUG,
}

/// A host call failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Error(pub FmStatus);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            FmStatus::INVALID_ARGUMENT => "invalid argument",
            FmStatus::DUPLICATE_ID => "id already registered",
            FmStatus::NOT_FOUND => "not found",
            FmStatus::UNSUPPORTED => "not supported by this filemar",
            FmStatus::DEADLOCK => "the call would wait for its own thread",
            FmStatus::CANCELLED => "cancelled",
            _ => "failed",
        })
    }
}

impl std::error::Error for Error {}
