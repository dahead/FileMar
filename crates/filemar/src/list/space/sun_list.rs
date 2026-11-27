//! The sunburst's side list, right of the chart (left out where the view is too narrow): on top the folder last
//! clicked in the chart (a file's own folder; the focus until then and whenever the focus changes) with its size,
//! below it the folder's children largest first, each with a swatch of its color in the chart, its name, a bar of its
//! size against the largest child and its size. Names that do not fit on their arcs can be read here. The rows stand
//! for their nodes as much as the arcs do: hovering a row lights its arc, and selection, context menu, double click,
//! drag and drop work on them. The wheel scrolls the list.

use super::super::FileList;
use super::super::format::size_human;
use super::super::geom::{Rect, V2, v2};
use super::super::paint::{ItemState, background};
use super::super::text::{Painter, Size};
use super::{Hit, NONE};
use crate::theme::space::{self as ts, SpaceColors};
use filemar_core::disk_usage::{NodeKind, UsageTree};

impl FileList {
    /// Splits the view into the chart and the side list; returns the chart's area.
    pub(super) fn sun_list_place(&mut self) -> Rect {
        let area = self.views.space.area;
        let width = (area.width() * ts::LIST_SHARE).clamp(ts::LIST_MIN, ts::LIST_MAX);
        if area.width() - width - ts::LIST_GAP < ts::CHART_MIN {
            self.views.space.list_area = Rect::default();
            return area;
        }
        let list = Rect::from_min_max(v2(area.right() - width, area.top()), area.max);
        self.views.space.list_area = list;
        Rect::from_min_max(area.min, v2(list.left() - ts::LIST_GAP, area.bottom()))
    }

    /// The folder the list shows: the one last clicked while it lies below the focus, else the focus.
    fn sun_listed(&self, tree: &UsageTree) -> u32 {
        let (n, focus) = (self.views.space.listed, self.views.space.focus);
        let folder = tree.nodes.get(n as usize).is_some_and(|f| f.kind == NodeKind::Folder);
        if folder && filemar_core::space::is_below(tree, n, focus) { n } else { focus }
    }

    /// The scrolling part of the list, below its head row and the divider.
    fn sun_list_body(&self) -> Rect {
        let list = self.views.space.list_area;
        Rect::from_min_max(v2(list.left(), list.top() + ts::LIST_ROW + 1.0), list.max)
    }

    /// Adds the list's rows in view to the hit list: the head row (level 0), then the children (level 1), cut to
    /// the scrolling part.
    pub(super) fn sun_list_layout(&mut self) {
        let list = self.views.space.list_area;
        let Some(tree) = self.views.space.tree.clone().filter(|_| list.width() > 0.0) else { return };
        let folder = self.sun_listed(&tree);
        let body = self.sun_list_body();
        let children = &tree.nodes[folder as usize].children;
        let sp = &mut *self.views.space;
        let content = children.len() as f32 * ts::LIST_ROW;
        sp.list_scroll = sp.list_scroll.clamp(0.0, (content - body.height()).max(0.0));
        let head = Rect::from_min_size(list.min, v2(list.width(), ts::LIST_ROW));
        let parent = tree.nodes[folder as usize].parent;
        sp.hits.push(Hit { rect: head, node: folder, parent, level: 0, opened: false, tail: 0, arc: None });
        let first = (sp.list_scroll / ts::LIST_ROW).floor() as usize;
        for (k, &c) in children.iter().enumerate().skip(first) {
            let top = body.top() + k as f32 * ts::LIST_ROW - sp.list_scroll;
            if top >= body.bottom() {
                break;
            }
            let rect = Rect::from_min_size(v2(body.left(), top), v2(body.width(), ts::LIST_ROW)).intersect(body);
            sp.hits.push(Hit { rect, node: c, parent: folder, level: 1, opened: false, tail: 0, arc: None });
        }
    }

