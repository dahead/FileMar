//! What the rows' cells and group heads show beyond the views' facts ([`RowFacts`], a port): the search columns,
//! media facts, the compare view's hashes and checksums, tag names and the group heads' texts. The list implements
//! it (`ListInfo`).

use super::super::core::ListCore;
use super::super::view_host::ItemIcons;
use filemar_core::tags::TagMask;
use filemar_fs::listing::{GroupLabel, ItemIx};
use filemar_fs::usage::MediaInfo;

/// The facts of the rows' cells, read-only; `core` is the core of the same list.
pub trait RowFacts {
    /// Text of the "Folder" column of item `i`: a search hit's folder below the searched one, the original location
    /// in the trash, the real folder in tag and compare views.
    fn result_folder(&self, core: &ListCore, i: ItemIx, out: &mut String);

    /// Text of the "Match" column of item `i` (full-text search).
    fn result_match(&self, i: ItemIx) -> &str;

    /// What the header of item `i` said, once it is read (dimensions, duration).
    fn media(&self, i: ItemIx) -> Option<&MediaInfo>;

    /// The Hash column of item `i`: the start of its BLAKE3 hash (the group head names it whole).
    fn compared_hash(&self, core: &ListCore, i: ItemIx, out: &mut String);

    /// The Checksum column of item `i`.
    fn compared_checksum(&self, i: ItemIx, out: &mut String);

    /// Writes the names of the tags in `mask`, in tag list order, into `out` ("Red, Work").
    fn tag_names_into(&self, mask: TagMask, out: &mut String);

    /// Writes the text of a group head into `out`: its fixed name, a tag's name, a duplicate group's title or an
    /// extension's type.
    fn group_label(&self, core: &ListCore, label: GroupLabel, icons: &mut dyn ItemIcons, out: &mut String);
}
