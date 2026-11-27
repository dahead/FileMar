//! One frame of a space view: the shared start (the root and focus kept fitting the tab's folder, the list's items
//! found, the hovered node and its tooltip) and end (a frame more while something moves, the mouse listeners), with
//! the view's own layout and painting between ([`super::icicle`], [`super::treemap`], [`super::sunburst`]). While the
//! first scan runs, the view shows its running totals.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Align, Painter, Size};
use super::NONE;
use crate::shared::Shared;
use crate::theme::mix;
use crate::theme::space::{self as ts, SpaceColors};
use filemar_core::disk_usage::{NodeKind, UsageTree};
use filemar_core::scape::class::FileClass;
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, Pixels, Rgba, Window};

impl FileList {
    pub(in crate::list) fn paint_space(
        &mut self,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let whole = Rect::from_bounds(bounds);
        (self.core.body, self.core.origin) = (whole, whole.min);
        let area = whole.shrink2(v2(ts::MARGIN, ts::MARGIN));
        self.views.space.area = area;
        let now = crate::anim::now();
        let duration = crate::anim::duration(ts::GLIDE, &Shared::get(cx).settings);
        self.space_sync(cx, now, duration);
        self.space_sync_items();
        self.space_follow_cursor();
        let colors = SpaceColors::new(self.core.palette);
        let pointer = V2::from_point(window.mouse_position());
        self.core.pointer.pos = pointer;
        let over = hitbox.is_hovered(window);
        let old_tip = self.space_tip().map(|t| t.1);
        let moving = match self.core.mode() {
            ViewMode::Treemap => self.treemap_layout(now, duration),
            ViewMode::Sunburst => self.sunburst_layout(now, duration),
            _ => self.icicle_layout(now, duration),
        };
        let free = over && self.views.space.press.is_none() && area.contains(pointer);
        let hit = if free { self.views.space.hit(pointer) } else { None };
        self.views.space.hovered = hit.map(|h| h.node).filter(|&n| n != NONE);
        // The tooltip goes over the bar, tile, arc or row under the pointer (a tail's names its children).
        self.views.space.tip = hit.filter(|_| !moving).map(|h| (h.rect.intersect(area), h.node, h.parent, h.tail));
        let mut pt = Painter::new(window, cx);
        pt.rect(whole, 0.0, colors.ground);
        if self.views.space.tree.is_none() {
            let text = self.space_status().unwrap_or_default();
            pt.text(area.center(), Align::Center, &text, Size::Body, colors.text_dim);
        } else {
            pt.clipped(area, |pt| match self.core.mode() {
                ViewMode::Treemap => self.paint_treemap_cells(pt, &colors),
                ViewMode::Sunburst => self.paint_sunburst(pt, &colors),
                _ => self.paint_icicle_bars(pt, &colors),
            });
        }
        if self.space_tip().map(|t| t.1) != old_tip {
            cx.notify(); // the tooltip target moved (render places it)
        }
        if moving {
            crate::anim::request_frame(window, cx);
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }
}

impl FileList {
    /// The fill of `node` ([`NONE`]: the tail of `parent`'s smallest children) in the icicle and the sunburst, and
    /// whether it is selected: a file in its class's color, a folder in the folder yellow or its folder color, lighter
    /// the deeper it lies below the focus, the smaller files and the tails gray, a selected node tinted with the
    /// accent.
    pub(super) fn space_fill(&self, tree: &UsageTree, node: u32, parent: u32, colors: &SpaceColors) -> (Rgba, bool) {
        let depth = self.views.space.depth(if node == NONE { parent } else { node });
        let depth = depth.saturating_sub(self.views.space.depth(self.views.space.focus));
        let kind = (node != NONE).then(|| tree.nodes[node as usize].kind);
        let fill = match kind {
            Some(NodeKind::File) => colors.file(filemar_core::space::class(tree, node).unwrap_or(FileClass::Other)),
            Some(NodeKind::Folder) => colors.folder(depth, self.space_color(node)),
            Some(NodeKind::SmallerFiles) | None => colors.smaller,
        };
        let selected = node != NONE && self.space_selected(node);
        (if selected { mix(fill, colors.selected, 0.6) } else { fill }, selected)
    }
}
