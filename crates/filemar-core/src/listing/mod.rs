//! Compact folder listing: all names live in one string arena (each name followed by its lowercase form), items
//! are small fixed-size structs and extensions are interned. No heap allocation per item.

pub mod changes;
mod extensions;
pub mod filter;
pub mod group;
mod ix;
pub mod sort;

pub use extensions::Extensions;
pub use ix::{ItemIx, ItemVec};
use std::ffi::{OsStr, OsString};
use std::ops::Index;
use std::path::{Path, PathBuf};

/// Attribute bits (Windows `FILE_ATTRIBUTE_*` values; the Linux enumeration maps to them).
pub const ATTR_READONLY: u32 = 0x1;
pub const ATTR_HIDDEN: u32 = 0x2;
pub const ATTR_SYSTEM: u32 = 0x4;
pub const ATTR_DIRECTORY: u32 = 0x10;
pub const ATTR_ARCHIVE: u32 = 0x20;
pub const ATTR_REPARSE: u32 = 0x400;
pub const ATTR_OFFLINE: u32 = 0x1000;
/// Cloud file kept on this device ("Always keep on this device").
pub const ATTR_PINNED: u32 = 0x8_0000;
/// Cloud placeholder that is downloaded when opened.
pub const ATTR_RECALL_ON_OPEN: u32 = 0x4_0000;
/// Cloud placeholder whose content is not on the disk (OneDrive "online only").
pub const ATTR_RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
/// filemar's own flag (unused by Windows): a symbolic link or junction (Windows marks cloud placeholders as reparse
/// points too, so [`ATTR_REPARSE`] alone does not say "link"). Its icon gets the link arrow.
pub const ATTR_LINK: u32 = 0x4000_0000;
/// filemar's own flag (unused by Windows): the item was deleted after the listing was read (watcher). Removed items
/// stay in the arena but leave every index vector.
pub const ATTR_REMOVED: u32 = 0x8000_0000;

/// One item of a folder (56 bytes: a 100k folder's items take 5.6 MB). The name is at `text_off` in the arena of
/// the owning [`Listing`], its lowercase form right after it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileItem {
    text_off: u32,
    /// Bytes of the name and of its lowercase form (file names have at most 255 UTF-16 units / bytes).
    name_len: u16,
    lower_len: u16,
    /// Interned lowercase extension, see [`Extensions`]; 0 = none.
    pub ext_id: u16,
    pub attrs: u32,
    pub size: u64,
    /// Last write time, seconds since the Unix epoch.
    pub modified: i64,
    /// Creation time, seconds since the Unix epoch (0 if the file system does not record it).
    pub created: i64,
    /// Prefix key for fast natural sorting, see [`sort::natural_key`].
    pub name_key: [u64; 2],
}

impl FileItem {
    pub fn is_dir(&self) -> bool {
        self.attrs & ATTR_DIRECTORY != 0
    }

    /// A symbolic link or junction ([`ATTR_LINK`]).
    pub fn is_link(&self) -> bool {
        self.attrs & ATTR_LINK != 0
    }

    pub fn is_removed(&self) -> bool {
        self.attrs & ATTR_REMOVED != 0
    }

    pub fn is_hidden(&self) -> bool {
        self.attrs & ATTR_HIDDEN != 0
    }

    /// Cloud file whose content must be downloaded before it can be read.
    pub fn is_cloud_only(&self) -> bool {
        self.attrs & (ATTR_RECALL_ON_DATA_ACCESS | ATTR_RECALL_ON_OPEN | ATTR_OFFLINE) != 0
    }
}

/// Metadata of an item before it is added to a listing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemMeta {
    pub attrs: u32,
    pub size: u64,
    pub modified: i64,
    pub created: i64,
    /// Last access and last metadata change (Linux `ctime`, Windows `ChangeTime`), seconds; 0 = unknown.
    pub accessed: i64,
    pub changed: i64,
    /// Bytes the item takes on its drive (whole blocks; less for a sparse, compressed or cloud file); 0 = unknown.
    /// Not kept in a [`Listing`]: folder sizes read it while they walk.
    pub allocated: u64,
    /// A file with several names (hard links): equal for every name of it within one file system; 0 = a single
    /// name or unknown. Not kept in a [`Listing`].
    pub hard_link_id: u64,
}

/// Longest name kept (bytes); longer ones (only possible inside ZIP files) are cut at a character boundary.
const MAX_NAME: usize = u16::MAX as usize;

