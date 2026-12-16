//! What a column the view reads itself shows: a folder's items in the list's order and grouped as the list groups,
//! with the tags the tag index knows for them ([`SideListing`]), made by the list's rules ([`ListingRules`]), or why there are none ([`SideState`], [`ReadFailure`]); [`read_side`] reads one.

use super::SideGrouping;
use chrono::NaiveDate;
use filemar_core::settings::SortOrder;
use filemar_core::tags::ItemTags;
use filemar_fs::control::Control;
use filemar_fs::listing::{self, DirReader, FolderPlacement, GroupHead, GroupMarks, Hidden, ItemIx, Listing};
use filemar_fs::path::{LocalPath, PathCase};
use filemar_view::columns::{ColumnRegistry, SortCx, order};
use std::ffi::OsStr;
use std::io;
use std::sync::Arc;

/// What a [`SideListing`] is made by: the list's sort order, where its folders go, whether hidden items show and
/// what the items are grouped by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ListingRules {
    pub(crate) sort: SortOrder,
    pub(crate) folders: FolderPlacement,
    pub(crate) hidden: Hidden,
    pub(crate) groups: SideGrouping,
}

/// A folder's items as a side column shows them: sorted and grouped, the hidden ones left out unless they show.
pub(crate) struct SideListing {
    listing: Listing,
    shown: Vec<ItemIx>,
    /// The groups of `shown` (none: not grouped).
    heads: Vec<GroupHead>,
    /// The tagged items, by item.
    tags: Vec<(ItemIx, ItemTags)>,
}

impl SideListing {
    /// The items of `listing` by `rules`, sorted with the columns of `columns`, then grouped (date groups as seen
    /// on `today`).
    pub(crate) fn new(
        listing: Listing,
        rules: ListingRules,
        columns: &ColumnRegistry,
        today: NaiveDate,
    ) -> SideListing {
        let mut shown: Vec<ItemIx> =
            listing.ixs().filter(|&i| rules.hidden.shows(listing.item(i).is_hidden())).collect();
        order::sort(columns, &SortCx { listing: &listing, list: None }, &mut shown, rules.sort, rules.folders);
        let (by, marks) = (rules.groups.by(), GroupMarks::None);
        let heads = listing::group_tagged(&listing, &mut shown, by, rules.folders, today, marks, None);
        SideListing { listing, shown, heads, tags: Vec::new() }
    }

    /// Takes the tags of the items of `dir` from `tagged` (the tag index's items below `dir`), with paths compared
    /// as `case` says.
    fn take_tags(&mut self, dir: &LocalPath, tagged: Vec<(LocalPath, ItemTags)>, case: PathCase) {
        let inside = |path: &LocalPath| path.folder().is_some_and(|folder| folder.same(dir, case));
        self.tags = tagged
            .into_iter()
            .filter(|(path, _)| inside(path))
            .filter_map(|(path, tags)| Some((self.listing.find(path.file_name()?)?, tags)))
            .collect();
        self.tags.sort_unstable_by_key(|(item, _)| *item);
    }

    /// The tags of `item` (`None`: it has none).
    pub(crate) fn tags_of(&self, item: ItemIx) -> Option<&ItemTags> {
        let at = self.tags.binary_search_by_key(&item, |(i, _)| *i).ok()?;
        Some(&self.tags[at].1)
    }

    /// The groups of the shown items, in order (none: not grouped).
    pub(crate) fn heads(&self) -> &[GroupHead] {
        &self.heads
    }

    pub(crate) fn listing(&self) -> &Listing {
        &self.listing
    }

    /// The shown items in order.
    pub(crate) fn shown(&self) -> &[ItemIx] {
        &self.shown
    }

    /// The item named `name`, if it is shown.
    pub(crate) fn find(&self, name: &OsStr) -> Option<ItemIx> {
        self.listing.find(name).filter(|item| self.shown.contains(item))
    }
}

/// Why a folder's column shows no items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadFailure {
    /// The user may not read the folder.
    Denied,
    /// The folder is gone.
    NotFound,
    /// Anything else the system reports, or a reading that could not start.
    Other,
}

impl ReadFailure {
    /// The line the column shows instead of items, a message id.
    pub(crate) fn message(self) -> &'static str {
        match self {
            ReadFailure::Denied => filemar_i18n::tr_mark!("columns.no_access"),
            ReadFailure::NotFound => filemar_i18n::tr_mark!("columns.not_found"),
            ReadFailure::Other => filemar_i18n::tr_mark!("columns.unreadable"),
        }
    }
}

impl From<&io::Error> for ReadFailure {
    fn from(error: &io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::PermissionDenied => ReadFailure::Denied,
            io::ErrorKind::NotFound => ReadFailure::NotFound,
            _ => ReadFailure::Other,
        }
    }
}

/// What a side column has of its folder.
pub(crate) enum SideState {
    /// Its first reading runs.
    Loading,
    Ready(Arc<SideListing>),
    Failed(ReadFailure),
}

/// Reads the folder `dir` into a [`SideListing`] by `rules`, with the tags `tagged_under` knows for the items below
/// a folder (blocking); stops early once `control` is cancelled (the reader's error then), so a slow folder the user
/// left is not read to its end.
pub(crate) fn read_side(
    dir: &LocalPath,
    reader: &dyn DirReader,
    tagged_under: impl FnOnce(LocalPath) -> Vec<(LocalPath, ItemTags)>,
    control: &Control,
    rules: ListingRules,
    columns: &ColumnRegistry,
    case: PathCase,
) -> io::Result<SideListing> {
    let mut listing = Listing::default();
    reader.read_dir_until(
        dir,
        &mut |name, meta| {
            listing.push_os(name, meta);
        },
        control,
    )?;
    let mut side = SideListing::new(listing, rules, columns, chrono::Local::now().date_naive());
    side.take_tags(dir, tagged_under(dir.clone()), case);
    Ok(side)
}
