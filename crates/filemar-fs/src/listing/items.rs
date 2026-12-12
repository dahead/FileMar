//! A folder's items: names in one string arena and flat fixed-size records.

use super::attrs::{Attr, Attrs, FileSystemError, ItemBits, ItemKind};
use super::extensions::{ExtId, Extensions};
use super::file_type::{Ext, FileType, ext_start};
use super::ix::ItemIx;
use crate::time::Timestamp;
use std::ffi::{OsStr, OsString};
use std::ops::Index;
use std::path::{Path, PathBuf};

/// One item of a folder (56 bytes: a 100k folder's items take 5.6 MB). Its name is in the arena of the owning
/// [`Listing`] ([`NameText`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileItem {
    pub text: NameText,
    /// The extension, interned in the listing's [`Extensions`]; `None` for folders and files without one.
    pub ext_id: Option<ExtId>,
    /// Kind, attributes, file system error and the removed mark: [`FileItem::kind`], [`FileItem::attrs`],
    /// [`FileItem::fs_error`], [`FileItem::is_removed`].
    bits: ItemBits,
    pub size: u64,
    /// Last write time.
    pub modified: Option<Timestamp>,
    /// Creation time (`None` where the file system does not record it).
    pub created: Option<Timestamp>,
    /// Prefix key for fast natural sorting, see [`super::sort::natural_key`].
    pub name_key: [u64; 2],
}

// The size the doc above promises: the items of a large folder are its largest table.
const _: () = assert!(size_of::<FileItem>() == 56);

/// Where an item's name is in its listing's text arena: at `off`, its lowercase form right after it. Only the
/// listing reads and moves it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NameText {
    off: u32,
    /// Bytes of the name and of its lowercase form (file names have at most 255 UTF-16 units / bytes).
    len: u16,
    lower: u16,
}

impl FileItem {
    pub fn kind(&self) -> ItemKind {
        self.bits.kind()
    }

    pub fn attrs(&self) -> Attrs {
        self.bits.attrs()
    }

    /// A folder or a link to one.
    pub fn is_dir(&self) -> bool {
        self.kind().is_folder()
    }

    /// A symbolic link or junction.
    pub fn is_link(&self) -> bool {
        self.kind().is_link()
    }

    /// The item was deleted after the listing was read (watcher). Removed items stay in the arena but leave every
    /// index vector.
    pub fn is_removed(&self) -> bool {
        self.bits.is_removed()
    }

    pub fn is_hidden(&self) -> bool {
        self.attrs().has(Attr::Hidden)
    }

    /// What is wrong with the item's entry in its folder, if anything.
    pub fn fs_error(&self) -> Option<FileSystemError> {
        self.bits.fs_error()
    }

    /// The folder lists the item a second time ([`FileSystemError::DuplicateEntry`]): hidden unless a list shows
    /// duplicate entries.
    pub fn is_duplicate_entry(&self) -> bool {
        self.fs_error() == Some(FileSystemError::DuplicateEntry)
    }

    /// The item's name stood in the folder before ([`FileSystemError::repeats_name`]): work by name leaves it out.
    pub fn repeats_name(&self) -> bool {
        self.fs_error().is_some_and(FileSystemError::repeats_name)
    }

    /// Cloud file whose content must be downloaded before it can be read.
    pub fn is_cloud_only(&self) -> bool {
        self.attrs().cloud_state().needs_download()
    }

    /// A file whose content is here to be read (see [`ItemMeta::is_readable_file`]).
    pub fn is_readable_file(&self) -> bool {
        readable_file(self.kind(), self.attrs())
    }
}

/// No folder, and no cloud file that would have to be downloaded first.
fn readable_file(kind: ItemKind, attrs: Attrs) -> bool {
    !kind.is_folder() && !attrs.cloud_state().needs_download()
}

impl ItemMeta {
    /// A file whose content is here to be read: what gets a thumbnail where thumbnails are shown or made ahead. Not
    /// a folder, and not a file that lies only in the cloud (reading it would download it).
    pub fn is_readable_file(&self) -> bool {
        readable_file(self.kind, self.attrs)
    }
}

/// The identity of a file with several names (hard links): equal for every name of it within one file system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HardLinkId(std::num::NonZeroU64);

