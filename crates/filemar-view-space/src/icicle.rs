//! One frame of the icicle (`ICICLE`): the focus folder as the full-width top row, its children below it,
//! each as wide as its size, and so on downward, as many rows as fit (`model::icicle`). Files take their class's
//! color, folders the folder yellow or their folder color, lighter the deeper they lie, the smaller files and the
//! tails of the narrowest children gray. Names stand inside the bars, the size right-aligned where it fits. The
//! hovered bar and its folders above it light up; selected bars are filled with the accent. Zooming into a folder
//! and back out glides.

use super::Space;
use super::{Hit, NONE};
use crate::model::{self, IcicleFrame as Frame};
use crate::theme::{self as ts, SpaceColors};
use filemar_ui_base::color::RgbaExt as _;
use filemar_ui_base::format::size_human;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Painter, Size, faded};
use filemar_view::view_cx::ViewMut;

impl Space {
    /// Lays out this frame's bars into the hit list; returns whether a glide still runs.
    pub(super) fn icicle_layout(&mut self, now: f64, duration: f32) -> bool {
        self.map.clear_hits();
        let Some(tree) = self.slot.model().cloned() else { return false };
        let area = self.map.area();
        let (window, top, gliding) = self.current(now, duration);
        let base = self.base(gliding);
        let base_depth = f32::from(self.depth(base));
        let rows = ((area.height() / ts::ROW).floor() as u16).max(ts::LEVELS_MIN);
        let levels = (top - base_depth).ceil() as u16 + rows + 1;
        let frame = Frame { base, levels, window, width: area.width(), min: ts::BAR_MIN };
        model::icicle_layout(&tree, &self.spans, frame, self.framing.bars_mut());
        for b in self.framing.bars() {
            let y = area.top() + (base_depth + f32::from(b.level) - top) * ts::ROW;
            if y + ts::ROW <= area.top() || y >= area.bottom() {
                continue;
            }
            let (x0, x1) = (area.left() + b.x0, area.left() + b.x1 - ts::GAP);
            let rect = Rect::from_min_max(v2(x0, y), v2(x1.max(x0 + 1.0), y + ts::ROW - ts::GAP));
            self.map.push(Hit {
                rect,
                node: b.node,
                parent: b.parent,
                level: b.level,
                opened: false,
                tail: b.tail,
                arc: None,
            });
        }
        gliding
    }

    pub(super) fn paint_icicle_bars(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter, colors: &SpaceColors) {
        let Some(tree) = self.slot.model().cloned() else { return };
        let area = self.map.area();
        let hits = self.map.take_hits();
        let hovered = self.hover.hovered();
        let mut size = String::new();
        for h in &hits {
            let node = (h.node != NONE).then(|| &tree.nodes[h.node as usize]);
            let (fill, selected) = self.fill(&vcx.read(), &tree, h.node, h.parent, colors);
            pt.rect(h.rect, ts::RADIUS, fill);
            let lit = hovered.is_some_and(|n| h.node != NONE && crate::model::is_below(&tree, n, h.node));
            if lit {
                pt.rect(h.rect, ts::RADIUS, colors.hover);
            }
            if selected {
                pt.stroke(h.rect, ts::RADIUS, ts::OUTLINE, colors.selected);
            }
            if self.drops.is_drop(h.node) && h.node != NONE {
                pt.stroke(h.rect, ts::RADIUS, ts::OUTLINE, colors.selected);
            }
            if vcx.core.viewport().keyboard_focus() && self.picks.is_cursor(h.node) {
                pt.stroke(h.rect, ts::RADIUS, 1.0, colors.focus_ring);
            }
            let Some(n) = node else { continue };
            let left = h.rect.left().max(area.left()) + ts::TEXT_PAD;
            let right = h.rect.right().min(area.right()) - ts::TEXT_PAD;
            if right - left < ts::TEXT_MIN {
                continue;
            }
            let ink = fill.text_on();
            let cy = h.rect.center().y;
            size.clear();
            size_human(n.size, &mut size);
            let size_line = pt.shape(&size, Size::Small, faded(ink, 0.75));
            let size_w = f32::from(size_line.width());
            let name = super::pick::node_name(&tree, h.node);
            let full = f32::from(pt.shape(&name, Size::Body, ink).width());
            let with_size = full + ts::SIZE_ROOM + size_w <= right - left;
            let room = if with_size { right - left - size_w - ts::SIZE_ROOM } else { right - left };
            let (line, _) = pt.name_line(&name, ink, room);
            pt.line(&line, left, cy, Size::Body);
            if with_size {
                pt.line(&size_line, right - size_w, cy, Size::Small);
            }
        }
        self.map.put_hits(hits);
    }
}
