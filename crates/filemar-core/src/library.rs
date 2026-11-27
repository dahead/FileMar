//! The library view's model (`ViewMode::Library`): a folder as a bookcase. Its own files are the books of its
//! first shelf, each subfolder is a shelf of its own, read only when it comes into view ([`read_shelf`]). A book's
//! spine is as thick as the logarithm of its size ([`spine`]); its volume (paperback, tall volume, carton, face-out
//! e-book, a box for a folder) follows its kind ([`Volume::of`]). [`fill`] finds how many volumes one shelf holds,
//! [`rows`] breaks a long row of volumes into shelves.

use crate::control::Control;
use crate::dir_reader::DirReader;
use crate::listing::sort::{FolderPlacement, SortOrder, sort_indices};
use crate::listing::{ItemIx, ItemVec, Listing};
use crate::scape::class::FileClass;
use std::io;
use std::path::Path;

/// How a file stands on a shelf.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Volume {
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
    /// The volume of the item named `name`.
    pub fn of(name: &str, is_dir: bool) -> Volume {
        if is_dir {
            return Volume::Box;
        }
        let ext = match name.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() => ext,
            _ => "",
        };
        if is_ebook(ext) {
            return Volume::Ebook;
        }
        match FileClass::of(ext) {
            FileClass::Image | FileClass::Video => Volume::Tall,
            FileClass::Archive => Volume::Carton,
            _ => Volume::Paperback,
        }
    }

    /// Where on a shelf the volume stands: the e-books first, then books and cartons, the boxes last.
    pub fn rank(self) -> u8 {
        match self {
            Volume::Ebook => 0,
            Volume::Paperback | Volume::Tall | Volume::Carton => 1,
            Volume::Box => 2,
        }
    }
}

/// Whether a file with the extension `ext` (without the dot, any case) is an e-book.
pub fn is_ebook(ext: &str) -> bool {
    ["epub", "mobi", "azw3", "pdf"].iter().any(|e| ext.eq_ignore_ascii_case(e))
}

/// The thickness of the spine of a file of `size` bytes, from `min` (1 KB and less) to `max` (10 GB and more),
/// growing with the logarithm of the size.
pub fn spine(size: u64, min: f32, max: f32) -> f32 {
    const FROM: f32 = 3.0;
    const TO: f32 = 10.0;
    let t = (((size.max(1) as f64).log10() as f32 - FROM) / (TO - FROM)).clamp(0.0, 1.0);
    min + (max - min) * t
}

/// A subfolder's shelf as read: its items and their order on the shelf (e-books first, the boxes last, each part
/// in the tab's sort order) with each item's volume. Hidden items are kept; the view leaves them out.
pub struct Shelf {
    pub listing: Listing,
    pub order: Vec<ItemIx>,
    /// The volume of each item, by item index.
    pub volumes: ItemVec<Volume>,
}

impl Shelf {
    /// The shelf of the items in `listing`, sorted by `sort`.
    pub fn new(listing: Listing, sort: SortOrder) -> Shelf {
        let mut order: Vec<ItemIx> = listing.ixs().collect();
        sort_indices(&listing, &mut order, sort, FolderPlacement::Last);
        let volumes: ItemVec<Volume> =
            listing.ixs().map(|i| Volume::of(listing.name(i), listing[i].is_dir())).collect();
        // Stable: each part keeps the sort order.
        order.sort_by_key(|&i| volumes[i].rank());
        Shelf { listing, order, volumes }
    }

    /// The number of items on the shelf, and of folders among them (hidden ones only with `hidden`).
    pub fn counts(&self, hidden: bool) -> (usize, usize) {
        let shown = self.listing.items().iter().filter(|it| hidden || !it.is_hidden());
        shown.fold((0, 0), |(n, dirs), it| (n + 1, dirs + usize::from(it.is_dir())))
    }
}

/// Reads the shelf of the folder `dir`, sorted by `sort`; stops early (an error carrying
/// [`Cancelled`](crate::control::Cancelled)) once `control` is cancelled, so a slow folder that left the view is not
/// read to its end.
pub fn read_shelf(dir: &Path, reader: &dyn DirReader, control: &Control, sort: SortOrder) -> io::Result<Shelf> {
    let mut listing = Listing::default();
    let stop = || control.is_cancelled();
    reader.read_dir_until(
        dir,
        &mut |name, meta| {
            listing.push_os(name, meta);
        },
        &stop,
    )?;
    if control.is_cancelled() {
        return Err(crate::control::Cancelled.into());
    }
    Ok(Shelf::new(listing, sort))
}

/// How many of the volumes with the widths `widths` (in shelf order, each followed by `gap`) stand on a shelf
/// `room` wide: all of them where they fit, else as many as leave room for an end piece `end` wide.
pub fn fill(widths: impl Iterator<Item = f32>, room: f32, gap: f32, end: f32) -> usize {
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
pub fn rows(widths: impl Iterator<Item = f32>, room: f32, gap: f32, out: &mut Vec<u32>) {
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
