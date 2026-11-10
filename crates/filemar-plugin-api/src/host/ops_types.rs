//! SDK types of API 0.5's file operations: every kind ([`FileOperation`]), how conflicts are solved, archive formats,
//! attributes, and the items of the trash.

use super::{ListRef, strs};
use crate::abi::{self, FmAttributes, FmFileOperation, FmStr, FmStrList};

/// A file operation run by filemar's engine; see [`crate::abi::FmFileOperation`] and the `OP_*` constants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileOperation<'a> {
    /// Copy `sources` into the folder `target`.
    Copy { sources: &'a [&'a str], target: &'a str },
    /// Move `sources` into the folder `target`.
    Move { sources: &'a [&'a str], target: &'a str },
    /// Copy each source to its full target path: `(source, target)` pairs.
    CopyAs { pairs: &'a [(&'a str, &'a str)] },
    /// Move `sources` to the trash.
    Trash { sources: &'a [&'a str] },
    /// Delete `sources` permanently (filemar asks the user first).
    Delete { sources: &'a [&'a str] },
    /// Rename one item to `name` (a name, not a path).
    Rename { source: &'a str, name: &'a str },
    /// Rename items in any folders as one undo step: `(source, new name or path)` pairs.
    RenameMany { pairs: &'a [(&'a str, &'a str)] },
    /// Write `sources` into the new archive `archive` (a full path); `level` 0–9, `None`: the format's default.
    Compress { sources: &'a [&'a str], archive: &'a str, format: ArchiveFormat, level: Option<u32> },
    /// Extract `archives` into the folder `target`.
    Extract { archives: &'a [&'a str], target: &'a str },
    /// Create the folder `path` (a full path).
    NewFolder { path: &'a str },
    /// Create the empty file `path` (a full path).
    NewFile { path: &'a str },
    /// Create links to `sources` in the folder `target` (`names`: the links' names, one per source; empty: the
    /// sources' names). Shell links where the platform has them, else symbolic links.
    Link { sources: &'a [&'a str], target: &'a str, names: &'a [&'a str] },
    /// Create symbolic links to `sources` in the folder `target`; as [`FileOperation::Link`].
    Symlink { sources: &'a [&'a str], target: &'a str, names: &'a [&'a str] },
    /// Restore trash items ([`crate::Host::trash`]) to their original places.
    Restore { items: &'a [TrashId] },
    /// Empty the trash (filemar asks the user first).
    EmptyTrash,
    /// Change attributes and times of `sources`.
    SetAttributes { sources: &'a [&'a str], attributes: Attributes },
}

/// What happens to an item whose target exists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Conflict {
    /// filemar asks the user.
    #[default]
    Ask = abi::CONFLICT_ASK,
    Skip = abi::CONFLICT_SKIP,
    Replace = abi::CONFLICT_REPLACE,
    /// The new item gets a free name.
    KeepBoth = abi::CONFLICT_KEEP_BOTH,
}

/// How a [`FileOperation`] runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OperationOptions<'a> {
    pub conflict: Conflict,
    /// Select the results in `list` when done.
    pub select: bool,
    /// The window whose undo stack the operation goes to, and the list `select` selects in.
    pub list: ListRef<'a>,
}

/// Formats [`FileOperation::Compress`] writes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum ArchiveFormat {
    #[default]
    Zip = abi::ARCHIVE_ZIP,
    /// Uncompressed (the level is ignored).
    Tar = abi::ARCHIVE_TAR,
    TarGz = abi::ARCHIVE_TAR_GZ,
    TarXz = abi::ARCHIVE_TAR_XZ,
    /// Level 0 stores; every other level is zstd's "fastest".
    TarZst = abi::ARCHIVE_TAR_ZST,
}

/// What [`FileOperation::SetAttributes`] changes; `None` leaves it as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attributes {
    pub readonly: Option<bool>,
    /// Windows only (on Linux the items fail).
    pub hidden: Option<bool>,
    /// Seconds since the Unix epoch.
    pub modified: Option<i64>,
    pub accessed: Option<i64>,
    /// Windows only.
    pub created: Option<i64>,
}

