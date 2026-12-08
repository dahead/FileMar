//! What reaches the annotations from outside the list's own code: what a read tells about its items before their
//! listing ([`ReadNote`]), and the results of the annotation workers ([`AnnotationMsg`]).

use crate::compared::{Checksum, SharedResult, Shown};
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_fs::path::LocalPath;
use filemar_fs::usage::MediaInfo;
use filemar_platform::{ThisPcDrive, TrashEntry};
use filemar_view::core::IndexStamp;
use std::sync::Arc;

/// What a read tells the annotations about its items, sent before the listing (a re-read holds it until then).
pub(crate) enum ReadNote {
    /// The items of the trash, by item index.
    Trash(ItemVec<TrashEntry>),
    /// This PC's drives, by item index.
    Drives(ItemVec<ThisPcDrive>),
    /// The real paths of a tag view's or compare view's items, by item index.
    RealPaths(ItemVec<LocalPath>),
    /// The result a compare view shows and the result as it stands now, whose files are the items.
    Compared(SharedResult, Arc<Shown>),
}

/// Results of the workers for the annotations alone.
pub(in crate::list) enum AnnotationMsg {
    /// Media facts of items (what the indices mean, (item, facts)).
    Media(IndexStamp, Vec<(ItemIx, MediaInfo)>),
    /// A checksum of file `.1` from the compare view's checksum computation `.0`.
    Checksum(super::compared::RunId, filemar_fs::compare::FileIx, Checksum),
}
