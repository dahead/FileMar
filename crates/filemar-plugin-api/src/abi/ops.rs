//! File operations (API 0.5): every kind filemar's engine runs, with conflict policies, progress, cancel, undo and
//! redo, and the items of the trash.
//!
//! An operation runs among filemar's file operations like the user's own, with its card, conflicts and undo. In
//! API 0.9 each operation is a function of its own (`op_copy`, `op_move`, … in [`super::FmHostApi`]) that takes a
//! struct with exactly what the operation needs and the options all of them share ([`FmOperationOptions`]). It is a
//! **job**: the function writes its number at once, [`super::EVENT_JOB_PROGRESS`] reports progress (when
//! subscribed), [`super::EVENT_JOB_ENDED`] always reports the end, and [`super::FmHostApi::job_cancel`] cancels
//! it. Undoable operations go on the undo stack of the window of [`FmOperationOptions::list`].
//!
//! | Function | Struct | Does |
//! |---|---|---|
//! | `op_copy`, `op_move` | [`FmTransfer`] | copies / moves items into a folder |
//! | `op_copy_as` | [`FmCopyAs`] | copies each item to a full path of its own |
//! | `op_rename` | [`FmRename`] | renames items, as one undo step |
//! | `op_trash`, `op_delete` | [`FmRemove`] | moves items to the trash / deletes them permanently |
//! | `op_compress` | [`FmCompress`] | writes items into a new archive |
//! | `op_extract` | [`FmExtract`] | extracts archives into a folder |
//! | `op_new_folder`, `op_new_file` | [`FmCreate`] | creates a folder / an empty file |
//! | `op_link`, `op_symlink` | [`FmLink`] | creates links to items in a folder |
//! | `op_restore` | [`FmRestore`] | restores items of the trash |
//! | `op_empty_trash` | – | empties the trash |
//! | `op_set_attributes` | [`FmSetAttributes`] | changes attributes and times |
//!
//! A plugin built for API 0.8 starts every kind with [`super::FmHostApi::file_operation`] and one
//! [`FmFileOperation`]: `EVENT_OPERATION_PROGRESS` and `EVENT_OPERATION` report it, `cancel_operation` cancels it.

use super::{FmListRef, FmStr, FmStrList};
use std::ffi::c_void;

/// [`FmFileOperation::kind`]: copy `sources` into the folder `target`. Undo deletes the copies.
pub const OP_COPY: u32 = 1;
/// Move `sources` into the folder `target`. Undo moves them back.
pub const OP_MOVE: u32 = 2;
/// Move `sources` (files and folders with everything in them) to the trash. Undo restores them.
pub const OP_TRASH: u32 = 3;
/// Delete `sources` (files and folders with everything in them) permanently. filemar asks the user first; not
/// undoable.
pub const OP_DELETE: u32 = 4;
/// Rename the one item in `sources` to the name `target` (a name, not a path). Undoable.
pub const OP_RENAME: u32 = 5;
/// Copy each `sources[i]` to the full path `targets[i]` (a new name, also in the same folder: a duplicate).
/// Undo deletes the copies.
pub const OP_COPY_AS: u32 = 6;
/// Rename each `sources[i]` to `targets[i]` (a name, or a full path in the same folder), in any folders, as one
/// undo step. Swaps (a → b, b → a) work.
pub const OP_RENAME_MANY: u32 = 7;
/// Write `sources` into the new archive `target` (a full path) in `format` at `level`. Undo deletes the archive.
pub const OP_COMPRESS: u32 = 8;
/// Extract the archives in `sources` (every format filemar reads, including 7z) into the folder `target`. Undo
/// deletes what was extracted.
pub const OP_EXTRACT: u32 = 9;
/// Create the folder `target` (a full path). `CONFLICT_KEEP_BOTH` makes the name unique; any other policy fails
/// when it exists. With [`OPF_SELECT`] the new folder is selected. Undo deletes it while it is empty.
pub const OP_NEW_FOLDER: u32 = 10;
/// Create the empty file `target` (a full path); like [`OP_NEW_FOLDER`].
pub const OP_NEW_FILE: u32 = 11;
/// Create links (shortcuts on Windows, symbolic links on Linux) to `sources` in the folder `target`, named like
/// the sources or by `targets` (names). Undo deletes them.
pub const OP_LINK: u32 = 12;
/// Create symbolic links to `sources` in the folder `target`; like [`OP_LINK`].
pub const OP_SYMLINK: u32 = 13;
/// Restore the trash items whose ids (`FmTrashItem::id`, from `get_trash`) are in `sources` to their original
/// places. Undo moves them to the trash again.
pub const OP_RESTORE: u32 = 14;
/// Empty the trash. filemar asks the user first; not undoable. `sources` must be empty.
pub const OP_EMPTY_TRASH: u32 = 15;
/// Change the attributes and times of `sources` ([`FmFileOperation::attributes`]). Undo restores what changed.
pub const OP_SET_ATTRIBUTES: u32 = 16;

