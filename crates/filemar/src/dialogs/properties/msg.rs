//! The messages the properties dialog's workers send to it.

use super::hash::HashRun;
use super::mode::ModeError;
use filemar_core::tags::ItemTags;
use filemar_fs::listing::{ItemMeta, UnixMode};
use filemar_fs::usage::FolderSize;
use filemar_platform::{DiskSpace, FileDetails};
use std::path::PathBuf;

pub(super) enum Msg {
    Meta(Vec<Option<ItemMeta>>),
    /// Running or final totals of the selected folders' contents (summary page).
    Total(FolderSize, bool),
    /// Capacity and free space of the selected drives together (summary page of drives).
    TotalSpace(DiskSpace),
    /// News for the page with this generation (older pages' news is dropped).
    Page(u64, PageMsg),
}

pub(super) enum PageMsg {
    /// Running or final size of the shown folder's contents.
    Contents(FolderSize, bool),
    /// Bytes hashed so far by a hash run of the page.
    HashProgress {
        run: HashRun,
        read: u64,
    },
    /// The result of a hash run: the digest, or why there is none (a cancel carries `Cancelled`).
    Hash {
        run: HashRun,
        result: std::io::Result<filemar_fs::usage::Digest>,
    },
    /// Owner, permissions, version and signature.
    Details(FileDetails),
    /// Where a symbolic link or junction points.
    LinkTarget(PathBuf),
    TypeName(String),
    /// Capacity and free space of a drive.
    Space(DiskSpace),
    /// The permission bits were changed (new bits) or could not be.
    Mode(Result<UnixMode, ModeError>),
    /// The item's tags (it carries some).
    Tags(ItemTags),
}
