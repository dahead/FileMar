//! "Group by" in the details view: after each rebuild of the shown items they are put into groups (core
//! `listing::group`), and a header with the group's name and item count is painted above each group's first row
//! (the layout leaves room for it). Other views show the items ungrouped.

use super::FileList;
use super::canvas::Frame;
use super::core::IndexStamp;
use super::geom::{Rect, v2};
use super::layout::GROUP_HEAD;
use super::text::{Align, Painter, Size};
use crate::icons::Icons;
use crate::theme::{Palette, metrics as m};
use filemar_core::settings::ViewMode;
use filemar_fs::listing::ItemVec;
use filemar_fs::listing::{self, GroupBy, GroupLabel};
use filemar_i18n::t;
use std::fmt::Write as _;
use std::sync::Arc;

impl FileList {
    fn wants_groups(&self) -> bool {
        self.group_by != GroupBy::None && self.core.mode() == ViewMode::Details
    }

    /// The view changed to or from details: group or ungroup it.
    pub(super) fn sync_groups(&mut self) {
        if self.grouped != self.wants_groups() {
            self.rebuild_view();
        }
    }

    /// Groups the freshly built view (details only).
    pub(super) fn apply_groups(&mut self) {
        self.groups.clear();
        self.grouped = self.wants_groups();
        if self.grouped {
            let today = chrono::Local::now().date_naive();
            let masks = match self.group_by {
                GroupBy::Tags => self.tag_masks(),
                GroupBy::Duplicates => self.duplicate_marks(),
                _ => ItemVec::new(),
            };
            let (by, folders) = (self.group_by, self.folders);
            // Groups by type of another folder do not fit: each extension stays a group until the next paint.
            let types: &[u32] = if self.type_groups.stamp.0 == self.core.content().index_stamp() {
                &self.type_groups.ranks
            } else {
                &[]
            };
            let mut view = std::mem::take(self.core.shown_mut().view_mut());
            self.groups = listing::group_tagged(self.core.listing(), &mut view, by, folders, today, &masks, types);
            *self.core.shown_mut().view_mut() = view;
        }
        self.group_rows = self.groups.iter().map(|g| g.first_row).collect::<Vec<_>>().into();
    }

    /// Grouped by type, and the extensions, the folder or the type names known since the last
    /// [`Self::sync_type_groups`] changed.
    pub(super) fn type_groups_stale(&self, icons: &Icons) -> bool {
        self.grouped
            && self.group_by == GroupBy::Type
            && self.type_groups.stamp
                != (self.core.content().index_stamp(), self.core.listing().extensions().len(), icons.names_received())
    }

    /// Groups the extensions by their type name (the details view's Type column: the system's name, else
    /// [`super::details::type_fallback`]) and groups the view again when that changed the groups. Names still being
    /// looked up arrive later and change the stamp, so the view is grouped again then.
    pub(super) fn sync_type_groups(&mut self, icons: &mut Icons) {
        let exts = self.core.listing().extensions();
        let mut names: Vec<(String, u16)> = (0..exts.len() as u16)
            .map(|id| {
                let ext = exts.name(id);
                let mut name = String::new();
                match icons.type_name(ext, false) {
                    Some(known) => name.push_str(known),
                    None => super::details::type_fallback(ext, false, &mut name),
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
        // The view of a newly shown or read folder was grouped without them (see `apply_groups`): its extension ids
        // are numbered in reading order.
        let new_folder = self.type_groups.stamp.0 != self.core.content().index_stamp();
        self.type_groups.stamp = (self.core.content().index_stamp(), exts.len(), icons.names_received());
        if new_folder || ranks != self.type_groups.ranks {
            self.type_groups.ranks = ranks;
            self.rebuild_view();
        }
    }

    /// The first rows of the groups, for the layout (empty: not grouped).
    pub(super) fn group_rows(&self) -> Arc<[u32]> {
        self.group_rows.clone()
    }

    /// Paints the visible group headers: name and count, with a line to the right (Explorer).
    pub(super) fn paint_group_heads(&mut self, painter: &mut Painter, frame: &Frame, icons: &mut Icons, p: &Palette) {
        let width = self.views.classic.header.total_width();
        let mut text = String::new();
        for (g, head) in self.groups.iter().enumerate() {
            let top = frame.layout.group_top(g);
            let rect = frame.screen_rect(Rect::from_min_size(v2(m::LIST_MARGIN, top), v2(width, GROUP_HEAD)));
            if rect.bottom() < frame.clip.top() {
                continue;
            }
            if rect.top() > frame.clip.bottom() {
                break;
            }
            text.clear();
            match head.label {
                GroupLabel::Text(label) => text.push_str(t(label)),
                GroupLabel::Tag(pos) => text.push_str(self.tag_name(pos.into())),
                GroupLabel::Duplicate(g) => self.duplicate_group_title(g, &mut text),
                GroupLabel::Extension(id) => {
                    let ext = self.core.listing().extensions().name(id);
                    match icons.type_name(ext, false) {
                        Some(name) => text.push_str(name),
                        None => super::details::type_fallback(ext, false, &mut text),
                    }
                }
            }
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

/// The type group of each extension id of the shown folder.
#[derive(Default)]
pub(super) struct TypeGroups {
    ranks: Vec<u32>,
    /// What an item index means (extension ids are numbered in reading order), the number of extensions and
    /// `Icons::names_received` the ranks were made from.
    stamp: (IndexStamp, usize, u64),
}
