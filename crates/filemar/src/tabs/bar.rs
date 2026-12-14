//! The tab bar's state: its layout of the last frame and the animation towards it (keyed by tab id, so tabs slide
//! instead of jumping), scrolling of tabs that do not fit, the pointer (hover, the spring-loaded tab of a file drag,
//! a click suppressed after a drag, a gap for a shell's pill dragged up from a tab's shells) and the drag of tabs
//! and groups. After closing a tab with the pointer, the tabs
//! keep their width until the pointer leaves the bar, so the next close button lands under the pointer (`filemar-ui`
//! §3). The bar reads the strip and the split views; it never changes the order: a finished drag is handed on as a
//! request (`drag::DropRequest`). Its elements are built from the layout by the window.

use super::bar_layout::{self, BarFrame};
use super::drag::{self, DRAG_THRESHOLD, Drag, DragEnd, DragFinish, Pending};
use super::geometry::{BarItemKey, Strip};
use super::group::Group;
use super::motion::Motion;
use super::split::SplitViews;
use super::strip::TabStrip;
use super::tab::{PinState, TabId};
use filemar_ui_base::theme::metrics as m;
use gpui::{Point, Size};

#[derive(Default)]
pub(crate) struct TabBar {
    frame: BarFrame,
    motion: Motion,
    /// Tabs that do not fit are scrolled by this much (points).
    scroll: f32,
    /// The tab the bar last scrolled into view (it follows the active tab only when that changes).
    scrolled_to: Option<TabId>,
    /// Tab width kept after closing a tab with the pointer, until the pointer leaves the bar.
    frozen_width: Option<f32>,
    pending: Option<Pending>,
    drag: Option<Drag>,
    /// Tabs from another window hovering over the bar (a gap opens there).
    incoming: Option<Incoming>,
    /// Window x of a shell's pill dragged over the bar: a gap opens there for the shell tab it becomes.
    shell_pill: Option<f32>,
    /// The tab, chip or split handle under the pointer (its close button shows).
    hovered: Option<BarItemKey>,
    /// A drag just ended on a chip or handle: its click does nothing.
    suppress_click: bool,
    /// The tab under a file drag: it is shown after a moment.
    spring: Option<Spring>,
}

/// Tabs from another window hovering over the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Incoming {
    /// Window x of the pointer.
    pub(crate) x: f32,
    /// How many tabs.
    pub(crate) count: usize,
}

/// The tab a file drag hovers over, and since when ([`filemar_ui_base::anim::now`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spring {
    pub(crate) tab: TabId,
    pub(crate) since: f64,
}

/// Where a single tab dragged in the bar would land, as its ghost shows it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Landing<'s> {
    /// Out of any group.
    Ungrouped,
    /// In a new group with the tab it is dropped onto (which has no color yet).
    NewGroup,
    In(&'s Group),
}

impl TabBar {
    /// Lays out `strip` in `area` and animates towards it (`dur`: the move duration at `now`); `chip_width`
    /// measures a group's chip with its margins for its member count.
    pub(crate) fn layout(
        &mut self,
        strip: &TabStrip,
        pairs: &SplitViews,
        area: Strip,
        now: f64,
        dur: f32,
        chip_width: &mut dyn FnMut(&Group, usize) -> f32,
    ) {
        self.frame.strip = area;
        let drag = self.drag.as_ref();
        bar_layout::place(&mut self.frame, strip, pairs, self.frozen_width, drag, chip_width);
        let active = strip.active_tab().id();
        bar_layout::scroll_into_view(&mut self.scroll, &mut self.scrolled_to, active, &mut self.frame);
        // The gap for dragged tabs; none while they hover over a tab they would be dropped onto (it is highlighted).
        let mut onto = None;
        if let Some(d) = drag.filter(|d| !d.detached()) {
            let probe = d.probe(area);
            onto = d.group().is_none().then(|| drag::onto(&self.frame.units, probe)).flatten();
            if onto.is_none() {
                let k = drag::insertion(&self.frame.units, probe);
                bar_layout::open_gap(&mut self.frame.items, k, d.width());
            }
        }
        self.frame.onto = onto;
        // The gap for tabs from another window hovering here.
        if let Some(Incoming { x, count }) = self.incoming {
            let k = drag::insertion(&self.frame.units, x);
            bar_layout::open_gap(&mut self.frame.items, k, self.frame.tab_width * count.clamp(1, 3) as f32);
        }
        if let Some(x) = self.shell_pill {
            let k = drag::insertion(&self.frame.units, x);
            bar_layout::open_gap(&mut self.frame.items, k, self.frame.tab_width);
        }
        let keep = |key: BarItemKey| drag.is_some_and(|d| key.tab().is_some_and(|id| d.ids().contains(&id)));
        self.motion.animate(&mut self.frame.items, now, dur, keep);
        self.frame.ghost.clear();
        if let Some(d) = drag {
            bar_layout::ghost(&mut self.frame, &mut self.motion, strip, pairs, d);
        }
    }

