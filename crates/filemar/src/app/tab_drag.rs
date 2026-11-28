//! Following a tab drag: window-level pointer listeners (the pointer may leave the bar and the window while the
//! button is held), the dragged ghost drawn above everything, Esc cancels, and the end of the drag – in the bar,
//! onto another window, out into a new window, or every tab merging into another window. The sidebar's width is
//! dragged through the same listeners.

use super::Root;
use crate::shared::Shared;
use crate::tabs::bar::{self, Kind};
use crate::tabs::drag::{DRAG_THRESHOLD, Drag, DragEnd};
use crate::tabs::menu::{BarAction, rgb};
use crate::tabs::paint;
use crate::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, Context, DispatchPhase, FileDropEvent, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent,
    ParentElement as _, Styled as _, Window, canvas, div, point, px,
};

impl Root {
    /// Whether a press on a tab, a tab drag or a sidebar resize follows the pointer.
    fn follows_pointer(&self) -> bool {
        self.tabs.bar.pending.is_some() || self.tabs.bar.drag.is_some() || self.chrome.sidebar.resizing
    }

    /// An invisible element whose paint registers the window-level pointer listeners while needed.
    pub(super) fn pointer_tracker(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.follows_pointer() {
            return None;
        }
        let weak = cx.weak_entity();
        let tracker = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let moved = weak.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = moved.update(cx, |root, cx| root.pointer_moved(e, window, cx));
                    }
                });
                let released = weak.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        let _ = released.update(cx, |root, cx| root.pointer_released(window, cx));
                    }
                });
                // The system carried the drag out of the window (Wayland) and ended it.
                let ended = weak.clone();
                window.on_mouse_event(move |e: &FileDropEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && matches!(e, FileDropEvent::Ended) {
                        let _ = ended.update(cx, |root, cx| root.system_drag_ended(window, cx));
                    }
                });
            },
        );
        Some(tracker.absolute().size_0().into_any_element())
    }

    fn pointer_moved(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.pointer_released(window, cx);
            return;
        }
        let pos = point(f32::from(e.position.x), f32::from(e.position.y));
        if self.chrome.sidebar.resizing {
            let max = (f32::from(window.viewport_size().width) - 200.0).max(m::SIDEBAR_MIN_WIDTH);
            self.chrome.sidebar_width = pos.x.clamp(m::SIDEBAR_MIN_WIDTH, max.min(600.0));
            cx.notify();
            return;
        }
        if let Some(pending) = &self.tabs.bar.pending {
            let d = (pos.x - pending.origin.x).hypot(pos.y - pending.origin.y);
            if d >= DRAG_THRESHOLD
                && let Some(pending) = self.tabs.bar.pending.take()
            {
                self.tabs.bar.drag = Some(Drag::start(pending, pos));
            }
        }
        let size = window.viewport_size();
        let strip = self.tabs.bar.strip;
        if let Some(drag) = &mut self.tabs.bar.drag {
            drag.moved(pos, strip, (f32::from(size.width), f32::from(size.height)));
            self.detached_hover(window, cx);
            self.edge_drop_moved(cx);
            cx.notify();
        }
    }

    fn pointer_released(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.bar.pending = None;
        if std::mem::take(&mut self.chrome.sidebar.resizing) {
            windows_dirty(cx);
            cx.notify();
            return;
        }
        if self.edge_drop_release(window, cx) {
            self.tabs.bar.suppress_click = true;
            self.clear_hover_target(cx);
            cx.notify();
            return;
        }
        let Some(end) = self.tabs.release_drag() else { return };
        self.tabs.bar.suppress_click = true;
        match end {
            DragEnd::InBar => self.activate_tab(self.tabs.active, window, cx),
            DragEnd::NewGroup(group) => {
                self.activate_tab(self.tabs.active, window, cx);
                self.bar_action(BarAction::NameGroup { group, new: true }, window, cx);
            }
            DragEnd::Detach { ids, pointer } => self.bar_action(BarAction::Detach { ids, pointer }, window, cx),
            DragEnd::MergeWindow(pointer) => self.bar_action(BarAction::MergeWindow(pointer), window, cx),
        }
        self.clear_hover_target(cx);
        cx.notify();
    }

    /// Esc during a drag: the tabs stay where they were.
    pub(super) fn cancel_drag(&mut self, cx: &mut Context<Self>) -> bool {
        self.tabs.bar.pending = None;
        self.split.take_edge();
        if self.tabs.bar.drag.take().is_none() {
            return false;
        }
        self.clear_hover_target(cx);
        cx.notify();
        true
    }

    /// A tab drag ended (dropped, cancelled, taken): no window shows its gap any more, also not one of another
    /// process (a drop on that one already told it).
    pub(super) fn clear_hover_target(&mut self, cx: &mut Context<Self>) {
        crate::runner::hover_peer(None, 0, cx);
        if let Some(old) = self.chrome.hover_target.take() {
            cx.defer(move |cx| {
                let _ = old.update(cx, |root, _, cx| root.tab_hover(None, cx));
            });
        }
    }

    /// The dragged tabs under the pointer (in the bar, or floating when detached); none while the pointer is outside
    /// the window (there the system may carry the drag, and the window would show a stale ghost at its edge).
    pub(super) fn drag_ghost(&self, p: &'static Palette, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let drag = self.tabs.bar.drag.as_ref()?;
        let size = window.viewport_size();
        let (x, y) = (drag.pointer.x, drag.pointer.y);
        if x < 0.0 || y < 0.0 || x >= f32::from(size.width) || y >= f32::from(size.height) {
            return None;
        }
        let scale = window.scale_factor();
        let bar = &self.tabs.bar;
        let height = bar.strip.bottom - bar.strip.top - m::TAB_TOP_GAP;
        let settings = &Shared::get(cx).settings;
        // A single tab in the bar shows the group it would land in, so joining or leaving a group is visible before
        // the drop; group members and detached tabs keep their own group.
        let target = bar::ghost_target_group(&self.tabs).map(|g| g.map(|g| rgb(g.color)));
        let mut layer =
            div().absolute().inset_0().opacity(if drag.detached || bar.onto.is_some() { 0.75 } else { 1.0 });
        let left = bar.ghost.first().map_or(0.0, |g| g.x);
        let mut right = left;
        let mut line = None;
        // A dragged split view keeps its container.
        if let Some(first) = bar.ghost.first().filter(|g| matches!(g.kind, Kind::Pair(_))) {
            let end = bar.ghost.iter().map(|g| g.x + g.w).fold(first.x, f32::max);
            let container = paint::pair_container(end - first.x, height, p);
            layer = layer.child(div().absolute().left(px(first.x)).top(px(first.y)).child(container));
        }
        for g in &bar.ghost {
            let el = match g.kind {
                Kind::Pair(left) => {
                    let shown = self
                        .tabs
                        .pair_of(left)
                        .and_then(|(l, r)| [l, r].contains(&self.tabs.active).then_some(self.tabs.active == r));
                    paint::pair_handle(g.w, height, shown, true, p)
                }
                Kind::Chip(i) => {
                    line = Some(rgb(self.tabs.groups[i].color));
                    paint::chip(&self.tabs.groups[i], drag.ids.len(), true, g.w, height)
                }
                Kind::Tab(i) => {
                    let group = target.unwrap_or_else(|| self.tabs.group_of(i).map(|g| rgb(g.color)));
                    line = line.or(group);
                    let tab = &self.tabs.tabs[i];
                    let px = (m::ICON_SMALL * scale).round() as u32;
                    // The icon the tab shows in the bar (a drive's, Documents'), already in the cache.
                    let color = paint::folder_color(tab, settings);
                    let place = super::sidebar::path_place(tab.path(), color, cx);
                    let icon = cx
                        .try_global::<crate::icons::Icons>()
                        .and_then(|icons| icons.ready_path_icon(place, tab.path(), color, px));
                    let look = paint::TabLook {
                        active: i == self.tabs.active,
                        hovered: false,
                        drop_target: false,
                        group,
                        separator: false,
                        loading: false,
                        icon,
                        shell: tab.terms.shell_tab,
                        glyph: tab.glyph(),
                        title: tab.title(cx).into_owned().into(),
                    };
                    paint::tab(&self.tabs.tabs[i], &look, g.w, height, p, settings)
                }
            };
            right = right.max(g.x + g.w);
            layer = layer.child(div().absolute().left(px(g.x)).top(px(g.y)).child(el));
        }
        if let (Some(color), Some(first)) = (line, bar.ghost.first()) {
            layer = layer.children(paint::group_line(left, right, first.y, color));
        }
        Some(gpui::deferred(layer).with_priority(3).into_any_element())
    }
}

fn windows_dirty(cx: &mut Context<Root>) {
    crate::windows::session::schedule_save(cx);
}
