//! What a column's cell works with: the item and the list for its text ([`CellCx`]), its painting ([`PaintCx`]),
//! its place in the column's order ([`SortCx`]) and its auto width ([`MeasureCx`]).

use crate::paint::ItemState;
use crate::rows::RowFacts;
use crate::view_cx::{ViewMut, ViewRead};
use crate::view_host::ItemIcons;
use filemar_fs::listing::{FileItem, ItemIx, Listing};
use filemar_ui_base::geom::Rect;
use gpui::Rgba;

/// The item whose cell text is asked for, and the list it is in.
pub struct CellCx<'c> {
    /// The list as the views read it (its core, folder sizes, compare marks).
    pub view: &'c ViewRead<'c>,
    /// What the list knows beside the views' facts (the app's columns read theirs through it).
    pub facts: &'c dyn RowFacts,
    /// The type names of the system.
    pub icons: &'c mut dyn ItemIcons,
    pub item: ItemIx,
    pub it: &'c FileItem,
}

/// The item whose cell is painted, where, and how it looks.
pub struct PaintCx<'p, 'a> {
    pub vcx: &'p mut ViewMut<'a>,
    pub facts: &'p dyn RowFacts,
    pub item: ItemIx,
    pub it: &'p FileItem,
    /// The row and the cell in window coordinates, and the part of the cell that is visible.
    pub row: Rect,
    pub cell: Rect,
    pub clip: Rect,
    /// The color under the row (for fading icons and tag dots).
    pub under: Rgba,
    /// The colors of the name and of everything else written in the row.
    pub ink: Rgba,
    pub quiet_ink: Rgba,
    /// How far the item is faded (cut, hidden).
    pub fade: f32,
    pub state: ItemState,
    /// The icon size of the rows in points.
    pub icon_size: f32,
}

/// What an item's place in a column's order is read from.
#[derive(Clone, Copy)]
pub struct SortCx<'s> {
    pub listing: &'s Listing,
    /// The list beside the listing (folder sizes, compare marks, tags) and its facts; `None` while a folder is read
    /// in the background, where only columns without [`super::Needs`] sort.
    pub list: Option<(&'s ViewRead<'s>, &'s dyn RowFacts)>,
}

/// What a column's auto width is measured with.
pub struct MeasureCx<'m> {
    pub view: &'m ViewRead<'m>,
    pub icons: &'m mut dyn ItemIcons,
    /// The width of a text in the rows' font.
    pub measure: &'m mut dyn FnMut(&str) -> f32,
    /// A buffer for the texts measured.
    pub text: &'m mut String,
    /// Set when some text was not known yet (type names on their way): the widths are measured again soon.
    pub pending: bool,
}