/// [`FmFileOperation::conflict`]: ask the user about each item whose target exists (filemar's dialog).
pub const CONFLICT_ASK: u32 = 0;
/// Leave such items out.
pub const CONFLICT_SKIP: u32 = 1;
/// Replace the existing target.
pub const CONFLICT_REPLACE: u32 = 2;
/// Keep both: the new item gets a free name (`name (2).txt`).
pub const CONFLICT_KEEP_BOTH: u32 = 3;

/// [`FmFileOperation::flags`]: when the operation is done, select its results in [`FmFileOperation::list`] (when
/// that list shows the folder they are in).
pub const OPF_SELECT: u32 = 1 << 0;
/// All operation flags this API version knows.
pub const OPF_ALL: u32 = OPF_SELECT;

/// [`FmFileOperation::format`] of [`OP_COMPRESS`]: a ZIP archive.
pub const ARCHIVE_ZIP: u32 = 1;
/// An uncompressed tar archive (`level` is ignored).
pub const ARCHIVE_TAR: u32 = 2;
/// A gzip-compressed tar archive.
pub const ARCHIVE_TAR_GZ: u32 = 3;
/// An xz-compressed tar archive.
pub const ARCHIVE_TAR_XZ: u32 = 4;
/// A zstd-compressed tar archive. Level 0 stores; every other level is zstd's "fastest", the only other level
/// filemar's encoder implements.
pub const ARCHIVE_TAR_ZST: u32 = 5;

/// [`FmFileOperation::level`]: filemar's default level for the format.
pub const ARCHIVE_LEVEL_DEFAULT: u32 = u32::MAX;

/// [`FmAttributes::set`] / [`FmAttributes::clear`]: read-only (Linux: no write bits; clearing it gives the owner
/// write access back).
pub const ATTR_READONLY: u32 = 1 << 0;
/// Hidden (Windows; on Linux setting or clearing it fails the item: Linux hides names starting with a dot).
pub const ATTR_HIDDEN: u32 = 1 << 1;
/// All attribute flags this API version knows.
pub const ATTR_ALL: u32 = ATTR_READONLY | ATTR_HIDDEN;
/// [`FmAttributes`] times: keep the item's time.
pub const ATTR_TIME_KEEP: i64 = i64::MIN;

/// What [`OP_SET_ATTRIBUTES`] changes. A flag in both `set` and `clear` is invalid.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FmAttributes {
    /// `ATTR_*` flags to set.
    pub set: u32,
    /// `ATTR_*` flags to clear.
    pub clear: u32,
    /// Last write time, seconds since the Unix epoch; [`ATTR_TIME_KEEP`]: unchanged.
    pub modified: i64,
    /// Last access time; [`ATTR_TIME_KEEP`]: unchanged.
    pub accessed: i64,
    /// Creation time (Windows only; on Linux the item fails); [`ATTR_TIME_KEEP`]: unchanged.
    pub created: i64,
}

impl FmAttributes {
    /// Changes nothing.
    pub const KEEP: FmAttributes =
        FmAttributes { set: 0, clear: 0, modified: ATTR_TIME_KEEP, accessed: ATTR_TIME_KEEP, created: ATTR_TIME_KEEP };
}

/// A file operation of a plugin built for API 0.8; see the `OP_*` kinds for which fields each uses (the others
/// are ignored).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmFileOperation {
    pub size: usize,
    /// `OP_*`.
    pub kind: u32,
    /// Full paths of files and folders; trash ids for [`OP_RESTORE`].
    pub sources: FmStrList,
    /// The target folder, archive path, new path or new name; see the kind.
    pub target: FmStr,
    /// Per source: its full target path ([`OP_COPY_AS`]), its new name or path ([`OP_RENAME_MANY`]) or the link's
    /// name ([`OP_LINK`], [`OP_SYMLINK`]; empty list: the sources' names). As many as `sources`.
    pub targets: FmStrList,
    /// `CONFLICT_*` for items whose target exists.
    pub conflict: u32,
    /// `OPF_*` flags.
    pub flags: u32,
    /// The window whose undo stack (and redo) the operation goes to, and the list [`OPF_SELECT`] selects in.
    pub list: FmListRef,
    /// [`OP_COMPRESS`]: `ARCHIVE_*`.
    pub format: u32,
    /// [`OP_COMPRESS`]: 0 (store) to 9 (smallest), or [`ARCHIVE_LEVEL_DEFAULT`].
    pub level: u32,
    /// [`OP_SET_ATTRIBUTES`]: what changes.
    pub attributes: FmAttributes,
}

