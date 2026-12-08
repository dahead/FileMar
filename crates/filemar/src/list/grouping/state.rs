//! The state of "Group by": what the list groups by, the groups of the shown order with their first rows, and the
//! extensions' type groups; painting the group headers (Explorer: name and count, a line to the right).

use crate::icons::Icons;
use crate::list::Effects;
use chrono::NaiveDate;
use filemar_core::settings::ModeId;
use filemar_fs::listing::{
    self, ExtId, ExtTable, FileType, FolderPlacement, GroupBy, GroupHead, GroupMarks, ItemIx, Listing, Row,
};
use filemar_view::core::IndexStamp;
use std::sync::Arc;

pub(in crate::list) struct Grouping {
    /// "Group by" of the folder's look.
    by: GroupBy,
    /// The groups of the shown order (empty: not grouped).
    heads: Vec<GroupHead>,
    /// The first row of each group, for the layout (empty: not grouped).
    rows: Arc<[Row]>,
    /// Grouped by type: the group of each extension id and what it was made from.
    types: TypeGroups,
    /// The shown order was grouped when it was built (follows view changes).
    grouped: bool,
}

/// The type group of each extension of the shown folder.
#[derive(Default)]
struct TypeGroups {
    ranks: ExtTable<u32>,
    /// What the ranks were made from (`None`: nothing yet).
    key: Option<TypesKey>,
}

/// What the type groups of a folder's extensions are made from.
#[derive(Clone, Copy, PartialEq, Eq)]
struct TypesKey {
    /// What an item index means (extension ids are numbered in reading order).
    stamp: IndexStamp,
    /// How many extensions the folder has.
    extensions: usize,
    /// How many type names the icon cache had received.
    names_received: u64,
}

impl TypeGroups {
    /// Whether the ranks were made for the items of `stamp`.
    fn made_for(&self, stamp: IndexStamp) -> bool {
        self.key.is_some_and(|k| k.stamp == stamp)
    }
}

impl Grouping {
    pub(in crate::list) fn new(by: GroupBy) -> Self {
        Grouping { by, heads: Vec::new(), rows: Arc::from(Vec::new()), types: TypeGroups::default(), grouped: false }
    }

    pub(in crate::list) fn by(&self) -> GroupBy {
        self.by
    }

    /// What the window's bars read of it.
    pub(in crate::list) fn stamp(&self, h: &mut impl std::hash::Hasher) {
        std::hash::Hash::hash(&self.by, h);
    }

    /// Sets "Group by"; the shown order is grouped again by the caller.
    pub(in crate::list) fn set_by(&mut self, by: GroupBy) {
        self.by = by;
    }

    /// Only a view with columns (the details view) shows groups.
    fn wants(&self, mode: ModeId) -> bool {
        self.by != GroupBy::None && mode.classic().is_some_and(|c| c.shows_columns())
    }

    /// The view changed to or from details since the shown order was built: it has to be built again.
    pub(in crate::list) fn follow_mode(&self, mode: ModeId) -> Effects {
        Effects::when(self.grouped != self.wants(mode), Effects::REBUILD)
    }

    /// Before grouping a freshly built shown order: drops the old groups and answers whether to group it (then
    /// [`Self::group`] follows).
    pub(in crate::list) fn start(&mut self, mode: ModeId) -> bool {
        self.heads.clear();
        self.grouped = self.wants(mode);
        if !self.grouped {
            self.rows = Arc::from(Vec::new());
        }
        self.grouped
    }

    /// Groups the shown order `view` of `listing` (whose index stamp is `stamp`) and keeps the groups' first rows;
    /// `marks` are the items' tags or duplicate groups when grouping by them.
    pub(in crate::list) fn group(
        &mut self,
        listing: &Listing,
        view: &mut [ItemIx],
        folders: FolderPlacement,
        today: NaiveDate,
        marks: GroupMarks<'_>,
        stamp: IndexStamp,
    ) {
        // Groups by type of another folder do not fit: each extension stays a group until the next paint.
        let types = self.types.made_for(stamp).then_some(&self.types.ranks);
        self.heads = listing::group_tagged(listing, view, self.by, folders, today, marks, types);
        self.rows = self.heads.iter().map(|g| g.first_row).collect::<Vec<_>>().into();
    }

    /// The first rows of the groups, for the layout (empty: not grouped).
    pub(in crate::list) fn rows(&self) -> Arc<[Row]> {
        self.rows.clone()
    }

    /// The groups as the rows component paints them.
    pub(in crate::list) fn groups(&self) -> filemar_view::rows::Groups<'_> {
        filemar_view::rows::Groups { heads: &self.heads, starts: &self.rows }
    }

    /// Grouped by type, and the extensions (`stamp`, their count) or the type names known (`names_received`) changed
    /// since the last [`Self::sync_types`].
    pub(in crate::list) fn types_stale(&self, stamp: IndexStamp, extensions: usize, names_received: u64) -> bool {
        self.grouped
            && self.by == GroupBy::Type
            && self.types.key != Some(TypesKey { stamp, extensions, names_received })
    }

    /// Groups the extensions of `listing` by their type name (the details view's Type column: the system's name,
    /// else [`filemar_view::rows::type_fallback`]); asks to build the shown order again when its groups changed. Names
    /// still being looked up arrive later and change the stamp, so it is grouped again then.
    pub(in crate::list) fn sync_types(&mut self, listing: &Listing, stamp: IndexStamp, icons: &mut Icons) -> Effects {
        let exts = listing.extensions();
        let files = std::iter::once((None, None)).chain(exts.iter().map(|(id, ext)| (Some(id), Some(ext.clone()))));
        let mut names: Vec<(String, Option<ExtId>)> = files
            .map(|(id, ext)| {
                let ty = FileType::File(ext);
                let mut name = String::new();
                match icons.type_name(&ty) {
                    Some(known) => name.push_str(known),
                    None => filemar_view::rows::type_fallback(&ty, &mut name),
                }
                (name.to_lowercase(), id)
            })
            .collect();
        names.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let mut ranks = exts.table(0);
        let mut rank = 0;
        for (i, (name, id)) in names.iter().enumerate() {
            if i > 0 && *name != names[i - 1].0 {
                rank += 1;
            }
            ranks[*id] = rank;
        }
        // The shown order of a newly shown or read folder was grouped without them (see `group`): its extension ids
        // are numbered in reading order.
        let new_folder = !self.types.made_for(stamp);
        self.types.key = Some(TypesKey { stamp, extensions: exts.len(), names_received: icons.names_received() });
        if new_folder || ranks != self.types.ranks {
            self.types.ranks = ranks;
            return Effects::REBUILD;
        }
        Effects::NONE
    }
}
