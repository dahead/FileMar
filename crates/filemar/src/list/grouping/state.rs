//! The state of "Group by": what the list groups by, the groups of the shown order with their first rows, and the
//! extensions' type groups; painting the group headers (Explorer: name and count, a line to the right).

use crate::icons::Icons;
use crate::list::canvas::Frame;
use crate::list::core::IndexStamp;
use crate::list::geom::{Rect, v2};
use crate::list::layout::GROUP_HEAD;
use crate::list::text::{Align, Painter, Size};
use crate::theme::{Palette, metrics as m};
use chrono::NaiveDate;
use filemar_core::settings::ViewMode;
use filemar_fs::listing::{self, FolderPlacement, GroupBy, GroupHead, GroupLabel, ItemIx, ItemVec, Listing};
use std::fmt::Write as _;
use std::sync::Arc;

pub(in crate::list) struct Grouping {
    /// "Group by" of the folder's look.
    by: GroupBy,
    /// The groups of the shown order (empty: not grouped).
    heads: Vec<GroupHead>,
    /// The first row of each group, for the layout (empty: not grouped).
    rows: Arc<[u32]>,
    /// Grouped by type: the group of each extension id and what it was made from.
    types: TypeGroups,
    /// The shown order was grouped when it was built (follows view changes).
    grouped: bool,
}

/// The type group of each extension id of the shown folder.
#[derive(Default)]
struct TypeGroups {
    ranks: Vec<u32>,
    /// What an item index means (extension ids are numbered in reading order), the number of extensions and
    /// `Icons::names_received` the ranks were made from.
    stamp: (IndexStamp, usize, u64),
}

impl Grouping {
    pub(in crate::list) fn new(by: GroupBy) -> Self {
        Grouping { by, heads: Vec::new(), rows: Arc::from(Vec::new()), types: TypeGroups::default(), grouped: false }
    }

    pub(in crate::list) fn by(&self) -> GroupBy {
        self.by
    }

    /// Sets "Group by"; the shown order is grouped again by the caller.
    pub(in crate::list) fn set_by(&mut self, by: GroupBy) {
        self.by = by;
    }

    /// Only the details view shows groups.
    fn wants(&self, mode: ViewMode) -> bool {
        self.by != GroupBy::None && mode == ViewMode::Details
    }

    /// The view changed to or from details since the shown order was built: it has to be built again.
    pub(in crate::list) fn outdated(&self, mode: ViewMode) -> bool {
        self.grouped != self.wants(mode)
    }

    /// Before grouping a freshly built shown order: drops the old groups and answers whether to group it (then
    /// [`Self::group`] follows).
    pub(in crate::list) fn start(&mut self, mode: ViewMode) -> bool {
        self.heads.clear();
        self.grouped = self.wants(mode);
        if !self.grouped {
            self.rows = Arc::from(Vec::new());
        }
        self.grouped
    }

    /// Groups the shown order `view` of `listing` (whose index stamp is `stamp`) and keeps the groups' first rows;
    /// `masks` are the items' tags or duplicate groups when grouping by them.
    pub(in crate::list) fn group(
        &mut self,
        listing: &Listing,
        view: &mut [ItemIx],
        folders: FolderPlacement,
        today: NaiveDate,
        masks: &ItemVec<u64>,
        stamp: IndexStamp,
    ) {
        // Groups by type of another folder do not fit: each extension stays a group until the next paint.
        let types: &[u32] = if self.types.stamp.0 == stamp { &self.types.ranks } else { &[] };
        self.heads = listing::group_tagged(listing, view, self.by, folders, today, masks, types);
        self.rows = self.heads.iter().map(|g| g.first_row).collect::<Vec<_>>().into();
    }

    /// The first rows of the groups, for the layout (empty: not grouped).
    pub(in crate::list) fn rows(&self) -> Arc<[u32]> {
        self.rows.clone()
    }

    /// The first row of `row`'s group (0 when not grouped).
    pub(in crate::list) fn group_start(&self, row: usize) -> usize {
        match self.rows.partition_point(|&first| first as usize <= row) {
            0 => 0,
            g => self.rows[g - 1] as usize,
        }
    }

    /// Grouped by type, and the extensions (`stamp`, their count) or the type names known (`names_received`) changed
    /// since the last [`Self::sync_types`].
    pub(in crate::list) fn types_stale(&self, stamp: IndexStamp, extensions: usize, names_received: u64) -> bool {
        self.grouped && self.by == GroupBy::Type && self.types.stamp != (stamp, extensions, names_received)
    }

    /// Groups the extensions of `listing` by their type name (the details view's Type column: the system's name,
    /// else [`crate::list::details::type_fallback`]); answers whether the shown order has to be grouped again. Names
    /// still being looked up arrive later and change the stamp, so it is grouped again then.
    pub(in crate::list) fn sync_types(&mut self, listing: &Listing, stamp: IndexStamp, icons: &mut Icons) -> bool {
        let exts = listing.extensions();
        let mut names: Vec<(String, u16)> = (0..exts.len() as u16)
            .map(|id| {
                let ext = exts.name(id);
                let mut name = String::new();
                match icons.type_name(ext, false) {
                    Some(known) => name.push_str(known),
                    None => crate::list::details::type_fallback(ext, false, &mut name),
                }
                (name.to_lowercase(), id)
            })
            .collect();
        names.sort_unstable();
        let mut ranks = vec![0; names.len()];
        let mut rank = 0;
        for (i, (name, id)) in names.iter().enumerate() {
            if i > 0 && *name != names[i - 1].0 {
                rank += 1;
            }
            ranks[*id as usize] = rank;
        }
        // The shown order of a newly shown or read folder was grouped without them (see `group`): its extension ids
        // are numbered in reading order.
        let new_folder = self.types.stamp.0 != stamp;
        self.types.stamp = (stamp, exts.len(), icons.names_received());
        if new_folder || ranks != self.types.ranks {
            self.types.ranks = ranks;
            return true;
        }
        false
    }

    /// Paints the visible group headers `width` wide: the text `label` writes and the count, with a line to the
    /// right (Explorer).
    pub(in crate::list) fn paint_heads(
        &self,
        painter: &mut Painter,
        frame: &Frame,
        width: f32,
        p: &Palette,
        mut label: impl FnMut(GroupLabel, &mut String),
    ) {
        let mut text = String::new();
        for (g, head) in self.heads.iter().enumerate() {
            let top = frame.layout.group_top(g);
            let rect = frame.screen_rect(Rect::from_min_size(v2(m::LIST_MARGIN, top), v2(width, GROUP_HEAD)));
            if rect.bottom() < frame.clip.top() {
                continue;
            }
            if rect.top() > frame.clip.bottom() {
                break;
            }
            text.clear();
            label(head.label, &mut text);
            if !matches!(head.label, GroupLabel::Duplicate(_)) {
                let _ = write!(text, " ({})", head.rows);
            }
            let y = rect.bottom() - 12.0;
            let x = rect.left() + m::CELL_PAD;
            let end = x + painter.text(v2(x, y), Align::Left, &text, Size::Body, p.accent);
            let line = Rect::from_min_max(v2(end + 8.0, y), v2(rect.right() - m::CELL_PAD, y + 1.0));
            if line.is_positive() {
                painter.rect(line, 0.0, p.divider);
            }
        }
    }
}
