//! Dragging a tab onto the left or right edge of the list area pairs it with the tab that was shown before the drag
//! (like Firefox): while the dragged tab is over an edge, a preview marks the half it will fill; on release the two
//! become a split view with the dragged tab focused.

use super::Root;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, IntoElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px, relative,
};

/// Share of the list area's width at either edge that pairs a dropped tab.
const EDGE_SHARE: f32 = 0.3;

impl Root {
    /// Follows a tab drag outside the bar: which edge of the list area it would pair on.
    pub(super) fn edge_drop_moved(&mut self, cx: &mut Context<Self>) {
        let edge = self.edge_drop_target();
        if self.split.edge != edge {
            self.split.edge = edge;
            cx.notify();
        }
    }

    /// `Some(true)`: the dragged tab is over the right edge of the list area, `Some(false)`: over the left one; only
    /// for a single tab dragged out of the bar that was not the tab shown before.
    fn edge_drop_target(&self) -> Option<bool> {
        let drag = self.tabs.bar.drag.as_ref().filter(|d| d.detached && d.group.is_none() && d.ids.len() == 1)?;
        let target = drag.shown_before.filter(|&t| t != drag.ids[0])?;
        self.tabs.position_of(target)?;
        let b = self.split.area.get();
        let (left, top) = (f32::from(b.origin.x), f32::from(b.origin.y));
        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
        let (x, y) = (drag.pointer.x, drag.pointer.y);
        if w <= 0.0 || x < left || x >= left + w || y < top || y >= top + h {
            return None;
        }
        let zone = w * EDGE_SHARE;
        if x < left + zone {
            Some(false)
        } else if x >= left + w - zone {
            Some(true)
        } else {
            None
        }
    }

    /// Releases a tab drag over an edge of the list area: the dragged tab and the tab shown before become a split
    /// view, the dragged one in the half it was dropped on, focused. Returns whether it did.
    pub(super) fn edge_drop_release(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(right) = self.split.edge.take() else { return false };
        let Some(drag) = self.tabs.bar.drag.take() else { return false };
        let (Some(target), Some(&id)) = (drag.shown_before, drag.ids.first()) else { return false };
        let (Some(a), Some(b)) = (self.tabs.position_of(target), self.tabs.position_of(id)) else { return false };
        if self.tabs.pair_with(a, b, !right).is_some()
            && let Some(i) = self.tabs.position_of(id)
        {
            self.tabs.activate(i);
        }
        self.activate_tab(self.tabs.active, window, cx);
        crate::windows::session::schedule_save(cx);
        true
    }

    /// The half of the list area a tab dropped now would fill.
    pub(super) fn edge_drop_preview(&self, p: &Palette) -> Option<AnyElement> {
        let right = self.split.edge?;
        let fill = gpui::Rgba { a: 0.14, ..p.accent };
        let preview = div()
            .absolute()
            .top(px(4.0))
            .bottom(px(4.0))
            .w(relative(0.5))
            .when(right, |d| d.right(px(4.0)))
            .when(!right, |d| d.left(px(4.0)))
            .rounded(px(6.0))
            .bg(fill)
            .border_2()
            .border_color(p.accent);
        Some(preview.into_any_element())
    }
}
