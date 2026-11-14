//! What a plugin shows in filemar's lists and navigation pane: columns, item marks with per-folder data (column
//! text, name color, icon, overlay), icons.
//!
//! The API works per folder, never per row: a plugin hands over what it knows about the items of a whole folder
//! at once; filemar caches it and paints, sorts, groups and filters from the cache.
//!
//! In API 0.9 that is three calls, each replacing its part of the plugin's data of the folder and keeping the
//! others: the marks of its items ([`super::FmHostApi::set_item_marks`], [`FmItemMark`]), the values its items
//! have for one of the plugin's fields ([`super::FmHostApi::set_item_values`], [`FmItemValue`]) and the status
//! bar text ([`super::FmHostApi::set_folder_status`]). An item is always named by its full path, a node by its
//! path. A field ([`super::FmField`]) is a column in the folders where the plugin gave items values for it, or
//! where its marks show their texts in it ([`FmMark::column`]).
//!
//! A plugin built for API 0.8 hands everything over in one [`FmFolderData`] and registers columns
//! ([`FmColumn`]).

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

/// [`FmColumn::align`]: text at the left edge of the cell.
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

/// [`FmColumn::flags`]: `Sort by <title>` in the sort menus, and a click on the column's header sorts by it. The
/// value of an item is its cell text in the column ([`FmFolderData::cell_texts`]), else the text of its marks in the
/// column (several: joined with ", "), compared in natural order; items without one come last. Folders stay before
/// files.
pub const COLUMN_SORT: u32 = 1 << 0;
/// `Group by <title>` in View → Group by (details view): a group per distinct cell text (API 0.5), else per mark,
/// named by the cell text or the mark's label (else its text), in natural order; an item with several marks in the
/// column joins the group of its first one; items with neither form the last group.
pub const COLUMN_GROUP: u32 = 1 << 1;
/// A quick filter chip named by the column's title: its menu lists the values of the column (cell texts and marks)
/// that items of the shown folder have; picking one shows only the items with that value.
pub const COLUMN_FILTER: u32 = 1 << 2;
/// All column flags this API version knows.
pub const COLUMN_ALL: u32 = COLUMN_SORT | COLUMN_GROUP | COLUMN_FILTER;

/// Largest width and height of an [`FmIcon`] in pixels.
pub const ICON_MAX_SIZE: u32 = 256;

/// A column of the details view.
///
/// It is shown in the folders the plugin set data for ([`FmFolderData`], even without marks), after the built-in
/// columns; the user can hide and move it. A cell shows the item's cell text for this column
/// ([`FmFolderData::cell_texts`], API 0.5), else the text of the item's marks for it ([`FmMark`]).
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
    /// `COLUMN_*` flags (API 0.4).
    pub flags: u32,
}

/// A mark: what folder data assigns to an item. Shown as text in its column (with the label as tooltip), with
/// [`MARK_COLOR_NAME`] as the color of the item's name, and with `icon` / `overlay` in the item's icon – in every
/// view.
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
/// removes the icon with all its images. An icon of a plugin built for API 0.8 has one image.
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
    /// From a plugin built for API 0.8: drives shown with this icon in the navigation pane and This PC (`DRIVE_*`
    /// flags); 0: none. When several icons name a kind, the first one registered wins. API 0.9: 0 – which drives
    /// an icon stands for is [`super::FmHostApi::set_drive_icon`]'s to say.
    pub drive_kinds: u32,
    /// 1: the image is for dark themes; 0: for light themes, and for dark ones while the icon has no image for
    /// them (API 0.9).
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

/// The data of one folder of a plugin built for API 0.8: the marks of its items, per-item cell texts and a status
/// bar text.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmFolderData {
    pub size: usize,
    /// Full path of the folder, as in [`super::FmEvent::folder`].
    pub folder: FmStr,
    /// Names of items in the folder (not paths; in a virtual folder of the plugin the items' full paths; in a level
    /// of a virtual file system, API 0.9, the entries' addresses or the real paths of entries that have one). An item
    /// missing here has no mark; a name listed several times gets every mark listed for it, in that order (the
    /// column shows their texts, the first mark with a color, icon or overlay gives it).
    pub names: FmStrList,
    /// Id of a registered mark per name; as many as `names`. Unknown ids are ignored.
    pub marks: FmStrList,
    /// Shown in the status bar while the folder is shown (e.g. `"Git: main"`); may be empty.
    pub status: FmStr,
    /// Per-item values in the plugin's columns (API 0.5): item `cell_names[i]` (named like in `names`) shows
    /// `cell_texts[i]` in the column `cell_columns[i]` (an id of one of the plugin's columns). The three lists are
    /// equally long. A cell text takes the place of the marks' texts in that column, and sorting, grouping and quick
    /// filters use it. Meant for values with many distinct texts (a hash, a commit message), where one mark per
    /// value would not scale.
    pub cell_names: FmStrList,
    pub cell_columns: FmStrList,
    pub cell_texts: FmStrList,
}
