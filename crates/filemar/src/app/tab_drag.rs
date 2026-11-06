//! The window's part in dragging tabs between windows: reporting a drag it follows itself, showing tabs from
//! another window hovering over its bar, and giving up or taking back the dragged tabs. The runner
//! (`runner::tab_drag`) decides which window gets them.

use super::{App, Request, Shared};
use crate::app::TabBundle;

impl App {
    /// Reports a tab drag outside the window to the runner every frame, and once more when it ended.
    pub(super) fn report_tab_hover(&mut self, shared: &mut Shared) {
        let hover = self.tabs.detached_drag();
        if hover.is_some() || self.hovering_tabs {
            shared.requests.push(Request::HoverTabs(hover));
            self.hovering_tabs = hover.is_some();
        }
    }

    /// Tabs from another window hover at window x `x` (`None`: they left or landed).
    pub fn tab_hover(&mut self, hover: Option<(f32, usize)>) {
        self.tabs.set_incoming(hover);
    }

    /// The number of tabs in a drag the system carries out of this window.
    pub fn native_tab_drag(&self) -> Option<usize> {
        self.tabs.native_drag()
    }

    /// Whether the dragged tabs are all tabs of the window.
    pub fn drags_all_tabs(&self) -> bool {
        self.tabs.native_drag().is_some_and(|n| n >= self.tabs.tabs.len())
    }

    /// Ends the drag and removes its tabs (moving to another window); a single tab leaves its group.
    pub fn take_dragged_tabs(&mut self) -> Option<TabBundle> {
        let (ids, keep_group) = self.tabs.take_drag()?;
        Some(super::navigation::take(&mut self.tabs, &ids, keep_group))
    }

    /// Ends the drag without moving any tab.
    pub fn cancel_tab_drag(&mut self) {
        self.tabs.take_drag();
    }

    /// The dragged tabs were dropped back onto this window at x `x`.
    pub fn drop_dragged_tabs_at(&mut self, x: f32) {
        self.tabs.set_incoming(None);
        self.tabs.drop_drag_at(x);
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.tabs.len()
    }
}