impl Attributes {
    pub(crate) fn raw(&self) -> FmAttributes {
        let flag = |on: Option<bool>, bit: u32, want: bool| if on == Some(want) { bit } else { 0 };
        let time = |t: Option<i64>| t.unwrap_or(abi::ATTR_TIME_KEEP);
        FmAttributes {
            set: flag(self.readonly, abi::ATTR_READONLY, true) | flag(self.hidden, abi::ATTR_HIDDEN, true),
            clear: flag(self.readonly, abi::ATTR_READONLY, false) | flag(self.hidden, abi::ATTR_HIDDEN, false),
            modified: time(self.modified),
            accessed: time(self.accessed),
            created: time(self.created),
        }
    }
}

/// The opaque id of a trash item ([`TrashItem::id`]), for [`FileOperation::Restore`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TrashId(pub String);

/// An item in the trash; see [`crate::abi::FmTrashItem`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrashItem {
    pub id: TrashId,
    /// Full path it was deleted from.
    pub original_path: String,
    /// Seconds since the Unix epoch; 0: unknown.
    pub deleted: i64,
    /// Bytes (0 for folders).
    pub size: u64,
    pub is_dir: bool,
}

impl FileOperation<'_> {
    /// Calls `f` with the raw operation; everything it points to lives for the call.
    pub(crate) fn with_raw<R>(&self, options: &OperationOptions<'_>, f: impl FnOnce(&FmFileOperation) -> R) -> R {
        let (mut format, mut level, mut attributes) = (0, abi::ARCHIVE_LEVEL_DEFAULT, abi::FmAttributes::KEEP);
        let (kind, sources, target, targets): (u32, Vec<&str>, &str, Vec<&str>) = match *self {
            FileOperation::Copy { sources, target } => (abi::OP_COPY, sources.to_vec(), target, Vec::new()),
            FileOperation::Move { sources, target } => (abi::OP_MOVE, sources.to_vec(), target, Vec::new()),
            FileOperation::CopyAs { pairs } => (abi::OP_COPY_AS, firsts(pairs), "", seconds(pairs)),
            FileOperation::Trash { sources } => (abi::OP_TRASH, sources.to_vec(), "", Vec::new()),
            FileOperation::Delete { sources } => (abi::OP_DELETE, sources.to_vec(), "", Vec::new()),
            FileOperation::Rename { source, name } => (abi::OP_RENAME, vec![source], name, Vec::new()),
            FileOperation::RenameMany { pairs } => (abi::OP_RENAME_MANY, firsts(pairs), "", seconds(pairs)),
            FileOperation::Compress { sources, archive, format: f, level: l } => {
                (format, level) = (f as u32, l.unwrap_or(abi::ARCHIVE_LEVEL_DEFAULT));
                (abi::OP_COMPRESS, sources.to_vec(), archive, Vec::new())
            }
            FileOperation::Extract { archives, target } => (abi::OP_EXTRACT, archives.to_vec(), target, Vec::new()),
            FileOperation::NewFolder { path } => (abi::OP_NEW_FOLDER, Vec::new(), path, Vec::new()),
            FileOperation::NewFile { path } => (abi::OP_NEW_FILE, Vec::new(), path, Vec::new()),
            FileOperation::Link { sources, target, names } => (abi::OP_LINK, sources.to_vec(), target, names.to_vec()),
            FileOperation::Symlink { sources, target, names } => {
                (abi::OP_SYMLINK, sources.to_vec(), target, names.to_vec())
            }
            FileOperation::Restore { items } => {
                (abi::OP_RESTORE, items.iter().map(|i| i.0.as_str()).collect(), "", Vec::new())
            }
            FileOperation::EmptyTrash => (abi::OP_EMPTY_TRASH, Vec::new(), "", Vec::new()),
            FileOperation::SetAttributes { sources, attributes: a } => {
                attributes = a.raw();
                (abi::OP_SET_ATTRIBUTES, sources.to_vec(), "", Vec::new())
            }
        };
        let (sources, targets) = (strs(&sources), strs(&targets));
        f(&FmFileOperation {
            size: size_of::<FmFileOperation>(),
            kind,
            sources: FmStrList::new(&sources),
            target: FmStr::new(target),
            targets: FmStrList::new(&targets),
            conflict: options.conflict as u32,
            flags: if options.select { abi::OPF_SELECT } else { 0 },
            list: options.list.raw(),
            format,
            level,
            attributes,
        })
    }
}

fn firsts<'a>(pairs: &[(&'a str, &'a str)]) -> Vec<&'a str> {
    pairs.iter().map(|p| p.0).collect()
}

fn seconds<'a>(pairs: &[(&'a str, &'a str)]) -> Vec<&'a str> {
    pairs.iter().map(|p| p.1).collect()
}
