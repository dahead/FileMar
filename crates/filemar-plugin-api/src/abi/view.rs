//! What a plugin shows in filemar's lists and navigation pane: item marks with per-folder data (column text, name
//! color, icon, overlay), icons.
//!
//! The API works per folder, never per row: a plugin hands over what it knows about the items of a whole folder
//! at once; filemar caches it and paints, sorts, groups and filters from the cache.
//!
//! That is three calls, each replacing its part of the plugin's data of the folder and keeping the
//! others: the marks of its items ([`super::FmHostApi::set_item_marks`], [`FmItemMark`]), the values its items
//! have for one of the plugin's fields ([`super::FmHostApi::set_item_values`], [`FmItemValue`]) and the status
//! bar text ([`super::FmHostApi::set_folder_status`]). An item is always named by its full path, a node by its
//! path. A field ([`super::FmField`]) is a column in the folders where the plugin gave items values for it, or
//! where its marks show their texts in it ([`FmMark::column`]).

use super::FmStr;

/// [`super::FmDriveMenuItem::drive_kinds`], [`super::FmHostApi::set_drive_icon`]: internal disks and partitions.
pub const DRIVE_FIXED: u32 = 1 << 0;
/// Removable drives (USB sticks, memory cards, external disks).
pub const DRIVE_REMOVABLE: u32 = 1 << 1;
/// Optical drives (CD, DVD, Blu-ray).
pub const DRIVE_OPTICAL: u32 = 1 << 2;
/// Network drives and network mounts.
pub const DRIVE_NETWORK: u32 = 1 << 3;
/// All drive kinds this API version knows.
pub const DRIVE_ALL: u32 = DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_OPTICAL | DRIVE_NETWORK;

/// [`super::FmField::align`]: text at the left edge of the cell.
pub const ALIGN_LEFT: u32 = 0;
pub const ALIGN_CENTER: u32 = 1;
pub const ALIGN_RIGHT: u32 = 2;

/// [`FmMark::flags`]: the item's name is drawn in the mark's color in every view.
pub const MARK_COLOR_NAME: u32 = 1 << 0;
/// The item's row (or tile) is tinted with the mark's color, as strongly as the theme tints a selected row (API
/// 0.5). With [`MARK_COLOR_NAME`] the name is drawn in that color too.
pub const MARK_TINT_ROW: u32 = 1 << 1;
/// All mark flags this API version knows.
pub const MARK_ALL: u32 = MARK_COLOR_NAME | MARK_TINT_ROW;

/// Largest width and height of an [`FmIcon`] in pixels.
pub const ICON_MAX_SIZE: u32 = 256;

/// A mark: what folder data assigns to an item. Shown as text in its column (with the label as tooltip), with
/// [`MARK_COLOR_NAME`] as the color of the item's name, and with `icon` / `overlay` in the item's icon – in every
/// view.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmMark {
    pub size: usize,
    pub id: FmStr,
    /// Id of a field of this plugin ([`super::FmField`]) whose column shows the mark's text; empty: no column.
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
    /// Id of a registered icon ([`FmIcon`]) drawn instead of the item's icon; empty: none.
    pub icon: FmStr,
    /// Id of a registered icon drawn small over the lower right corner of the item's icon; empty: none.
    pub overlay: FmStr,
}

/// One image of an icon in straight (not premultiplied) RGBA, 8 bits per channel, rows top to bottom, no padding.
/// Buttons, status bar items, marks, node types, roots and navigation pane entries name icons by id.
///
/// An icon has one image or several (API 0.9): registering its id again adds an image of another size or the image
/// for dark themes ([`FmIcon::dark`]); an image of the same width, height and theme replaces the one before.
/// filemar draws the smallest image that is at least as large as it needs and scales the largest where none is –
/// 16, 32, 48 and 256 pixels are the sizes worth handing over, and one image of 64 pixels serves where the icon
/// shows small only. In a dark theme the images for dark themes count, where the icon has any. `unregister`
/// removes the icon with all its images.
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
    /// 1: the image is for dark themes; 0: for light themes, and for dark ones while the icon has no image for
    /// them.
    pub dark: u32,
}

/// The id of an icon filemar has (API 0.9), for [`super::FmNodeType::overlay`]: the arrow filemar draws over links.
/// Ids of filemar's icons start with `filemar:`, which no id of a plugin can.
pub const ICON_LINK: &str = "filemar:link";

/// One mark of one item ([`super::FmHostApi::set_item_marks`]). An array element: walked by its `size`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmItemMark {
    pub size: usize,
    /// The item: its full path, the path of a node. One listed several times gets every mark listed for it, in
    /// that order (the column shows their texts, the first mark with a color, icon or overlay gives it).
    pub item: FmStr,
    /// Id of a registered mark ([`FmMark`]); an unknown one is ignored.
    pub mark: FmStr,
}

/// The value one item has for a field ([`super::FmHostApi::set_item_values`]). An array element: walked by its
/// `size`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmItemValue {
    pub size: usize,
    /// The item: its full path, the path of a node.
    pub item: FmStr,
    /// Its value, of the kind the field takes; [`super::VALUE_NONE`]: none.
    pub value: super::FmValue,
}
