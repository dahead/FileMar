//! One frame of a space view: the shared start (the root and focus kept fitting the tab's folder, the list's items
//! found, the hovered node and its tooltip) and end (a frame more while something moves, the mouse listeners), with
//! the view's own layout and painting between ([`super::icicle`], [`super::treemap`]). While the first scan runs, the
//! view shows its running totals.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Align, Painter, Size};
use super::NONE;
use crate::shared::Shared;
use crate::theme::space::{self as ts, SpaceColors};
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, Pixels, Window};

impl FileList {
    pub(in crate::list) fn paint_space(
        &mut self,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let whole = Rect::from_bounds(bounds);
        (self.body, self.origin) = (whole, whole.min);
        let area = whole.shrink2(v2(ts::MARGIN, ts::MARGIN));
        self.space.area = area;
        let now = crate::anim::now();
        let duration = crate::anim::duration(ts::GLIDE, &Shared::get(cx).settings);
        self.space_sync(cx, now, duration);
        self.space_sync_items();
        self.space_follow_cursor();
        let colors = SpaceColors::new(self.palette);
        let pointer = V2::from_point(window.mouse_position());
        self.pointer.pos = pointer;
        let over = hitbox.is_hovered(window);
        let old_tip = self.space.tip.map(|t| t.1);
        let moving = match self.mode {
            ViewMode::Treemap => self.treemap_layout(now, duration),
            _ => self.icicle_layout(now, duration),
        };
        let free = over && self.space.press.is_none() && area.contains(pointer);
        self.space.hovered = if free { self.space.hit(pointer).map(|h| h.node).filter(|&n| n != NONE) } else { None };
        self.space.tip = self.space.hovered.filter(|_| !moving).and_then(|n| {
            let r = self.space.rect_of(n)?.intersect(area);
            Some((r, n))
        });
        let mut pt = Painter::new(window, cx);
        pt.rect(whole, 0.0, colors.ground);
        if self.space.tree.is_none() {
            let text = self.space_status().unwrap_or_default();
            pt.text(area.center(), Align::Center, &text, Size::Body, colors.text_dim);
        } else {
            pt.clipped(area, |pt| match self.mode {
                ViewMode::Treemap => self.paint_treemap_cells(pt, &colors),
                _ => self.paint_icicle_bars(pt, &colors),
            });
        }
        if self.space.tip.map(|t| t.1) != old_tip {
            cx.notify(); // the tooltip target moved (render places it)
        }
        if moving {
            crate::anim::request_frame(window, cx);
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }
}
