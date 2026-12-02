//! Compact folder listing: all names live in one string arena (each name followed by its lowercase form), items
//! are small fixed-size structs and extensions are interned. No heap allocation per item.

mod changes;
mod extensions;
mod filter;
mod group;
mod ix;
mod natural;
mod shown;
mod sort;
pub use extensions::Extensions;
pub use ix::{ItemIx, ItemVec};
pub use shown::{Selection, row_of, shown_order};
mod items;

pub use changes::{Applied, Change, NameIndex, apply as apply_changes, name_hash};
pub use filter::{Age, Filter, Kind, MinSize, NamePatterns, QuickFilter, TextFilter, top_extensions};
pub use group::{GroupBy, GroupHead, GroupLabel, SIZE_GROUPS, group_tagged, size_group};
pub use items::{
    ATTR_ARCHIVE, ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_LINK, ATTR_PINNED, ATTR_READONLY, ATTR_REPARSE, ATTR_SYSTEM,
    FileItem, ItemMeta, Listing,
};
pub(crate) use items::{ATTR_OFFLINE, ATTR_RECALL_ON_DATA_ACCESS, ATTR_RECALL_ON_OPEN};
pub use sort::{
    FolderPlacement, SortKey, SortOrder, merge_sorted, natural_cmp, sort_indices, sort_indices_ranked, tag_rank,
};

mod datetime;
mod dir_reader;
mod stack;

pub use datetime::{
    DateFormat, DateSettings, DateStyle, PATTERN_EXAMPLE as DATE_PATTERN_EXAMPLE, current as date_format, day_start,
    local_day_start, now as unix_now, pattern_valid as date_pattern_valid, set_format as set_date_format,
};
pub use dir_reader::{DirReader, Volumes, meta_from_std, stat_std, subfolders_of, unix_secs};
pub use stack::{key as stack_key, leaders as stack_leaders};
