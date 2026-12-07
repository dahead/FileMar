//! Dragging a tab onto the left or right edge of the list area pairs it with the tab that was shown before the drag
//! (like Firefox): while the dragged tab is over an edge, a preview marks the half it will fill; on release the two
//! become a split view with the dragged tab focused. Part of the tab moves, over the tabs and
//! the splitter.

use super::part::OwnTabs;
use super::part::WinCx;
use super::window_ops::TabMoves;
use crate::tabs::Half;

impl TabMoves<'_> {
    /// Follows a tab drag outside the bar: which edge of the list area it would pair on.
    pub(super) fn edge_moved(&mut self, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let edge = self.edge_target();
        self.split.set_edge(edge, wcx.cx);
    }

    /// The half of the list area whose edge the dragged tab is over; only for a single tab dragged out of the bar
    /// that was not the tab shown before.
    fn edge_target(&self) -> Option<Half> {
        let drag = self.tabs.bar().drag().filter(|d| d.detached() && d.group().is_none() && d.ids().len() == 1)?;
        let target = drag.shown_before().filter(|&t| t != drag.ids()[0])?;
        self.tabs.strip().position_of(target)?;
        self.split.edge_at(drag.pointer().x, drag.pointer().y)
    }

    /// Releases a tab drag over an edge of the list area: the dragged tab and the tab shown before become a split view,
    /// the dragged one in the half it was dropped on, focused. Returns whether it did.
    pub(super) fn edge_release(&mut self, wcx: &mut WinCx<'_, '_, OwnTabs>) -> bool {
        let Some(half) = self.split.take_edge() else { return false };
        let Some(drag) = self.tabs.bar_mut().take_drag() else { return false };
        let (Some(target), Some(&id)) = (drag.shown_before(), drag.ids().first()) else { return false };
        let (Some(a), Some(b)) = (self.tabs.strip().position_of(target), self.tabs.strip().position_of(id)) else {
            return false;
        };
        if self.tabs.pair_with(a, b, half).is_some()
            && let Some(i) = self.tabs.strip().position_of(id)
        {
            self.tabs.strip_mut().activate(i);
        }
        self.activate(self.tabs.strip().active(), wcx);
        crate::window_list::schedule_save(wcx.cx);
        true
    }
}
