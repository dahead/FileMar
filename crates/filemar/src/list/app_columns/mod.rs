//! The details view's columns whose facts only the app has: a search hit's folder and matching line, the media
//! facts read from the files' headers, a compare result's hashes and checksums, and where and when a trashed item
//! was deleted. Each reads the list's parts
//! back from the rows' facts ([`ListInfo::of_facts`]), so the rows and their port know nothing of them.

mod compared;
mod deleted;
mod folder;
mod found;
mod media;
mod origin;

pub(crate) use compared::{CHECKSUM, HASH};
pub(crate) use deleted::DELETED;
pub(crate) use folder::FOLDER;
pub(crate) use found::MATCH;
pub(crate) use media::{DIMENSIONS, DURATION};
pub(crate) use origin::ORIGIN;

use super::list_info::ListInfo;
use filemar_view::columns::{CellCx, SortCx};
use filemar_view::view_cx::ViewRead;

/// The list's parts behind a cell's facts.
fn cell_info<'c>(cx: &CellCx<'c>) -> Option<ListInfo<'c>> {
    ListInfo::of_facts(cx.facts)
}

/// The list and its parts behind an order's facts (`None` while a folder is read in the background).
fn sort_info<'s>(cx: &SortCx<'s>) -> Option<(&'s ViewRead<'s>, ListInfo<'s>)> {
    let (view, facts) = cx.list?;
    Some((view, ListInfo::of_facts(facts)?))
}