/// What every file operation of API 0.9 takes besides its own struct.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmOperationOptions {
    pub size: usize,
    /// `CONFLICT_*` for items whose target exists.
    pub conflict: u32,
    /// `OPF_*` flags.
    pub flags: u32,
    /// The window whose undo stack (and redo) the operation goes to, and the list [`OPF_SELECT`] selects in.
    pub list: FmListRef,
}

/// `op_copy`: copies `sources` into `folder` (undo deletes the copies). `op_move`: moves them there (undo moves
/// them back).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmTransfer {
    pub size: usize,
    /// Full paths of files and folders; at least one.
    pub sources: FmStrList,
    /// Full path of the target folder.
    pub folder: FmStr,
}

/// `op_copy_as`: copies each `sources[i]` to `targets[i]` (a new name, also in the same folder: a duplicate). Undo
/// deletes the copies.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCopyAs {
    pub size: usize,
    pub sources: FmStrList,
    /// The full path of each copy; as many as `sources`.
    pub targets: FmStrList,
}

/// `op_rename`: renames each `sources[i]` to `names[i]`, in any folders, as one undo step. Swaps (a → b, b → a)
/// work.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmRename {
    pub size: usize,
    pub sources: FmStrList,
    /// The new name of each item (a name, or a full path in the same folder); as many as `sources`.
    pub names: FmStrList,
}

/// `op_trash`: moves `sources` (files and folders with everything in them) to the trash; undo restores them.
/// `op_delete`: deletes them permanently – filemar asks the user first; not undoable.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmRemove {
    pub size: usize,
    pub sources: FmStrList,
}

/// `op_compress`: writes `sources` into the new archive `archive`. Undo deletes the archive.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCompress {
    pub size: usize,
    pub sources: FmStrList,
    /// Full path of the archive.
    pub archive: FmStr,
    /// `ARCHIVE_*`.
    pub format: u32,
    /// 0 (store) to 9 (smallest), or [`ARCHIVE_LEVEL_DEFAULT`].
    pub level: u32,
}

/// `op_extract`: extracts `archives` (every format filemar reads, including 7z) into `folder`. Undo deletes what
/// was extracted.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmExtract {
    pub size: usize,
    pub archives: FmStrList,
    pub folder: FmStr,
}

/// `op_new_folder`: creates the folder `path`. `op_new_file`: creates the empty file `path`.
/// [`CONFLICT_KEEP_BOTH`] makes the name unique; any other policy fails when it exists. With [`OPF_SELECT`] the
/// new item is selected. Undo deletes it while it is empty.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCreate {
    pub size: usize,
    /// Full path of the new item.
    pub path: FmStr,
}

/// `op_link`: creates links (shortcuts on Windows, symbolic links on Linux) to `sources` in `folder`.
/// `op_symlink`: creates symbolic links. Undo deletes them.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmLink {
    pub size: usize,
    pub sources: FmStrList,
    pub folder: FmStr,
    /// The name of each link; empty: the sources' names, else as many as `sources`.
    pub names: FmStrList,
}

/// `op_restore`: restores items of the trash to their original places. Undo moves them to the trash again.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmRestore {
    pub size: usize,
    /// The ids of the items ([`FmTrashItem::id`], from `get_trash`).
    pub items: FmStrList,
}

/// `op_set_attributes`: changes the attributes and times of `sources`. Undo restores what changed.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSetAttributes {
    pub size: usize,
    pub sources: FmStrList,
    pub attributes: FmAttributes,
}

/// An item in the trash.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmTrashItem {
    pub size: usize,
    /// Opaque id for [`OP_RESTORE`]: the platform's id of the item, also when it is not valid UTF-8 (then in an
    /// escaped form filemar decodes again).
    pub id: FmStr,
    /// Full path the item was deleted from.
    pub original_path: FmStr,
    /// When it was deleted, seconds since the Unix epoch; 0: unknown.
    pub deleted: i64,
    /// Size in bytes (0 for folders); `size` before API 0.6.
    pub bytes: u64,
    /// 1 for a folder.
    pub directory: u32,
}

/// Receives the trash's items; everything is borrowed for the call.
pub type FmTrashSink = unsafe extern "C" fn(user: *mut c_void, items: *const FmTrashItem, count: usize);
