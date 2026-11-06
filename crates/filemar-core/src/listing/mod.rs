//! Compact folder listing: all names live in two string arenas (original and lowercase), items are small
//! fixed-size structs and extensions are interned. No heap allocation per item.

pub mod changes;
mod extensions;
pub mod filter;
pub mod sort;

pub use extensions::Extensions;
use std::ffi::{OsStr, OsString};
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
/// filemar's own flag (unused by Windows): the item was deleted after the listing was read (watcher). Removed items
/// stay in the arena but leave every index vector.
pub const ATTR_REMOVED: u32 = 0x8000_0000;

/// One item of a folder. Names are offsets into the arenas of the owning [`Listing`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileItem {
    pub name_off: u32,
    pub name_len: u32,
    pub lower_off: u32,
    pub lower_len: u32,
    /// Byte offset of the extension (after the last dot) within the lowercase name; `== lower_len` if none.
    pub ext_start: u32,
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
}

#[derive(Default, Clone)]
pub struct Listing {
    names: String,
    lower: String,
    items: Vec<FileItem>,
    extensions: Extensions,
    /// Original names that are not valid Unicode (Linux only, rare), by item index. `names` holds a lossy copy.
    raw_names: Vec<(u32, OsString)>,
}

impl Listing {
    pub fn with_capacity(items: usize) -> Self {
        Self {
            names: String::with_capacity(items * 16),
            lower: String::with_capacity(items * 16),
            items: Vec::with_capacity(items),
            ..Default::default()
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn items(&self) -> &[FileItem] {
        &self.items
    }

    pub fn item(&self, i: usize) -> &FileItem {
        &self.items[i]
    }

    pub fn extensions(&self) -> &Extensions {
        &self.extensions
    }

    /// Display name (lossy for names that are not valid Unicode).
    pub fn name(&self, i: usize) -> &str {
        let e = &self.items[i];
        &self.names[e.name_off as usize..(e.name_off + e.name_len) as usize]
    }

    /// Lowercase name, used for sorting, filtering and type-ahead.
    pub fn lower(&self, i: usize) -> &str {
        let e = &self.items[i];
        &self.lower[e.lower_off as usize..(e.lower_off + e.lower_len) as usize]
    }

    /// Lowercase extension without the dot ("" for folders and files without one).
    pub fn ext(&self, i: usize) -> &str {
        self.extensions.name(self.items[i].ext_id)
    }

    /// The exact file name as stored by the file system; use this for every file operation.
    pub fn os_name(&self, i: usize) -> &OsStr {
        match self.raw_names.binary_search_by_key(&(i as u32), |(idx, _)| *idx) {
            Ok(pos) => &self.raw_names[pos].1,
            Err(_) => OsStr::new(self.name(i)),
        }
    }

    pub fn path(&self, folder: &Path, i: usize) -> PathBuf {
        folder.join(self.os_name(i))
    }

    /// Appends an item whose name is valid UTF-8.
    pub fn push_str(&mut self, name: &str, meta: ItemMeta) {
        let name_off = self.names.len() as u32;
        self.names.push_str(name);
        self.finish_push(name_off, meta);
    }

    /// Appends an item from an OS file name; names that are not valid Unicode are kept exactly.
    pub fn push_os(&mut self, name: &OsStr, meta: ItemMeta) {
        match name.to_str() {
            Some(s) => self.push_str(s, meta),
            None => {
                self.raw_names.push((self.items.len() as u32, name.to_owned()));
                self.push_str(&name.to_string_lossy(), meta);
            }
        }
    }

    /// Appends an item whose name is UTF-16 (Windows), decoded straight into the arena.
    pub fn push_utf16(&mut self, name: &[u16], meta: ItemMeta) {
        let name_off = self.names.len() as u32;
        if name.iter().all(|&c| c < 0x80) {
            self.names.extend(name.iter().map(|&c| c as u8 as char));
        } else {
            for c in char::decode_utf16(name.iter().copied()) {
                self.names.push(c.unwrap_or(char::REPLACEMENT_CHARACTER));
            }
        }
        self.finish_push(name_off, meta);
    }

    fn finish_push(&mut self, name_off: u32, meta: ItemMeta) {
        let name = &self.names[name_off as usize..];
        let lower_off = self.lower.len() as u32;
        if name.is_ascii() {
            self.lower.extend(name.bytes().map(|b| b.to_ascii_lowercase() as char));
        } else {
            for c in name.chars() {
                self.lower.extend(c.to_lowercase());
            }
        }
        let lower_len = self.lower.len() as u32 - lower_off;
        let lower = &self.lower[lower_off as usize..];
        let is_dir = meta.attrs & ATTR_DIRECTORY != 0;
        let ext_start = match lower.rfind('.') {
            Some(p) if p > 0 && !is_dir => p as u32 + 1,
            _ => lower_len,
        };
        let ext_id = self.extensions.intern(&lower[ext_start as usize..]);
        let name_key = sort::natural_key(lower);
        self.items.push(FileItem {
            name_off,
            name_len: self.names.len() as u32 - name_off,
            lower_off,
            lower_len,
            ext_start,
            ext_id,
            attrs: meta.attrs & !ATTR_REMOVED,
            size: meta.size,
            modified: meta.modified,
            created: meta.created,
            name_key,
        });
    }

    /// Moves all items of `other` to the end of this listing (merging streamed batches).
    pub fn append(&mut self, other: Listing) {
        let name_base = self.names.len() as u32;
        let lower_base = self.lower.len() as u32;
        let index_base = self.items.len() as u32;
        let ext_map = self.extensions.merge(&other.extensions);
        self.names.push_str(&other.names);
        self.lower.push_str(&other.lower);
        self.items.extend(other.items.into_iter().map(|mut e| {
            e.name_off += name_base;
            e.lower_off += lower_base;
            e.ext_id = ext_map[e.ext_id as usize];
            e
        }));
        self.raw_names.extend(other.raw_names.into_iter().map(|(i, n)| (i + index_base, n)));
    }

    /// Marks item `i` as deleted (see [`ATTR_REMOVED`]).
    pub fn mark_removed(&mut self, i: usize) {
        self.items[i].attrs |= ATTR_REMOVED;
    }

    /// Updates the metadata of item `i` in place (watcher change, statx results arriving later).
    pub fn set_meta(&mut self, i: usize, meta: ItemMeta) {
        let item = &mut self.items[i];
        item.attrs = meta.attrs & !ATTR_REMOVED;
        item.size = meta.size;
        item.modified = meta.modified;
        item.created = meta.created;
    }

    /// Index of the item with exactly this name, if any (linear; for single lookups, not hot paths).
    pub fn find(&self, name: &OsStr) -> Option<usize> {
        (0..self.len()).find(|&i| self.os_name(i) == name)
    }

    /// Approximate heap memory used by this listing in bytes.
    pub fn heap_bytes(&self) -> usize {
        self.names.capacity() + self.lower.capacity() + self.items.capacity() * size_of::<FileItem>()
    }
}

#[cfg(test)]
mod tests;