impl HardLinkId {
    /// The file with the number `id` (an inode number); `None` for 0.
    pub fn new(id: u64) -> Option<HardLinkId> {
        std::num::NonZeroU64::new(id).map(HardLinkId)
    }
}

/// Metadata of an item before it is added to a listing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemMeta {
    pub kind: ItemKind,
    pub attrs: Attrs,
    pub size: u64,
    pub modified: Option<Timestamp>,
    pub created: Option<Timestamp>,
    /// Last access and last metadata change (Linux `ctime`, Windows `ChangeTime`).
    pub accessed: Option<Timestamp>,
    pub changed: Option<Timestamp>,
    /// Bytes the item takes on its drive (whole blocks; less for a sparse, compressed or cloud file), where the reader
    /// knows it. Not kept in a [`Listing`]: folder sizes read it while they walk.
    pub allocated: Option<u64>,
    /// Set for a file with several names (hard links); `None` for a single name or where it is unknown. Not kept
    /// in a [`Listing`].
    pub hard_link_id: Option<HardLinkId>,
    /// What is wrong with the entry in its folder. Only a reader that lists every entry of a folder sets it
    /// ([`super::DirReader::list_dir`]); a read by name cannot know it.
    pub fs_error: Option<FileSystemError>,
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
    times: Vec<[Option<Timestamp>; 2]>,
    extensions: Extensions,
    /// Original names that are not valid Unicode (Linux only, rare), by item index. `names` holds a lossy copy.
    raw_names: Vec<(u32, OsString)>,
    /// How many items that are not removed carry a [`FileSystemError`], and how many of them are duplicate entries.
    fs_errors: u32,
    duplicates: u32,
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

    /// Last access time of item `i`.
    pub fn accessed(&self, i: ItemIx) -> Option<Timestamp> {
        self.times[i.as_usize()][0]
    }

    /// Last metadata change of item `i`.
    pub fn changed(&self, i: ItemIx) -> Option<Timestamp> {
        self.times[i.as_usize()][1]
    }

    /// The metadata of item `i` as it was pushed (or last set).
    pub fn meta(&self, i: ItemIx) -> ItemMeta {
        let it = &self.items[i.as_usize()];
        let [accessed, changed] = self.times[i.as_usize()];
        ItemMeta {
            kind: it.kind(),
            attrs: it.attrs(),
            size: it.size,
            modified: it.modified,
            created: it.created,
            accessed,
            changed,
            fs_error: it.fs_error(),
            ..ItemMeta::default()
        }
    }

    /// How many items (removed ones left out) are entries their folder lists a second time
    /// ([`FileSystemError::DuplicateEntry`]).
    pub fn duplicate_entries(&self) -> usize {
        self.duplicates as usize
    }

    /// Some item (removed ones left out) carries a [`FileSystemError`]: a name may stand in the listing twice.
    pub fn has_fs_errors(&self) -> bool {
        self.fs_errors > 0
    }

    pub fn extensions(&self) -> &Extensions {
        &self.extensions
    }

    /// Display name (lossy for names that are not valid Unicode).
    pub fn name(&self, i: ItemIx) -> &str {
        let e = &self.items[i.as_usize()];
        let start = e.text.off as usize;
        &self.text[start..start + e.text.len as usize]
    }

    /// Lowercase name, used for sorting, filtering and type-ahead.
    pub fn lower(&self, i: ItemIx) -> &str {
        let e = &self.items[i.as_usize()];
        let start = e.text.off as usize + e.text.len as usize;
        &self.text[start..start + e.text.lower as usize]
    }

    /// The extension of item `i` (`None` for folders and files without one).
    pub fn ext(&self, i: ItemIx) -> Option<&Ext> {
        self.items[i.as_usize()].ext_id.and_then(|id| self.extensions.get(id))
    }

    /// The type of item `i`, as the system names it and draws its icon.
    pub fn file_type(&self, i: ItemIx) -> FileType {
        if self.items[i.as_usize()].is_dir() { FileType::Folder } else { FileType::File(self.ext(i).cloned()) }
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
        let ext_id = match ext_start(lower) {
            Some(at) if !meta.kind.is_folder() => Some(self.extensions.intern(&lower[at..])),
            _ => None,
        };
        let name_key = super::natural::natural_key(lower);
        let lower_len = lower.len() as u16;
        self.items.push(FileItem {
            text: NameText { off: text_off, len: name_len as u16, lower: lower_len },
            ext_id,
            bits: ItemBits::new(meta.kind, meta.attrs, meta.fs_error),
            size: meta.size,
            modified: meta.modified,
            created: meta.created,
            name_key,
        });
        self.times.push([meta.accessed, meta.changed]);
        self.count_error(None, meta.fs_error);
        if meta.fs_error == Some(FileSystemError::SecondFileOfName) {
            self.mark_first_file(ItemIx::from_usize(self.items.len() - 1));
        }
    }

    /// Keeps the error counts right for an item whose error changed from `old` to `new` (a removed item has none).
    fn count_error(&mut self, old: Option<FileSystemError>, new: Option<FileSystemError>) {
        let duplicate = |e| u32::from(e == Some(FileSystemError::DuplicateEntry));
        self.fs_errors = self.fs_errors + u32::from(new.is_some()) - u32::from(old.is_some());
        self.duplicates = self.duplicates + duplicate(new) - duplicate(old);
    }

    /// Sets the file system error of item `i`.
    fn set_fs_error(&mut self, i: ItemIx, error: Option<FileSystemError>) {
        let item = &mut self.items[i.as_usize()];
        let old = item.fs_error();
        let mut bits = ItemBits::new(item.kind(), item.attrs(), error);
        if item.is_removed() {
            bits.mark_removed();
        } else {
            self.count_error(old, error);
        }
        self.items[i.as_usize()].bits = bits;
    }

    /// Item `second` is the second file of its name: the entry before it that has the name without an error is the
    /// first one ([`FileSystemError::FirstFileOfName`]). Linear, for a case a sound file system never shows.
    fn mark_first_file(&mut self, second: ItemIx) {
        let first = self.ixs().take(second.as_usize()).find(|&i| {
            let it = &self.items[i.as_usize()];
            !it.is_removed() && it.fs_error().is_none() && self.os_name(i) == self.os_name(second)
        });
        if let Some(first) = first {
            self.set_fs_error(first, Some(FileSystemError::FirstFileOfName));
        }
    }

    /// Moves all items of `other` to the end of this listing (merging streamed batches).
    pub fn append(&mut self, other: Listing) {
        let text_base = self.text.len() as u32;
        let index_base = self.items.len() as u32;
        // A second file of a name may have its first one among the items here: found once the batch is in.
        let second_files = other.fs_errors > other.duplicates;
        self.fs_errors += other.fs_errors;
        self.duplicates += other.duplicates;
        let ext_map = self.extensions.merge(&other.extensions);
        self.text.push_str(&other.text);
        self.items.extend(other.items.into_iter().map(|mut e| {
            e.text.off += text_base;
            e.ext_id = ext_map[e.ext_id];
            e
        }));
        self.times.extend(other.times);
        self.raw_names.extend(other.raw_names.into_iter().map(|(i, n)| (i + index_base, n)));
        if second_files {
            for i in self.ixs().skip(index_base as usize) {
                if self.items[i.as_usize()].fs_error() == Some(FileSystemError::SecondFileOfName) {
                    self.mark_first_file(i);
                }
            }
        }
    }

    /// Marks item `i` as deleted (see [`FileItem::is_removed`]).
    pub fn mark_removed(&mut self, i: ItemIx) {
        let item = &mut self.items[i.as_usize()];
        if !item.is_removed() {
            let error = item.fs_error();
            item.bits.mark_removed();
            self.count_error(error, None);
        }
    }

    /// Updates the metadata of item `i` in place (watcher change, statx results arriving later). A file system
    /// error the item carries stays where `meta` names none: a read by name, which such a change comes from, does
    /// not know it.
    pub fn set_meta(&mut self, i: ItemIx, meta: ItemMeta) {
        let item = &self.items[i.as_usize()];
        let old = item.fs_error();
        let error = meta.fs_error.or(old);
        // A removed item is not counted, and is no longer removed with its new metadata.
        self.count_error(old.filter(|_| !item.is_removed()), error);
        let item = &mut self.items[i.as_usize()];
        item.bits = ItemBits::new(meta.kind, meta.attrs, error);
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
        self.text.capacity()
            + self.items.capacity() * size_of::<FileItem>()
            + self.times.capacity() * size_of::<[Option<Timestamp>; 2]>()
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