    /// The layout of the last frame.
    pub(crate) fn frame(&self) -> &BarFrame {
        &self.frame
    }

    /// Something still slides: the window asks for another frame.
    pub(crate) fn animating(&self) -> bool {
        self.motion.animating()
    }

    pub(crate) fn hovered(&self) -> Option<BarItemKey> {
        self.hovered
    }

    /// The pointer entered (`over`) or left the item `key`; returns whether the hovered item changed.
    pub(crate) fn hover(&mut self, key: BarItemKey, over: bool) -> bool {
        let now = if over { Some(key) } else { self.hovered.filter(|h| *h != key) };
        let changed = self.hovered != now;
        self.hovered = now;
        changed
    }

    /// The pointer left the tab strip: the tabs take their natural width again, nothing is hovered.
    pub(crate) fn pointer_left(&mut self) {
        self.frozen_width = None;
        self.hovered = None;
    }

    /// Scrolls the tabs by `delta` points (not during a drag); returns whether it did.
    pub(crate) fn scroll_by(&mut self, delta: f32) -> bool {
        let scrolls = self.drag.is_none();
        if scrolls {
            self.scroll -= delta;
        }
        scrolls
    }

    /// Keeps the current tab width until the pointer leaves the bar (a tab was closed with the pointer).
    pub(crate) fn freeze_width(&mut self) {
        self.frozen_width = Some(self.frame.tab_width);
    }

    /// A press on a tab, chip or handle that becomes a drag once the pointer moves far enough.
    pub(crate) fn press(&mut self, pending: Pending) {
        self.pending = Some(pending);
    }

    /// The press ended or is no drag any more.
    pub(crate) fn clear_pending(&mut self) {
        self.pending = None;
    }

    /// A press or a drag follows the pointer.
    pub(crate) fn follows_pointer(&self) -> bool {
        self.pending.is_some() || self.drag.is_some()
    }

    /// Nothing under the pointer, pressed or dragged (the title bar may be the system's caption area).
    pub(crate) fn idle(&self) -> bool {
        self.hovered.is_none() && !self.follows_pointer()
    }

    /// The pointer moved to `pos` in a window of size `window` (points): a press that travelled far enough becomes
    /// a drag, a drag follows. Returns whether a drag runs.
    pub(crate) fn pointer_moved(&mut self, pos: Point<f32>, window: Size<f32>) -> bool {
        if let Some(pending) = &self.pending
            && (pos.x - pending.origin.x).hypot(pos.y - pending.origin.y) >= DRAG_THRESHOLD
            && let Some(pending) = self.pending.take()
        {
            self.drag = Some(Drag::start(pending, pos));
        }
        let strip = self.frame.strip;
        let Some(drag) = &mut self.drag else { return false };
        drag.moved(pos, strip, window);
        true
    }

    pub(crate) fn drag(&self) -> Option<&Drag> {
        self.drag.as_ref()
    }

    /// Ends the drag without a drop (Esc, an edge drop, a system drag); returns it.
    pub(crate) fn take_drag(&mut self) -> Option<Drag> {
        self.drag.take()
    }

    /// Pointer and number of tabs of a drag outside the bar.
    pub(crate) fn detached_drag(&self) -> Option<(Point<f32>, usize)> {
        self.drag.as_ref().filter(|d| d.detached()).map(|d| (d.pointer(), d.ids().len()))
    }

