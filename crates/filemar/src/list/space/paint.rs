//! One frame of a space view: the shared start (the root and focus kept fitting the tab's folder, the list's items
//! found, the hovered node and its tooltip) and end (a frame more while something moves, the mouse listeners), with
//! the view's own layout and painting between ([`super::icicle`], [`super::treemap`], [`super::sunburst`]). While the
//! first scan runs, the view shows its running totals.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Align, Painter, Size};
use super::NONE;
use super::Space;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use crate::theme::mix;
use crate::theme::space::{self as ts, SpaceColors};
use filemar_core::settings::ViewMode;
use filemar_fs::usage::{NodeKind, UsageTree};
use filemar_scenes::scape::FileClass;
use gpui::{Bounds, Context, Hitbox, Pixels, Rgba, Window};

impl Space {
    pub(in crate::list) fn paint_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<FileList>,
    ) {
        let whole = Rect::from_bounds(bounds);
        vcx.core.viewport_mut().set_body(whole);
        vcx.core.viewport_mut().set_origin(whole.min);
        let area = whole.shrink2(v2(ts::MARGIN, ts::MARGIN));
        self.map.set_area(area);
        let now = crate::anim::now();
        let duration = crate::anim::duration(ts::GLIDE, Shared::get(cx).settings());
        self.sync(vcx, cx, now, duration);
        self.sync_items(vcx);
        self.follow_cursor(vcx);
        let colors = SpaceColors::new(vcx.core.palette());
        let pointer = V2::from_point(window.mouse_position());
        vcx.core.pointer_mut().pos = pointer;
        let over = hitbox.is_hovered(window);
        let old_tip = self.tip_spot(&vcx.read()).map(|t| t.1);
        let moving = match vcx.core.mode() {
            ViewMode::Treemap => self.treemap_layout(now, duration),
            ViewMode::Sunburst => self.sunburst_layout(now, duration),
            _ => self.icicle_layout(now, duration),
        };
        let free = over && !self.drops.pressing() && area.contains(pointer);
        let hit = if free { self.hit(pointer) } else { None };
        let hovered = hit.map(|h| h.node).filter(|&n| n != NONE);
        // The tooltip goes over the bar, tile, arc or row under the pointer (a tail's names its children).
        self.hover.set(hovered, hit.filter(|_| !moving).map(|h| (h.rect.intersect(area), (h.node, h.parent, h.tail))));
        let mut pt = Painter::new(window, cx);
        pt.rect(whole, 0.0, colors.ground);
        if self.slot.model().is_none() {
            let text = self.status(&vcx.read()).unwrap_or_default();
            pt.text(area.center(), Align::Center, &text, Size::Body, colors.text_dim);
        } else {
            pt.clipped(area, |pt| match vcx.core.mode() {
                ViewMode::Treemap => self.paint_treemap_cells(vcx, pt, &colors),
                ViewMode::Sunburst => self.paint_sunburst(vcx, pt, &colors),
                _ => self.paint_icicle_bars(vcx, pt, &colors),
            });
        }
        if self.tip_spot(&vcx.read()).map(|t| t.1) != old_tip {
            cx.notify(); // the tooltip target moved (render places it)
        }
        if moving {
            crate::anim::request_frame(window, cx);
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }
}

impl Space {
    /// The fill of `node` ([`NONE`]: the tail of `parent`'s smallest children) in the icicle and the sunburst, and
    /// whether it is selected: a file in its class's color, a folder in the folder yellow or its folder color, lighter
    /// the deeper it lies below the focus, the smaller files and the tails gray, a selected node tinted with the
    /// accent.
    pub(super) fn fill(
        &self,
        vcx: &ViewRead<'_>,
        tree: &UsageTree,
        node: u32,
        parent: u32,
        colors: &SpaceColors,
    ) -> (Rgba, bool) {
        let depth = self.depth(if node == NONE { parent } else { node });
        let depth = depth.saturating_sub(self.depth(self.framing.focus()));
        let kind = (node != NONE).then(|| tree.nodes[node as usize].kind);
        let fill = match kind {
            Some(NodeKind::File) => colors.file(filemar_scenes::space::class(tree, node).unwrap_or(FileClass::Other)),
            Some(NodeKind::Folder) => colors.folder(depth, self.color(node)),
            Some(NodeKind::SmallerFiles) | None => colors.smaller,
        };
        let selected = node != NONE && self.selected(vcx, node);
        (if selected { mix(fill, colors.selected, 0.6) } else { fill }, selected)
    }
}
