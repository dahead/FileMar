//! Compact folder listing: all names live in one string arena (each name followed by its lowercase form), items
//! are small fixed-size structs and extensions ([`Ext`]) are interned. No heap allocation per item.

mod attrs;
mod changes;
mod date_kind;
mod ext_list;
mod extensions;
mod file_type;
mod filter;
mod group;
mod group_ranges;
mod ix;
mod natural;
mod random;
mod row;
mod shown;
mod sort;
mod sort_value;
pub use ext_list::ExtList;
pub use extensions::{ExtId, ExtTable, Extensions};
pub use file_type::{Ext, FileType};
pub use ix::{ItemIx, ItemVec};
pub use row::{Row, Rows};
pub use shown::{
    DuplicateEntries, Hidden, SelectGesture, SelectMode, Selection, Visibility, nearest_first, row_of, shown_order,
};
mod items;
mod unix;

pub use attrs::{Attr, Attrs, CloudState, FileSystemError, ItemKind};
pub use changes::{Applied, Change, NameIndex, apply as apply_changes, name_hash};
pub use date_kind::{DateKind, PerDate};
pub use filter::{Age, ExtCount, Filter, Kind, MinSize, NamePatterns, QuickFilter, top_extensions};
pub use group::{DuplicateGroup, GroupBy, GroupHead, GroupLabel, GroupMarks, collapse, group_tagged};
pub use group_ranges::{DateGroup, SizeGroup};
pub use items::{FileItem, HardLinkId, ItemMeta, Listing};
pub use sort::{FolderPlacement, SortDirection, merge_sorted, natural_cmp, ranks, sort_indices};
pub use sort_value::SortValue;
pub use unix::{Owner, Right, UnixMode, Who};

mod around;
mod datetime;
mod dir_reader;
mod stack;

pub use around::{FolderMarker, LinkLeads, LinkTargets, next_folder_beside};
pub use datetime::{
    DateFormat, DatePattern, DateSettings, DateStyle, DateStyleKind, PATTERN_EXAMPLE as DATE_PATTERN_EXAMPLE,
    day_start, local_day_start,
};
pub use dir_reader::{DirReader, Volumes, meta_from_std, stat_std, subfolders_of};
pub use stack::{Stack, key as stack_key, stacks};
