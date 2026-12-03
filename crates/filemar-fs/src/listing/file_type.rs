//! What type a file is by its name: its extension ([`Ext`]), and the type the system names and draws an icon for
//! ([`FileType`]).

use super::attrs::ItemKind;
use std::borrow::Borrow;
use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::path::Path;

/// A file extension: case-folded (lowercase), without the dot, never empty. Short ones (nearly all) are kept
/// inline, so making, cloning and comparing one does not allocate.
#[derive(Clone)]
pub struct Ext(Repr);

#[derive(Clone)]
enum Repr {
    Inline { len: u8, bytes: [u8; INLINE] },
    Heap(Box<str>),
}

/// Longest extension kept inline (bytes).
const INLINE: usize = 22;

impl Ext {
    /// The extension of the file named `name` ([`Ext::split`]).
    pub fn of_name(name: &str) -> Option<Ext> {
        Ext::split(name).1
    }

    /// The extension of the file at `path` ([`Ext::split`] of its name).
    pub fn of_path(path: &Path) -> Option<Ext> {
        Ext::of_name(&path.file_name()?.to_string_lossy())
    }

    /// `name` cut before the dot of its extension, and the extension: the text after the last dot. A name without
    /// a dot, with its only dot at the start (`.bashrc`) or with nothing after the last one has none.
    pub fn split(name: &str) -> (&str, Option<Ext>) {
        match ext_start(name) {
            Some(at) => (&name[..at - 1], Ext::folded(&name[at..])),
            None => (name, None),
        }
    }

    /// An extension as typed (`JPG`, `.jpg`): case-folded, a leading dot dropped; `None` when nothing is left.
    pub fn parse(text: &str) -> Option<Ext> {
        Ext::folded(text.strip_prefix('.').unwrap_or(text))
    }

    /// `text` case-folded the way a listing folds names (character by character); `None` for empty text.
    fn folded(text: &str) -> Option<Ext> {
        if text.is_empty() {
            return None;
        }
        if text.len() <= INLINE && text.is_ascii() {
            let mut bytes = [0u8; INLINE];
            for (b, c) in bytes.iter_mut().zip(text.bytes()) {
                *b = c.to_ascii_lowercase();
            }
            return Some(Ext(Repr::Inline { len: text.len() as u8, bytes }));
        }
        let lower: String = text.chars().flat_map(char::to_lowercase).collect();
        Some(Ext::from_lower(&lower))
    }

    /// `lower`, already case-folded and not empty.
    pub(super) fn from_lower(lower: &str) -> Ext {
        if lower.len() <= INLINE {
            let mut bytes = [0u8; INLINE];
            bytes[..lower.len()].copy_from_slice(lower.as_bytes());
            Ext(Repr::Inline { len: lower.len() as u8, bytes })
        } else {
            Ext(Repr::Heap(lower.into()))
        }
    }

    pub fn as_str(&self) -> &str {
        match &self.0 {
            // Always whole characters: copied from a `str`.
            Repr::Inline { len, bytes } => std::str::from_utf8(&bytes[..usize::from(*len)]).unwrap_or_default(),
            Repr::Heap(text) => text,
        }
    }
}

/// Where the extension of `name` starts (after its last dot), if it has one ([`Ext::split`]).
pub(super) fn ext_start(name: &str) -> Option<usize> {
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < name.len() => Some(dot + 1),
        _ => None,
    }
}

impl PartialEq for Ext {
    fn eq(&self, other: &Ext) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for Ext {}

impl PartialOrd for Ext {
    fn partial_cmp(&self, other: &Ext) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Ext {
    fn cmp(&self, other: &Ext) -> Ordering {
        self.as_str().cmp(other.as_str())
    }
}

/// As its text, so a map keyed by extensions is looked up by text ([`Borrow`]).
impl Hash for Ext {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

impl Borrow<str> for Ext {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Debug for Ext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Ext({:?})", self.as_str())
    }
}

/// Without the dot (`jpg`).
impl fmt::Display for Ext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The type of an item as the system names it and draws its icon: a folder, or a file by its extension.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FileType {
    Folder,
    File(Option<Ext>),
}

impl FileType {
    /// The type of an item of kind `kind` at `path`.
    pub fn of_path(kind: ItemKind, path: &Path) -> FileType {
        if kind.is_folder() { FileType::Folder } else { FileType::File(Ext::of_path(path)) }
    }

    /// The type of an item of kind `kind` named `name`.
    pub fn of_name(kind: ItemKind, name: &str) -> FileType {
        if kind.is_folder() { FileType::Folder } else { FileType::File(Ext::of_name(name)) }
    }
}
