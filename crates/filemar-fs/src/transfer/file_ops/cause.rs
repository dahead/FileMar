//! Why one item of an operation failed: one variant per cause, so the UI can tell them apart, worded by `Display`
//! where the error is shown.

use crate::server::ConnectError;
use filemar_i18n::{t, tf};
use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

/// An error the system reported, shared so the outcomes holding it can be cloned. Two are equal when they are the
/// same report.
#[derive(Clone, Debug)]
pub struct IoFailure(Arc<io::Error>);

impl IoFailure {
    pub fn kind(&self) -> io::ErrorKind {
        self.0.kind()
    }

    /// The error as the system reported it.
    pub fn error(&self) -> &io::Error {
        &self.0
    }
}

impl From<io::Error> for IoFailure {
    fn from(e: io::Error) -> Self {
        IoFailure(Arc::new(e))
    }
}

impl PartialEq for IoFailure {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for IoFailure {}

impl fmt::Display for IoFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for IoFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&*self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpCause {
    /// The system refused or failed.
    Io(IoFailure),
    /// What another program or library reported, in its own words (the system trash, a sync program).
    Reported(String),
    NotFound,
    AlreadyExists,
    /// The item at this path is in the way and has to be moved away first.
    Collision(PathBuf),
    NoParentFolder,
    NotRegularFile,
    /// A drive or share root cannot be copied or moved.
    CannotCopyRoot,
    /// A folder cannot be copied or moved into itself.
    IntoItself,
    SameItem,
    /// A file and a folder of the same name meet.
    FileFolderClash,
    TargetFolderNotFound,
    /// A link the file system cannot copy (a symbolic link or junction) was left out.
    LinkSkipped,
    /// A link to a folder is not copied to or from a server.
    FolderLinkSkipped,
    /// A pipe, socket or device was left out.
    SpecialFile,
    NoTrashOnServer,
    /// The item's server could not be connected.
    Connect(ConnectError),
    /// A server path where servers cannot be reached.
    NotOnThisComputer,
    /// The item is still there after it was moved to the trash.
    StillExists,
    /// Copied, but the source could not be removed.
    SourceKept(IoFailure),
    /// A move by copying stopped partway (an item failed, or it was cancelled): the source is whole, and what was
    /// copied so far stays at the target.
    PartlyCopied,
    /// Replacing failed after the old file was gone: the new content stays under the temporary name `temp`.
    TempKept {
        error: IoFailure,
        temp: PathBuf,
    },
    /// A rename failed and so did the way back: the item stays under the temporary name `temp`.
    LeftAs {
        error: IoFailure,
        temp: OsString,
        back: IoFailure,
    },
    /// Undo: another item has the original name.
    OriginalNameTaken,
    /// Restoring from the trash: another item is at the original place.
    OriginalPlaceTaken,
    /// Restoring from the trash: nothing says where the item was.
    OriginalPlaceUnknown,
    NotFoundInTrash,
    NotInTrash,
    /// A file is no longer as it was compared.
    ChangedSince,
    /// The duplicate is no longer a name of the kept file.
    NoLongerLinked,
    /// A hard link cannot reach the kept file on another drive.
    LinkAcrossDrives,
    /// An archive entry exists already or would land outside the target folder.
    NotExtracted,
    /// A pipe, socket or device is not stored in an archive.
    NotStored,
    /// A file shrank while it was stored; the rest is filled with zeros.
    StoredIncomplete(IoFailure),
    CannotStart(IoFailure),
    Crashed,
}

impl std::error::Error for OpCause {}

impl From<io::Error> for OpCause {
    fn from(e: io::Error) -> Self {
        OpCause::Io(e.into())
    }
}

impl From<ConnectError> for OpCause {
    fn from(e: ConnectError) -> Self {
        OpCause::Connect(e)
    }
}

impl From<IoFailure> for OpCause {
    fn from(e: IoFailure) -> Self {
        OpCause::Io(e)
    }
}

impl fmt::Display for OpCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            OpCause::Io(e) => return e.fmt(f),
            OpCause::Reported(text) => text,
            OpCause::NotFound => t("common.not_found"),
            OpCause::AlreadyExists => t("common.already_exists"),
            OpCause::Collision(path) => return f.write_str(&tf!("platform.already_exists_move_away", path.display())),
            OpCause::NoParentFolder => t("common.no_parent_folder"),
            OpCause::NotRegularFile => t("common.not_regular_file"),
            OpCause::CannotCopyRoot => t("ops.cannot_copy_move_root"),
            OpCause::IntoItself => t("ops.cannot_copy_move_folder"),
            OpCause::SameItem => t("ops.source_target_same_item"),
            OpCause::FileFolderClash => t("ops.file_folder_have_same"),
            OpCause::TargetFolderNotFound => t("ops.target_folder_not_found"),
            OpCause::LinkSkipped => t("ops.link_symlink_junction_skipped"),
            OpCause::FolderLinkSkipped => t("remote.folder_link_skipped"),
            OpCause::SpecialFile => t("ops.special_file_pipe_socket"),
            OpCause::NoTrashOnServer => t("remote.no_trash"),
            OpCause::Connect(e) => return e.fmt(f),
            OpCause::NotOnThisComputer => t("common.not_on_this_computer"),
            OpCause::StillExists => t("ops.still_exists_after_moving"),
            OpCause::SourceKept(e) => return f.write_str(&tf!("ops.copied_but_source_not", e)),
            OpCause::PartlyCopied => t("ops.partly_copied_move"),
            OpCause::TempKept { error, temp } => return write!(f, "{error} ({})", temp.display()),
            OpCause::LeftAs { error, temp, back } => {
                return f.write_str(&tf!("rename.left_as", error, temp.to_string_lossy(), back));
            }
            OpCause::OriginalNameTaken => t("ops.original_name_taken"),
            OpCause::OriginalPlaceTaken => t("platform.original_location_taken"),
            OpCause::OriginalPlaceUnknown => t("platform.original_location_unknown"),
            OpCause::NotFoundInTrash => t("platform.not_found_trash"),
            OpCause::NotInTrash => t("ops.not_trash"),
            OpCause::ChangedSince => t("compare.changed_since"),
            OpCause::NoLongerLinked => t("compare.no_longer_linked"),
            OpCause::LinkAcrossDrives => t("compare.link_other_drive"),
            OpCause::NotExtracted => t("archive.not_extracted_exists_would"),
            OpCause::NotStored => t("archive.not_file_folder_not"),
            OpCause::StoredIncomplete(e) => return f.write_str(&tf!("archive.stored_incomplete_rest_filled", e)),
            OpCause::CannotStart(e) => return f.write_str(&tf!("ops.cannot_start_operation", e)),
            OpCause::Crashed => t("ops.operation_crashed"),
        };
        f.write_str(text)
    }
}
