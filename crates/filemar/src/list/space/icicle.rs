//! One frame of the icicle (`ViewMode::Icicle`): the focus folder as the full-width top row, its children below it,
//! each as wide as its size, and so on downward, as many rows as fit (core `space::icicle`). Files take their class's
//! color, folders the folder yellow or their folder color, lighter the deeper they lie, the smaller files and the
//! tails of the narrowest children gray. Names stand inside the bars, the size right-aligned where it fits. The
//! hovered bar and its folders above it light up; selected bars are filled with the accent. Zooming into a folder
//! and back out glides.

use super::super::FileList;
use super::super::format::size_human;
use super::super::geom::{Rect, v2};
use super::super::text::{Painter, Size, faded};
use super::{Hit, NONE};
use crate::theme::mix;
use crate::theme::space::{self as ts, SpaceColors};
use filemar_core::disk_usage::NodeKind;
use filemar_core::scape::class::FileClass;
use filemar_core::space::icicle::{self, Frame};

impl FileList {
    /// Lays out this frame's bars into the hit list; returns whether a glide still runs.
    pub(super) fn icicle_layout(&mut self, now: f64, duration: f32) -> bool {
        let sp = &mut self.space;
        sp.hits.clear();
        let Some(tree) = sp.tree.clone() else { return false };
        let area = sp.area;
        let (window, top, gliding) = sp.current(now, duration);
        let base = sp.base(gliding);
        let base_depth = f32::from(sp.depth(base));
        let rows = ((area.height() / ts::ROW).floor() as u16).max(ts::LEVELS_MIN);
        let levels = (top - base_depth).ceil() as u16 + rows + 1;
        let frame = Frame { base, levels, window, width: area.width(), min: ts::BAR_MIN };
        icicle::layout(&tree, &sp.spans, frame, &mut sp.bars);
        for b in &sp.bars {
            let y = area.top() + (base_depth + f32::from(b.level) - top) * ts::ROW;
            if y + ts::ROW <= area.top() || y >= area.bottom() {
                continue;
            }
            let (x0, x1) = (area.left() + b.x0, area.left() + b.x1 - ts::GAP);
            let rect = Rect::from_min_max(v2(x0, y), v2(x1.max(x0 + 1.0), y + ts::ROW - ts::GAP));
            sp.hits.push(Hit { rect, node: b.node, parent: b.parent, level: b.level, opened: false });
        }
        gliding
    }

    pub(super) fn paint_icicle_bars(&mut self, pt: &mut Painter, colors: &SpaceColors) {
        let Some(tree) = self.space.tree.clone() else { return };
        let area = self.space.area;
        let hits = std::mem::take(&mut self.space.hits);
        let hovered = self.space.hovered;
        let mut size = String::new();
        for h in &hits {
            let node = (h.node != NONE).then(|| &tree.nodes[h.node as usize]);
            let depth = self.space.depth(if h.node == NONE { h.parent } else { h.node });
            let depth = depth.saturating_sub(self.space.depth(self.space.focus));
            let mut fill = match node.map(|n| n.kind) {
                Some(NodeKind::File) => {
                    colors.file(filemar_core::space::class(&tree, h.node).unwrap_or(FileClass::Other))
                }
                Some(NodeKind::Folder) => colors.folder(depth, self.space_color(h.node)),
                Some(NodeKind::SmallerFiles) | None => colors.smaller,
            };
            let selected = h.node != NONE && self.space_selected(h.node);
            if selected {
                fill = mix(fill, colors.selected, 0.6);
            }
            pt.rect(h.rect, ts::RADIUS, fill);
            let lit = hovered.is_some_and(|n| h.node != NONE && filemar_core::space::is_below(&tree, n, h.node));
            if lit {
                pt.rect(h.rect, ts::RADIUS, colors.hover);
            }
            if selected {
                pt.stroke(h.rect, ts::RADIUS, ts::OUTLINE, colors.selected);
            }
            if self.space.drop == Some(h.node) && h.node != NONE {
                pt.stroke(h.rect, ts::RADIUS, ts::OUTLINE, colors.selected);
            }
            if self.keyboard_focus && self.space.cursor == Some(h.node) {
                pt.stroke(h.rect, ts::RADIUS, 1.0, colors.focus_ring);
            }
            let Some(n) = node else { continue };
            let left = h.rect.left().max(area.left()) + ts::TEXT_PAD;
            let right = h.rect.right().min(area.right()) - ts::TEXT_PAD;
            if right - left < ts::TEXT_MIN {
                continue;
            }
            let ink = colors.text_on(fill);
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
        self.space.hits = hits;
    }
}
