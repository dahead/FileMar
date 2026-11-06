//! Compact folder listing: all names live in two string arenas (original and lowercase),
//! entries are small fixed-size structs. No heap allocation per entry.

/// Attribute bits (Windows FILE_ATTRIBUTE_* values, mapped on Linux).
pub const ATTR_HIDDEN: u32 = 0x2;
pub const ATTR_DIRECTORY: u32 = 0x10;
pub const ATTR_REPARSE: u32 = 0x400;

#[derive(Clone, Copy, Debug, Default)]
pub struct Entry {
    pub name_off: u32,
    pub name_len: u32,
    pub lower_off: u32,
    pub lower_len: u32,
    /// Byte offset of the extension (after the last dot) within the lowercase name; == lower_len if none.
    pub ext_start: u32,
    pub attrs: u32,
    pub size: u64,
    /// Last write time in seconds since the Unix epoch.
    pub mtime: i64,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.attrs & ATTR_DIRECTORY != 0
    }
}

#[derive(Default)]
pub struct Listing {
    pub names: String,
    pub lower: String,
    pub entries: Vec<Entry>,
}

impl Listing {
    pub fn with_capacity(entries: usize) -> Self {
        Self {
            names: String::with_capacity(entries * 16),
            lower: String::with_capacity(entries * 16),
            entries: Vec::with_capacity(entries),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn name(&self, i: usize) -> &str {
        let e = &self.entries[i];
        &self.names[e.name_off as usize..(e.name_off + e.name_len) as usize]
    }

    pub fn lower(&self, i: usize) -> &str {
        let e = &self.entries[i];
        &self.lower[e.lower_off as usize..(e.lower_off + e.lower_len) as usize]
    }

    /// Lowercase extension without the dot ("" for folders and files without one).
    pub fn ext(&self, i: usize) -> &str {
        let e = &self.entries[i];
        if e.is_dir() {
            return "";
        }
        &self.lower[(e.lower_off + e.ext_start) as usize..(e.lower_off + e.lower_len) as usize]
    }

    /// Appends an entry whose name is already UTF-8.
    pub fn push_str(&mut self, name: &str, attrs: u32, size: u64, mtime: i64) {
        let name_off = self.names.len() as u32;
        self.names.push_str(name);
        self.finish_push(name_off, attrs, size, mtime);
    }

    /// Appends an entry whose name is UTF-16 (Windows), decoded straight into the arena.
    pub fn push_utf16(&mut self, name: &[u16], attrs: u32, size: u64, mtime: i64) {
        let name_off = self.names.len() as u32;
        if name.iter().all(|&c| c < 0x80) {
            // ASCII fast path: no decoding needed.
            self.names.extend(name.iter().map(|&c| c as u8 as char));
        } else {
            for c in char::decode_utf16(name.iter().copied()) {
                self.names.push(c.unwrap_or(char::REPLACEMENT_CHARACTER));
            }
        }
        self.finish_push(name_off, attrs, size, mtime);
    }

    fn finish_push(&mut self, name_off: u32, attrs: u32, size: u64, mtime: i64) {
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
        let ext_start = match lower.rfind('.') {
            Some(p) if p > 0 => p as u32 + 1,
            _ => lower_len,
        };
        self.entries.push(Entry {
            name_off,
            name_len: self.names.len() as u32 - name_off,
            lower_off,
            lower_len,
            ext_start,
            attrs,
            size,
            mtime,
        });
    }

    /// Moves all entries of `other` to the end of this listing (used to merge streamed batches).
    pub fn append(&mut self, other: Listing) {
        let name_base = self.names.len() as u32;
        let lower_base = self.lower.len() as u32;
        self.names.push_str(&other.names);
        self.lower.push_str(&other.lower);
        self.entries.extend(other.entries.into_iter().map(|mut e| {
            e.name_off += name_base;
            e.lower_off += lower_base;
            e
        }));
    }

    /// Approximate heap memory used by this listing in bytes.
    pub fn heap_bytes(&self) -> usize {
        self.names.capacity() + self.lower.capacity() + self.entries.capacity() * size_of::<Entry>()
    }
}