    /// Ends the drag at release: dropped in the bar it becomes a request, outside the bar the tabs leave (only the
    /// dragged tabs still open count, so closing them meanwhile from another window is harmless).
    pub(crate) fn finish_drag(&mut self, strip: &TabStrip, pairs: &SplitViews) -> Option<DragFinish> {
        let drag = self.drag.take()?;
        if !drag.detached() {
            let request = drag::drop_request(&drag, strip, pairs, &self.frame.units, self.frame.strip);
            return Some(request.map_or(DragFinish::End(DragEnd::InBar), DragFinish::Drop));
        }
        let ids: Vec<TabId> = drag.ids().iter().copied().filter(|&id| strip.position_of(id).is_some()).collect();
        Some(DragFinish::End(if ids.is_empty() {
            DragEnd::InBar
        } else if ids.len() >= strip.tabs().len() {
            DragEnd::MergeWindow(drag.pointer())
        } else {
            DragEnd::Detach { ids, pointer: drag.pointer() }
        }))
    }

    /// Tabs from another window hovering over the bar (`None`: they left or landed). Returns whether that changed.
    pub(crate) fn set_incoming(&mut self, hover: Option<Incoming>) -> bool {
        let changed = self.incoming != hover;
        self.incoming = hover;
        changed
    }

    pub(crate) fn incoming(&self) -> Option<Incoming> {
        self.incoming
    }

    /// A shell's pill over the bar at window x (`None`: it left, landed or the drag ended). Returns whether that
    /// changed.
    pub(crate) fn set_shell_pill(&mut self, x: Option<f32>) -> bool {
        let changed = self.shell_pill != x;
        self.shell_pill = x;
        changed
    }

    /// The index the shell tab of a pill dropped on the bar opens at (`tabs_len`: the number of tabs), and the gap
    /// closes; `None` when no pill was over the bar.
    pub(crate) fn take_shell_pill(&mut self, tabs_len: usize) -> Option<usize> {
        let x = self.shell_pill.take()?;
        Some(self.tab_index_at(tabs_len, x))
    }

    pub(crate) fn set_suppress_click(&mut self, suppress: bool) {
        self.suppress_click = suppress;
    }

    /// Whether the click that ends this press is to be ignored (and forgets it).
    pub(crate) fn take_suppress_click(&mut self) -> bool {
        std::mem::take(&mut self.suppress_click)
    }

    pub(crate) fn spring(&self) -> Option<Spring> {
        self.spring
    }

    pub(crate) fn set_spring(&mut self, spring: Option<Spring>) {
        self.spring = spring;
    }

    /// Index of the gap at window x `x` (dropping tabs from another window), in tab indices.
    pub(crate) fn tab_index_at(&self, tabs_len: usize, x: f32) -> usize {
        (self.frame.units.iter()).find(|u| x < (u.x0 + u.x1) / 2.0).map_or(tabs_len, |u| u.first_tab)
    }

    /// Where dragged tabs would land in the bar (window x of the gap), for the insertion marker.
    pub(crate) fn insertion_marker(&self) -> Option<f32> {
        let drag = self.drag.as_ref().filter(|d| !d.detached() && self.frame.onto.is_none())?;
        let units = &self.frame.units;
        let k = drag::insertion(units, drag.probe(self.frame.strip));
        let end = units.last().map_or(self.frame.strip.left, |u| u.x1);
        Some(units.get(k).map_or(end, |u| u.x0))
    }

    /// Where a single tab dragged in the bar would land (its group's color is shown on the ghost before the drop);
    /// `None` when no single tab is dragged in the bar.
    pub(crate) fn landing<'s>(&self, strip: &'s TabStrip) -> Option<Landing<'s>> {
        let drag = self.drag.as_ref().filter(|d| d.group().is_none() && !d.detached())?;
        if self.frame.onto.is_some() {
            return Some(Landing::NewGroup);
        }
        let probe = drag.probe(self.frame.strip);
        let units = &self.frame.units;
        let k = drag::insertion(units, probe);
        let group = drag::target_group(strip, drag.ids()[0], drag.ids().len(), units, k, probe);
        Some(group.and_then(|g| strip.groups().get(g)).map_or(Landing::Ungrouped, Landing::In))
    }

    /// The width of a group's tabs or a split view in the bar now (what a drag of them takes).
    pub(crate) fn tabs_width(&self, strip: &TabStrip, pairs: &SplitViews, ids: &[TabId]) -> f32 {
        bar_layout::tabs_width(strip, pairs, self.frame.tab_width, ids)
    }

    /// The width of a tab in state `pin`: a pinned tab's width, else the current tab width.
    pub(crate) fn tab_width(&self, pin: PinState) -> f32 {
        match pin {
            PinState::Pinned => m::TAB_PINNED_WIDTH,
            PinState::Unpinned => self.frame.tab_width,
        }
    }
}
