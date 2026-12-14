//! The state of "Group by": what the list groups by, the groups of the shown order with their first rows, the
//! groups the user collapsed, and the extensions' type groups.

use crate::app::views::registry;
use crate::icons::Icons;
use crate::list::Effects;
use chrono::NaiveDate;
use filemar_core::settings::ModeId;
use filemar_fs::listing::{
    self, ExtId, ExtTable, FileType, FolderPlacement, GroupBy, GroupHead, GroupLabel, GroupMarks, ItemIx, Listing,
};
use filemar_view::core::IndexStamp;
use filemar_view::layout::{GroupIx, GroupStarts};
use filemar_view::registry::GroupUse;

pub(in crate::list) struct Grouping {
    /// "Group by" of the folder's look.
    by: GroupBy,
    /// The groups of the shown order (empty: not grouped).
    heads: Vec<GroupHead>,
    /// Where each group starts, for the layout (none: not grouped).
    starts: GroupStarts,
    /// The groups the user collapsed.
    collapsed: Collapsed,
    /// Grouped by type: the group of each extension id and what it was made from.
    types: TypeGroups,
    /// The shown order was grouped when it was built (follows view changes).
    grouped: bool,
}

/// The collapsed groups of one grouping. They last as long as the folder is shown: another folder starts with
/// every group open.
#[derive(Default)]
struct Collapsed {
    groups: Vec<CollapsedGroup>,
    /// The items the groups were collected for (`None`: none yet).
    stamp: Option<IndexStamp>,
}

/// A collapsed group: the label that tells it apart, and its items that were selected when it was collapsed. Only
/// shown items are selected, so they leave the selection while the group is collapsed and return when it opens.
struct CollapsedGroup {
    label: GroupLabel,
    selected: Vec<ItemIx>,
}

impl Collapsed {
    fn contains(&self, label: GroupLabel) -> bool {
        self.groups.iter().any(|g| g.label == label)
    }

    /// Collapses the group labelled `label`, whose selected items are `selected`, or opens it again: then its
    /// items selected when it was collapsed are returned.
    fn toggle(&mut self, label: GroupLabel, selected: Vec<ItemIx>) -> Option<Vec<ItemIx>> {
        match self.groups.iter().position(|g| g.label == label) {
            Some(at) => Some(self.groups.swap_remove(at).selected),
            None => {
                self.groups.push(CollapsedGroup { label, selected });
                None
            }
        }
    }

    fn clear(&mut self) {
        self.groups.clear();
    }

    /// The groups are those of the items of `stamp` from now on: another folder load forgets the collapsed ones;
    /// a refresh that numbered the items anew forgets the type groups, whose labels are extension ids, and the
    /// selected items of the others.
    fn follow(&mut self, stamp: IndexStamp) {
        match self.stamp {
            Some(old) if old == stamp => {}
            Some(old) if old.load == stamp.load => {
                self.groups.retain(|g| !matches!(g.label, GroupLabel::Extension(_)));
                self.groups.iter_mut().for_each(|g| g.selected.clear());
            }
            _ => self.groups.clear(),
        }
        self.stamp = Some(stamp);
    }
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
        Grouping {
            by,
            heads: Vec::new(),
            starts: GroupStarts::none(),
            collapsed: Collapsed::default(),
            types: TypeGroups::default(),
            grouped: false,
        }
    }

    pub(in crate::list) fn by(&self) -> GroupBy {
        self.by
    }

    /// What the window's bars read of it.
    pub(in crate::list) fn stamp(&self, h: &mut impl std::hash::Hasher) {
        std::hash::Hash::hash(&self.by, h);
    }

    /// Sets "Group by"; the shown order is grouped again by the caller. Other groups start open.
    pub(in crate::list) fn set_by(&mut self, by: GroupBy) {
        if by != self.by {
            self.collapsed.clear();
        }
        self.by = by;
    }

    /// Collapses group `group` of the shown order, whose selected items are `selected`, or opens it again: then
    /// the items that were selected when it was collapsed are returned, to be selected once they are shown. The
    /// items are those of `stamp`: selected items remembered for others are forgotten first, so the indices
    /// returned mean the items shown now. The shown order is built again by the caller.
    pub(in crate::list) fn toggle_collapsed(
        &mut self,
        group: GroupIx,
        selected: Vec<ItemIx>,
        stamp: IndexStamp,
    ) -> Option<Vec<ItemIx>> {
        let label = self.heads.get(group.as_usize())?.label;
        self.collapsed.follow(stamp);
        self.collapsed.toggle(label, selected)
    }

    /// Groups are made for the views that show them ([`GroupUse::Shows`]), each in its own layout.
    fn wants(&self, mode: ModeId) -> bool {
        self.by != GroupBy::None && registry().group_use(mode) == GroupUse::Shows
    }

    /// The view changed to or from a classic one since the shown order was built: it has to be built again.
    pub(in crate::list) fn follow_mode(&self, mode: ModeId) -> Effects {
        Effects::when(self.grouped != self.wants(mode), Effects::REBUILD)
    }

    /// Before grouping a freshly built shown order: drops the old groups and answers whether to group it (then
    /// [`Self::group`] follows).
    pub(in crate::list) fn start(&mut self, mode: ModeId) -> bool {
        self.heads.clear();
        self.grouped = self.wants(mode);
        if !self.grouped {
            self.starts = GroupStarts::none();
        }
        self.grouped
    }

    /// Groups the shown order `view` of `listing` (whose index stamp is `stamp`), takes the items of the collapsed
    /// groups out of it and keeps the groups' first rows; `marks` are the items' tags or duplicate groups when
    /// grouping by them.
    pub(in crate::list) fn group(
        &mut self,
        listing: &Listing,
        view: &mut Vec<ItemIx>,
        folders: FolderPlacement,
        today: NaiveDate,
        marks: GroupMarks<'_>,
        stamp: IndexStamp,
    ) {
        // Groups by type of another folder do not fit: each extension stays a group until the next paint.
        let types = self.types.made_for(stamp).then_some(&self.types.ranks);
        self.heads = listing::group_tagged(listing, view, self.by, folders, today, marks, types);
        self.collapsed.follow(stamp);
        let collapsed = &self.collapsed;
        listing::collapse(view, &mut self.heads, |label| collapsed.contains(label));
        self.starts = GroupStarts::new(self.heads.iter().map(|g| g.first_row));
    }

    /// Where each group starts, for the layout (none: not grouped).
    pub(in crate::list) fn starts(&self) -> GroupStarts {
        self.starts.clone()
    }

    /// Where each group starts, as the views that lay out their own items read it (none: not grouped).
    pub(in crate::list) fn starts_ref(&self) -> &GroupStarts {
        &self.starts
    }

    /// The groups' heads, in display order, as the rows component paints them.
    pub(in crate::list) fn heads(&self) -> &[GroupHead] {
        &self.heads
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
