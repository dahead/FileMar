//! The library view's model (mode `"Library"`): a folder as a bookcase. Its own files are the books of its
//! first shelf, each subfolder is a shelf of its own, read only when it comes into view ([`read_shelf`]). A book's
//! spine is as thick as the logarithm of its size ([`spine`]); its volume (paperback, tall volume, carton, face-out
//! e-book, a box for a folder) follows its kind ([`Volume::of`]). [`fill`] finds how many volumes one shelf holds,
//! [`rows`] breaks a long row of volumes into shelves. A [`Shelf`] names one shelf of the bookcase, a
//! [`ShelfListing`] is what a subfolder's shelf holds.

use filemar_core::settings::SortOrder;
use filemar_fs::control::Control;
use filemar_fs::listing::DirReader;
use filemar_fs::listing::FolderPlacement;
use filemar_fs::listing::{Ext, FileType, ItemIx, ItemVec, Listing};
use filemar_fs::path::LocalPath;
use filemar_fs::tree::FileClass;
use filemar_view::columns::{ColumnRegistry, SortCx, order};
use std::io;

/// A shelf of the bookcase: the shown folder's own items, or one of its subfolders. In the bookcase's order: the
/// folder's own shelf first, then the subfolders'.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Shelf {
    Own,
    Sub(SubShelf),
}

impl Shelf {
    /// The subfolder's shelf this is, if it is one.
    pub(crate) fn sub(self) -> Option<SubShelf> {
        match self {
            Shelf::Own => None,
            Shelf::Sub(s) => Some(s),
        }
    }

    /// The shelf below this one in the bookcase.
    pub(crate) fn below(self) -> Shelf {
        match self {
            Shelf::Own => Shelf::Sub(SubShelf(0)),
            Shelf::Sub(SubShelf(n)) => Shelf::Sub(SubShelf(n + 1)),
        }
    }
}

/// A subfolder's shelf: the subfolder's place among the shown folder's subfolders, from 0.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) struct SubShelf(u32);

impl SubShelf {
    /// The shelf of the subfolder at `index` among the subfolders.
    pub(crate) fn new(index: usize) -> SubShelf {
        SubShelf(index as u32)
    }

    /// The subfolder's place among the subfolders.
    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

/// How a file stands on a shelf.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Volume {
    /// Documents, code, sound, programs and the rest: an upright paperback.
    Paperback,
    /// Images and videos: a tall picture volume.
    Tall,
    /// Archives: a carton, wider than a spine.
    Carton,
    /// E-books (EPUB, MOBI, AZW3, PDF): face out at the shelf's start, showing their cover.
    Ebook,
    /// A folder inside the shelf's folder: a closed archive box at the shelf's end.
    Box,
}

impl Volume {
    /// The volume of an item of type `ty`.
    pub(crate) fn of(ty: &FileType) -> Volume {
        let ext = match ty {
            FileType::Folder => return Volume::Box,
            FileType::File(ext) => ext.as_ref(),
        };
        if ext.is_some_and(is_ebook) {
            return Volume::Ebook;
        }
        match FileClass::of(ext) {
            FileClass::Image | FileClass::Video => Volume::Tall,
            FileClass::Archive => Volume::Carton,
            FileClass::Code | FileClass::Document | FileClass::Audio | FileClass::Binary | FileClass::Other => {
                Volume::Paperback
            }
        }
    }

    /// Where on a shelf the volume stands: the e-books first, then books and cartons, the boxes last.
    pub(crate) fn rank(self) -> u8 {
        match self {
            Volume::Ebook => 0,
            Volume::Paperback | Volume::Tall | Volume::Carton => 1,
            Volume::Box => 2,
        }
    }
}

/// Whether a file with the extension `ext` is an e-book.
fn is_ebook(ext: &Ext) -> bool {
    matches!(ext.as_str(), "epub" | "mobi" | "azw3" | "pdf")
}

/// The thickness of the spine of a file of `size` bytes, from `min` (1 KB and less) to `max` (10 GB and more),
/// growing with the logarithm of the size.
pub(crate) fn spine(size: u64, min: f32, max: f32) -> f32 {
    const FROM: f32 = 3.0;
    const TO: f32 = 10.0;
    let t = (((size.max(1) as f64).log10() as f32 - FROM) / (TO - FROM)).clamp(0.0, 1.0);
    min + (max - min) * t
}

/// A subfolder's shelf as read: its items and their order on the shelf (e-books first, the boxes last, each part
/// in the tab's sort order) with each item's volume. Hidden items are kept; the view leaves them out.
pub(crate) struct ShelfListing {
    pub listing: Listing,
    pub order: Vec<ItemIx>,
    /// The volume of each item, by item index.
    pub volumes: ItemVec<Volume>,
}

impl ShelfListing {
    /// The shelf of the items in `listing`, sorted by `sort` with the columns of `columns`.
    pub(crate) fn new(listing: Listing, sort: SortOrder, columns: &ColumnRegistry) -> ShelfListing {
        let mut shelf: Vec<ItemIx> = listing.ixs().collect();
        order::sort(columns, &SortCx { listing: &listing, list: None }, &mut shelf, sort, FolderPlacement::Last);
        let volumes: ItemVec<Volume> = listing.ixs().map(|i| Volume::of(&listing.file_type(i))).collect();
        // Stable: each part keeps the sort order.
        shelf.sort_by_key(|&i| volumes[i].rank());
        ShelfListing { listing, order: shelf, volumes }
    }
}

/// Reads the shelf of the folder `dir`, sorted by `sort`; stops early (an error carrying
/// [`Cancelled`](filemar_fs::control::Cancelled), from the reader) once `control` is cancelled, so a slow folder that left
/// the view is not read to its end.
pub(crate) fn read_shelf(
    dir: &LocalPath,
    reader: &dyn DirReader,
    control: &Control,
    sort: SortOrder,
    columns: &ColumnRegistry,
) -> io::Result<ShelfListing> {
    let mut listing = Listing::default();
    reader.read_dir_until(
        dir,
        &mut |name, meta| {
            listing.push_os(name, meta);
        },
        control,
    )?;
    Ok(ShelfListing::new(listing, sort, columns))
}

/// How many of the volumes with the widths `widths` (in shelf order, each followed by `gap`) stand on a shelf
/// `room` wide: all of them where they fit, else as many as leave room for an end piece `end` wide.
pub(crate) fn fill(widths: impl Iterator<Item = f32>, room: f32, gap: f32, end: f32) -> usize {
    let (mut used, mut n, mut with_end) = (0.0, 0, 0);
    for w in widths {
        if used + w > room {
            return with_end;
        }
        used += w + gap;
        n += 1;
        if used + end <= room {
            with_end = n;
        }
    }
    n
}

/// Breaks the volumes with the widths `widths` (each followed by `gap`) into shelves `room` wide: `out` gets the
/// index of each shelf's first volume (at least one shelf, and at least one volume per shelf).
pub(crate) fn rows(widths: impl Iterator<Item = f32>, room: f32, gap: f32, out: &mut Vec<u32>) {
    out.clear();
    out.push(0);
    let mut used = 0.0;
    for (i, w) in widths.enumerate() {
        if used > 0.0 && used + w > room {
            out.push(i as u32);
            used = 0.0;
        }
        used += w + gap;
    }
}