    pub(super) fn paint_sun_list(&self, pt: &mut Painter, colors: &SpaceColors, tree: &UsageTree, hits: &[Hit]) {
        let list = self.views.space.list_area;
        if list.width() <= 0.0 {
            return;
        }
        let body = self.sun_list_body();
        let folder = self.sun_listed(tree);
        let children = &tree.nodes[folder as usize].children;
        let largest = children.iter().map(|&c| tree.nodes[c as usize].size).max().unwrap_or(0).max(1);
        pt.rect(Rect::from_min_size(v2(list.left(), body.top() - 1.0), v2(list.width(), 1.0)), 0.0, colors.divider);
        let mut size = String::new();
        let rows = hits.iter().filter(|h| h.arc.is_none());
        for h in rows.clone().filter(|h| h.level == 0) {
            self.paint_sun_row(pt, colors, h.rect, *h, None, &mut size);
        }
        pt.clipped(body, |pt| {
            for h in rows.filter(|h| h.level != 0) {
                // A row cut at the top of the body is painted whole (the clip hides the rest).
                let top = if h.rect.height() < ts::LIST_ROW && h.rect.top() <= body.top() {
                    h.rect.bottom() - ts::LIST_ROW
                } else {
                    h.rect.top()
                };
                let row = Rect::from_min_size(v2(h.rect.left(), top), v2(h.rect.width(), ts::LIST_ROW));
                let share = tree.nodes[h.node as usize].size as f32 / largest as f32;
                self.paint_sun_row(pt, colors, row, *h, Some(share), &mut size);
            }
        });
    }

    /// One row: its background by state, the swatch, the name, the size and (children) the size bar.
    fn paint_sun_row(
        &self,
        pt: &mut Painter,
        colors: &SpaceColors,
        row: Rect,
        h: Hit,
        share: Option<f32>,
        size: &mut String,
    ) {
        let Some(tree) = self.views.space.tree.as_deref() else { return };
        let p = self.core.palette;
        let selectable = self.space_selectable(h.node);
        let st = ItemState {
            selected: selectable && self.space_selected(h.node),
            hovered: self.views.space.hovered == Some(h.node),
            focused: self.core.keyboard_focus && self.views.space.cursor == Some(h.node),
            drop_target: self.views.space.drop == Some(h.node),
            ..ItemState::default()
        };
        background(pt, row.shrink2(v2(2.0, 1.0)), st, p);
        let cy = row.center().y - if share.is_some() { ts::SIZE_BAR / 2.0 } else { 0.0 };
        let left = row.left() + ts::TEXT_PAD;
        let swatch = Rect::from_center_size(v2(left + ts::SWATCH / 2.0, cy), v2(ts::SWATCH, ts::SWATCH));
        let fill = self.space_fill(tree, h.node, h.parent, colors).0;
        pt.rect(swatch, ts::RADIUS, fill);
        let (left, right) = (swatch.right() + ts::TEXT_PAD, row.right() - ts::TEXT_PAD);
        size.clear();
        size_human(tree.nodes[h.node as usize].size, size);
        let size_line = pt.shape(size, Size::Small, p.text_secondary);
        let size_w = f32::from(size_line.width());
        let room = right - left - size_w - ts::TEXT_PAD;
        if room >= ts::TEXT_MIN {
            let name = super::pick::node_name(tree, h.node);
            let (line, _) = pt.name_line(&name, p.text, room);
            pt.line(&line, left, cy, Size::Body);
        }
        pt.line(&size_line, right - size_w, cy, Size::Small);
        if let Some(share) = share {
            let track =
                Rect::from_min_size(v2(left, row.bottom() - 2.0 * ts::SIZE_BAR), v2(right - left, ts::SIZE_BAR));
            pt.rect(track, ts::SIZE_BAR / 2.0, colors.track);
            let bar = Rect::from_min_size(track.min, v2((track.width() * share).max(1.0), ts::SIZE_BAR));
            pt.rect(bar, ts::SIZE_BAR / 2.0, fill);
        }
    }

    /// A click or a key moved to `node` in the chart (`NONE`: the rest arc of `parent`): the list shows that folder
    /// (a file's or the rest's own folder) and scrolls to the node's row.
    pub(super) fn sun_list_follow(&mut self, node: u32, parent: u32) {
        let Some(tree) = self.views.space.tree.clone() else { return };
        let folder = if node != NONE && self.space_is_folder(node) { node } else { parent };
        if (folder as usize) >= tree.nodes.len() {
            return;
        }
        if folder != self.views.space.listed {
            (self.views.space.listed, self.views.space.list_scroll) = (folder, 0.0);
        }
        let Some(k) = tree.nodes[folder as usize].children.iter().position(|&c| c == node) else { return };
        let (top, height) = (k as f32 * ts::LIST_ROW, self.sun_list_body().height());
        let scroll = &mut self.views.space.list_scroll;
        if top < *scroll {
            *scroll = top;
        } else if top + ts::LIST_ROW > *scroll + height {
            *scroll = top + ts::LIST_ROW - height;
        }
    }

    /// The wheel moved by `dy` pixels over `p`: over the list it scrolls; returns whether it did.
    pub(super) fn sun_list_wheel(&mut self, p: V2, dy: f32) -> bool {
        let over = self.views.space.list_area.contains(p);
        if over {
            self.views.space.list_scroll -= dy;
        }
        over
    }
}
