//! "Group by" in the details view: after each rebuild of the shown items they are put into groups (core
//! `listing::group`), and a header with the group's name and item count is painted above each group's first row
//! (the layout leaves room for it). Other views show the items ungrouped.

use super::FileList;
use super::canvas::Frame;
use super::geom::{Rect, v2};
use super::layout::GROUP_HEAD;
use super::text::{Align, Painter, Size};
use crate::icons::Icons;
use crate::theme::{Palette, metrics as m};
use filemar_core::i18n::t;
use filemar_core::listing::group::{self, GroupBy, GroupLabel};
use filemar_core::settings::ViewMode;
use std::fmt::Write as _;
use std::sync::Arc;

impl FileList {
    fn wants_groups(&self) -> bool {
        (self.group_by != GroupBy::None || self.plugins.order.group.is_some()) && self.mode == ViewMode::Details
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
            self.groups = match self.plugin_groups().or_else(|| self.node_type_groups()) {
                Some(groups) => groups,
                None => group::group(&self.listing, &mut self.view, self.group_by, chrono::Local::now().date_naive()),
            };
        }
        self.group_rows = self.groups.iter().map(|g| g.first_row).collect::<Vec<_>>().into();
    }

    /// The first rows of the groups, for the layout (empty: not grouped).
    pub(super) fn group_rows(&self) -> Arc<[u32]> {
        self.group_rows.clone()
    }

    /// Appends the name of a group to `out`; `type_name` names an extension's file type (`None`: not known).
    pub(super) fn push_group_label<'a>(
        &self,
        label: GroupLabel,
        type_name: impl FnOnce(&str) -> Option<&'a str>,
        out: &mut String,
    ) {
        match label {
            GroupLabel::Text(label) => out.push_str(t(label)),
            GroupLabel::Custom(i) => out.push_str(self.plugin_group_label(i)),
            GroupLabel::Extension(id) => {
                let ext = self.listing.extensions().name(id);
                match type_name(ext) {
                    Some(name) => out.push_str(name),
                    None => super::details::type_fallback(ext, false, out),
                }
            }
        }
    }

    /// The groups of the view (empty: not grouped).
    pub(super) fn group_heads(&self) -> &[group::GroupHead] {
        &self.groups
    }

    /// Paints the visible group headers: name and count, with a line to the right (Explorer).
    pub(super) fn paint_group_heads(&mut self, painter: &mut Painter, frame: &Frame, icons: &mut Icons, p: &Palette) {
        let width = self.header.total_width();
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
            let names = &mut *icons;
            self.push_group_label(head.label, move |ext| names.type_name(ext, false), &mut text);
            let _ = write!(text, " ({})", head.rows);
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
