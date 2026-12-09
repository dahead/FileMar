//! The columns of the details view by description: each column is one [`ColumnSpec`] – its id, texts, group,
//! widths, alignment, where it stands, which facts it needs, and its cell ([`ColumnCell`]: the text or painting of
//! an item's cell and the item's place in the column's order). The app lists the specs once in a
//! [`ColumnRegistry`]; header, widths, menus, settings and sorting read everything from there.

mod attributes;
mod compare;
mod cx;
mod dates;
mod kind;
mod name;
pub mod order;
mod registry;
mod size;
mod status;
mod tags;

pub use attributes::ATTRIBUTES;
pub use compare::COMPARE;
pub use cx::{CellCx, MeasureCx, PaintCx, SortCx};
pub use dates::{ACCESSED, CHANGED, CREATED, MODIFIED};
pub use filemar_fs::listing::SortValue;
pub use kind::{TYPE, type_fallback};
pub use name::NAME;
pub use registry::ColumnRegistry;
pub use size::SIZE;
pub use status::STATUS;
pub use tags::TAGS;

use crate::paint::IconCtx;
use crate::rows::ListColumns;
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{ItemIx, SortDirection};
use filemar_ui_base::text::{Align, Painter};

/// A column of the details view.
pub struct ColumnSpec {
    pub id: ColumnId,
    /// Message id of the header, the column menu, the settings and "Sort by".
    pub label: &'static str,
    /// Message id in the column menu when it differs (Status: "Status (cloud folders)").
    pub menu_label: Option<&'static str>,
    /// The kind of column: menus and the settings put a separator between two kinds.
    pub group: ColumnGroup,
    /// How the default painter places the cell's text.
    pub align: Align,
    pub widths: Widths,
    pub auto: AutoWidth,
    pub placement: Placement,
    /// Direction used when the user switches to sorting by it (dates and sizes: newest and largest first).
    pub sort_start: SortDirection,
    /// Facts the column needs beside the listing: the list reads them and sorts again when more of them arrive while
    /// it is sorted by the column; with [`Needs::FACTS`] it sorts by the column only on the UI thread.
    pub needs: Needs,
    pub cell: &'static dyn ColumnCell,
}

impl ColumnSpec {
    /// The message id the column menu shows it by.
    pub fn menu_text(&self) -> &'static str {
        self.menu_label.unwrap_or(self.label)
    }

    /// Whether the column menu and the settings offer it for a list with `list`'s facts: a column of the look that
    /// such a list shows, or that names where it is shown (Status: "cloud folders").
    pub fn offered(&self, list: ListColumns) -> bool {
        match self.placement {
            Placement::Look { when } => when(list) || self.menu_label.is_some(),
            Placement::Follows { .. } => false,
        }
    }
}

/// A column is its id.
impl PartialEq for ColumnSpec {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl std::fmt::Debug for ColumnSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ColumnSpec").field(&self.id).finish()
    }
}

/// A column's widths in points before the user sized it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Widths {
    /// Its width while it has no auto width.
    pub default: f32,
    /// The width a list too narrow for every column shrinks it to first (names stay readable longest).
    pub comfortable: f32,
}

/// How a column's auto width is found: the smallest width that keeps its header and text readable.
#[derive(Clone, Copy)]
pub enum AutoWidth {
    /// None: the column keeps its default width.
    None,
    /// Its content is this wide (an icon of a fixed size).
    Content(f32),
    /// As wide as this sample text.
    Sample(&'static str),
    /// As wide as the widest date in the user's date format.
    Dates,
    /// Measured from the list's items (the largest size, the folder's file types).
    Measure(fn(&mut MeasureCx<'_>) -> f32),
}

/// Where a column stands.
#[derive(Clone, Copy)]
pub enum Placement {
    /// The user chooses it in the folder's look (column menu and settings); shown only when `when` says so for the
    /// list (Status: in a cloud folder).
    Look { when: fn(ListColumns) -> bool },
    /// Not part of the look: shown right after `after` when `when` says so for the list (Folder in search results,
    /// Checksum after Hash in a compare result).
    Follows { after: ColumnId, when: fn(ListColumns) -> bool },
}

impl Placement {
    /// A column of the look that every list shows.
    pub const LOOK: Placement = Placement::Look { when: always };

    /// Whether the column is shown in a list with `list`'s facts (where its place allows it).
    pub fn applies(self, list: ListColumns) -> bool {
        match self {
            Placement::Look { when } | Placement::Follows { when, .. } => when(list),
        }
    }
}

/// For [`Placement::Look`]: shown in every list.
pub fn always(_: ListColumns) -> bool {
    true
}

/// The facts a column needs beside the listing, as a set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Needs(u8);

impl Needs {
    /// Only the listing: the column sorts in the reader thread too.
    pub const NONE: Needs = Needs(0);
    /// Its order reads the list beside the listing ([`SortCx::list`]): sorted on the UI thread only.
    pub const FACTS: Needs = Needs(1);
    /// What the files' headers say (dimensions, duration): the list reads them.
    pub const MEDIA: Needs = Needs(1 << 1);
    /// The calculated sizes of folders.
    pub const FOLDER_SIZES: Needs = Needs(1 << 2);
    /// The items' tags.
    pub const TAGS: Needs = Needs(1 << 3);
    /// The marks of "Compare the two lists".
    pub const COMPARE_MARKS: Needs = Needs(1 << 4);
    /// The checksums computed for a compare result.
    pub const CHECKSUMS: Needs = Needs(1 << 5);

    /// Both sets.
    pub const fn and(self, other: Needs) -> Needs {
        Needs(self.0 | other.0)
    }

    /// Whether `self` holds any of `other`.
    pub const fn any(self, other: Needs) -> bool {
        self.0 & other.0 != 0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// What a column shows of an item, and where the item stands in the column's order.
pub trait ColumnCell: Sync {
    /// The cell's text into `out` (cleared first); the default painter draws it in the column's alignment.
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String);

    /// Paints the cell itself (Name with icon and tag dots, Tags, Status); `false`: the default painter draws `text`.
    fn paint(&self, _cx: &mut PaintCx<'_, '_>, _painter: &mut Painter, _ic: &mut IconCtx) -> bool {
        false
    }

    /// The item's place in this column's order.
    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s>;

    /// The places of `items` in this column's order into `out`, one per item in their order. A column that first
    /// works something out for all items (Type: the order of the folder's extensions) does it here once.
    fn sort_values<'s>(&self, cx: &SortCx<'s>, items: &[ItemIx], out: &mut Vec<SortValue<'s>>) {
        out.extend(items.iter().map(|&item| self.sort_value(cx, item)));
    }
}
