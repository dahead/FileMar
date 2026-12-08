//! One frame of a space view: the shared start (the root and focus kept fitting the tab's folder, the list's items
//! found, the hovered node and its tooltip) and end (a frame more while something moves, the mouse listeners), with
//! the view's own layout and painting between ([`super::icicle`], [`super::treemap`], [`super::sunburst`]). While the
//! first scan runs, the view shows its running totals.

use super::{Space, SpaceLayout};
use crate::model::Piece;
use crate::theme::{self as ts, SpaceColors};
use filemar_fs::tree::FileClass;
use filemar_fs::usage::{NodeKind, UsageTree};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_ui_base::theme::mix;
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::App;
use gpui::{Bounds, Hitbox, Pixels, Rgba, Window};

impl Space {
    pub(crate) fn paint_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(layout) = SpaceLayout::of(vcx.core.mode()) else { return };
        let whole = Rect::from_bounds(bounds);
        vcx.core.viewport_mut().set_body(whole);
        vcx.core.viewport_mut().set_origin(whole.min);
        let area = whole.shrink2(v2(ts::MARGIN, ts::MARGIN));
        self.map.set_area(area);
        let now = filemar_ui_base::anim::now();
        let duration = filemar_ui_base::anim::duration(ts::GLIDE, vcx.host().settings(cx));
        self.sync(vcx, cx, now, duration);
        self.sync_items(vcx);
        self.follow_cursor(vcx);
        let colors = SpaceColors::new(vcx.core.palette());
        let pointer = V2::from_point(window.mouse_position());
        vcx.core.pointer_mut().pos = pointer;
        let over = hitbox.is_hovered(window);
        let old_tip = self.tip_spot(&vcx.read()).map(|t| t.1);
        let moving = match layout {
            SpaceLayout::Icicle => self.icicle_layout(now, duration),
            SpaceLayout::Treemap => self.treemap_layout(now, duration),
            SpaceLayout::Sunburst => self.sunburst_layout(now, duration),
        };
        let free = over && !self.drops.pressing() && area.contains(pointer);
        let hit = if free { self.hit(pointer) } else { None };
        let hovered = hit.and_then(|h| h.node());
        // The tooltip goes over the bar, tile, arc or row under the pointer (a tail's names its children).
        self.hover.set(hovered, hit.filter(|_| !moving).map(|h| (h.rect.intersect(area), h.piece())));
        let mut pt = Painter::new(window, cx);
        pt.rect(whole, 0.0, colors.ground);
        if self.slot.model().is_none() {
            let text = self.status_line(&vcx.read()).unwrap_or_default();
            pt.text(area.center(), Align::Center, &text, Size::Body, colors.text_dim);
        } else {
            pt.clipped(area, |pt| match layout {
                SpaceLayout::Icicle => self.paint_icicle_bars(vcx, pt, &colors),
                SpaceLayout::Treemap => self.paint_treemap_cells(vcx, pt, &colors),
                SpaceLayout::Sunburst => self.paint_sunburst(vcx, pt, &colors),
            });
        }
        if self.tip_spot(&vcx.read()).map(|t| t.1) != old_tip {
            vcx.notify(); // the tooltip target moved (render places it)
        }
        if moving {
            filemar_ui_base::anim::request_frame(window, cx);
        }
    }
}

impl Space {
    /// The fill of `piece` in the icicle and the sunburst, and whether it is selected: a file in its class's color,
    /// a folder in the folder yellow or its folder color, lighter the deeper it lies below the focus, the smaller
    /// files and the tails gray, a selected node tinted with the accent.
    pub(super) fn fill(
        &self,
        vcx: &ViewRead<'_>,
        tree: &UsageTree,
        piece: Piece,
        colors: &SpaceColors,
    ) -> (Rgba, bool) {
        let Piece::Node(node) = piece else { return (colors.smaller, false) };
        let fill = match &tree[node].kind {
            NodeKind::File(_) => colors.file(crate::model::class(tree, node).unwrap_or(FileClass::Other)),
            NodeKind::Root | NodeKind::Folder(_) => {
                let depth = self.depth(node).saturating_sub(self.depth(self.framing.focus()));
                colors.folder(depth, self.color(node))
            }
            NodeKind::SmallerFiles => colors.smaller,
        };
        let selected = self.selected(vcx, node);
        (if selected { mix(fill, colors.selected, 0.6) } else { fill }, selected)
    }
}