#[derive(Default, Clone)]
pub struct Listing {
    /// Every item's name followed by its lowercase form.
    text: String,
    items: Vec<FileItem>,
    /// Access and change time of each item (by index), kept beside the items so [`FileItem`] stays small for the
    /// sort and filter passes.
    times: Vec<[i64; 2]>,
    extensions: Extensions,
    /// Original names that are not valid Unicode (Linux only, rare), by item index. `names` holds a lossy copy.
    raw_names: Vec<(u32, OsString)>,
}

impl Listing {
    pub fn with_capacity(items: usize) -> Self {
        Self {
            text: String::with_capacity(items * 32),
            items: Vec::with_capacity(items),
            times: Vec::with_capacity(items),
            ..Default::default()
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Both hold the same names in the same order, so an item index means the same item in both (one pass over
    /// the name arenas, no per-item work).
    pub fn same_names(&self, other: &Listing) -> bool {
        self.items.len() == other.items.len() && self.text == other.text
    }

    pub fn items(&self) -> &[FileItem] {
        &self.items
    }

    /// Every item index of this listing, in arena order (removed items included).
    pub fn ixs(&self) -> impl DoubleEndedIterator<Item = ItemIx> + ExactSizeIterator + use<> {
        (0..self.items.len() as u32).map(ItemIx::new)
    }

    /// `i` is an item of this listing (removed items included).
    pub fn contains(&self, i: ItemIx) -> bool {
        i.as_usize() < self.items.len()
    }

    pub fn item(&self, i: ItemIx) -> &FileItem {
        &self.items[i.as_usize()]
    }

    /// Last access time of item `i` (0 = unknown).
    pub fn accessed(&self, i: ItemIx) -> i64 {
        self.times[i.as_usize()][0]
    }

    /// Last metadata change of item `i` (0 = unknown).
    pub fn changed(&self, i: ItemIx) -> i64 {
        self.times[i.as_usize()][1]
    }

    /// The metadata of item `i` as it was pushed (or last set).
    pub fn meta(&self, i: ItemIx) -> ItemMeta {
        let it = &self.items[i.as_usize()];
        let [accessed, changed] = self.times[i.as_usize()];
        ItemMeta {
            attrs: it.attrs,
            size: it.size,
            modified: it.modified,
            created: it.created,
            accessed,
            changed,
            ..ItemMeta::default()
        }
    }

    pub fn extensions(&self) -> &Extensions {
        &self.extensions
    }

    /// Display name (lossy for names that are not valid Unicode).
    pub fn name(&self, i: ItemIx) -> &str {
        let e = &self.items[i.as_usize()];
        let start = e.text_off as usize;
        &self.text[start..start + e.name_len as usize]
    }

    /// Lowercase name, used for sorting, filtering and type-ahead.
    pub fn lower(&self, i: ItemIx) -> &str {
        let e = &self.items[i.as_usize()];
        let start = e.text_off as usize + e.name_len as usize;
        &self.text[start..start + e.lower_len as usize]
    }

    /// Lowercase extension without the dot ("" for folders and files without one).
    pub fn ext(&self, i: ItemIx) -> &str {
        self.extensions.name(self.items[i.as_usize()].ext_id)
    }

    /// The exact file name as stored by the file system; use this for every file operation.
    pub fn os_name(&self, i: ItemIx) -> &OsStr {
        match self.raw_names.binary_search_by_key(&i.as_u32(), |(idx, _)| *idx) {
            Ok(pos) => &self.raw_names[pos].1,
            Err(_) => OsStr::new(self.name(i)),
        }
    }

    pub fn path(&self, folder: &Path, i: ItemIx) -> PathBuf {
        folder.join(self.os_name(i))
    }

    /// Appends an item whose name is valid UTF-8; returns its index.
    pub fn push_str(&mut self, name: &str, meta: ItemMeta) -> ItemIx {
        let i = ItemIx::from_usize(self.items.len());
        let text_off = self.text.len() as u32;
        self.text.push_str(name);
        self.finish_push(text_off, meta);
        i
    }

    /// Appends an item from an OS file name; names that are not valid Unicode are kept exactly. Returns its index.
    pub fn push_os(&mut self, name: &OsStr, meta: ItemMeta) -> ItemIx {
        match name.to_str() {
            Some(s) => self.push_str(s, meta),
            None => {
                self.raw_names.push((self.items.len() as u32, name.to_owned()));
                self.push_str(&name.to_string_lossy(), meta)
            }
        }
    }

    /// Appends an item whose name is UTF-16 (Windows), decoded straight into the arena.
    pub fn push_utf16(&mut self, name: &[u16], meta: ItemMeta) {
        let text_off = self.text.len() as u32;
        if name.iter().all(|&c| c < 0x80) {
            self.text.extend(name.iter().map(|&c| c as u8 as char));
        } else {
            for c in char::decode_utf16(name.iter().copied()) {
                self.text.push(c.unwrap_or(char::REPLACEMENT_CHARACTER));
            }
        }
        self.finish_push(text_off, meta);
    }

    /// Adds the lowercase form after the name that ends the arena (from `text_off`) and the item.
    fn finish_push(&mut self, text_off: u32, meta: ItemMeta) {
        let start = text_off as usize;
        truncate_name(&mut self.text, start);
        let lower_off = self.text.len();
        let name_len = lower_off - start;
        if self.text[start..].is_ascii() {
            for i in start..lower_off {
                let b = self.text.as_bytes()[i].to_ascii_lowercase();
                self.text.push(b as char);
            }
        } else {
            // By index: the arena grows while the name in it is read.
            let mut i = start;
            while i < lower_off {
                let c = self.text[i..].chars().next().unwrap_or_default();
                i += c.len_utf8();
                for l in c.to_lowercase() {
                    self.text.push(l);
                }
            }
        }
        truncate_name(&mut self.text, lower_off);
        let lower = &self.text[lower_off..];
        let is_dir = meta.attrs & ATTR_DIRECTORY != 0;
        let ext_start = match lower.rfind('.') {
            Some(p) if p > 0 && !is_dir => p + 1,
            _ => lower.len(),
        };
        let ext_id = self.extensions.intern(&lower[ext_start..]);
        let name_key = sort::natural_key(lower);
        let lower_len = lower.len() as u16;
        self.items.push(FileItem {
            text_off,
            name_len: name_len as u16,
            lower_len,
            ext_id,
            attrs: meta.attrs & !ATTR_REMOVED,
            size: meta.size,
            modified: meta.modified,
            created: meta.created,
            name_key,
        });
        self.times.push([meta.accessed, meta.changed]);
    }

    /// Moves all items of `other` to the end of this listing (merging streamed batches).
    pub fn append(&mut self, other: Listing) {
        let text_base = self.text.len() as u32;
        let index_base = self.items.len() as u32;
        let ext_map = self.extensions.merge(&other.extensions);
        self.text.push_str(&other.text);
        self.items.extend(other.items.into_iter().map(|mut e| {
            e.text_off += text_base;
            e.ext_id = ext_map[e.ext_id as usize];
            e
        }));
        self.times.extend(other.times);
        self.raw_names.extend(other.raw_names.into_iter().map(|(i, n)| (i + index_base, n)));
    }

    /// Marks item `i` as deleted (see [`ATTR_REMOVED`]).
    pub fn mark_removed(&mut self, i: ItemIx) {
        self.items[i.as_usize()].attrs |= ATTR_REMOVED;
    }

    /// Updates the metadata of item `i` in place (watcher change, statx results arriving later).
    pub fn set_meta(&mut self, i: ItemIx, meta: ItemMeta) {
        let item = &mut self.items[i.as_usize()];
        item.attrs = meta.attrs & !ATTR_REMOVED;
        item.size = meta.size;
        item.modified = meta.modified;
        item.created = meta.created;
        self.times[i.as_usize()] = [meta.accessed, meta.changed];
    }

    /// Index of the item with exactly this name, if any (linear; for single lookups, not hot paths).
    pub fn find(&self, name: &OsStr) -> Option<ItemIx> {
        self.ixs().find(|&i| self.os_name(i) == name)
    }

    /// Approximate heap memory used by this listing in bytes.
    pub fn heap_bytes(&self) -> usize {
        self.text.capacity() + self.items.capacity() * size_of::<FileItem>() + self.times.capacity() * 16
    }
}

impl Index<ItemIx> for Listing {
    type Output = FileItem;

    fn index(&self, i: ItemIx) -> &FileItem {
        &self.items[i.as_usize()]
    }
}

/// Cuts the name that ends `text` (from `start`) to at most [`MAX_NAME`] bytes, at a character boundary.
fn truncate_name(text: &mut String, start: usize) {
    if text.len() - start > MAX_NAME {
        let mut end = start + MAX_NAME;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
}
