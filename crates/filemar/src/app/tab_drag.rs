//! Following a tab drag: window-level pointer listeners (the pointer may leave the bar and the window while the
//! button is held), the dragged ghost drawn above everything, Esc cancels, and the end of the drag – in the bar,
//! onto another window, out into a new window, or every tab merging into another window. The sidebar's width is
//! dragged through the same listeners.

use super::Root;
use super::part::{OwnTabs, WinCx, WindowRequest};
use super::window_ops::TabMoves;
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::icons::BarIcon;
use crate::tabs::bar::Landing;
use crate::tabs::drag::DragEnd;
use crate::tabs::geometry::Kind;
use crate::tabs::menu::BarAction;
use crate::tabs::paint;
use crate::tabs::{Half, Tabs};
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, App, Context, DispatchPhase, FileDropEvent, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent,
    ParentElement as _, Point, Styled as _, Window, canvas, div, px,
};
use gpui_popup::Layer;

/// An invisible element whose paint registers the window-level pointer listeners while `follows` (a press on a tab,
/// a tab drag or a resize of the navigation pane follows the pointer); they go to the window, which routes them.
pub(super) fn pointer_tracker(follows: bool, cx: &mut Context<Root>) -> Option<AnyElement> {
    if !follows {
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
                    let _ = ended.update(cx, |root, cx| {
                        root.with_part(workspace::at, window, cx, |w, wcx| w.moves().system_drag_ended(wcx))
                    });
                }
            });
        },
    );
    Some(tracker.absolute().size_0().into_any_element())
}

impl TabMoves<'_> {
    /// The pointer moved with the left button held at `pos` (window points): a pressed tab starts its drag, a dragged tab
    /// follows it.
    pub(super) fn drag_moved(&mut self, pos: Point<f32>, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let size = wcx.window.viewport_size();
        if self.tabs.bar_mut().pointer_moved(pos, size.map(f32::from)) {
            self.detached_hover(wcx);
            self.edge_moved(wcx);
            wcx.cx.notify();
        }
    }

    /// The left button was released: a pressed tab stays a click, a drag ends (in the bar, on an edge of the list area,
    /// onto another window, out into a new window, every tab merging into another window).
    pub(super) fn drag_released(&mut self, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        self.tabs.bar_mut().clear_pending();
        if self.edge_release(wcx) {
            self.tabs.bar_mut().set_suppress_click(true);
            wcx.request(WindowRequest::ClearHoverTarget);
            wcx.cx.notify();
            return;
        }
        let Some(end) = self.tabs.release_drag() else { return };
        self.tabs.bar_mut().set_suppress_click(true);
        match end {
            DragEnd::InBar => self.activate(self.tabs.strip().active(), wcx),
            DragEnd::NewGroup(group) => {
                self.activate(self.tabs.strip().active(), wcx);
                wcx.request(WindowRequest::BarActions(vec![BarAction::NameGroup {
                    group,
                    mode: crate::dialogs::DialogMode::New,
                }]));
            }
            DragEnd::Detach { ids, pointer } => {
                wcx.request(WindowRequest::BarActions(vec![BarAction::Detach { ids, pointer }]))
            }
            DragEnd::MergeWindow(pointer) => {
                wcx.request(WindowRequest::BarActions(vec![BarAction::MergeWindow(pointer)]))
            }
        }
        wcx.request(WindowRequest::ClearHoverTarget);
        wcx.cx.notify();
    }

    /// Esc during a drag: the tabs stay where they were. Returns whether a drag was cancelled.
    pub(super) fn cancel_drag(&mut self, wcx: &mut WinCx<'_, '_, OwnTabs>) -> bool {
        self.tabs.bar_mut().clear_pending();
        self.split.take_edge();
        if self.tabs.bar_mut().take_drag().is_none() {
            return false;
        }
        wcx.request(WindowRequest::ClearHoverTarget);
        wcx.cx.notify();
        true
    }
}

/// The dragged tabs under the pointer (in the bar, or floating when detached); none while the pointer is outside the
/// window (there the system may carry the drag, and the window would show a stale ghost at its edge).
pub(super) fn ghost(tabs: &Tabs, p: &'static Palette, window: &Window, cx: &App) -> Option<AnyElement> {
    let bar = tabs.bar();
    let drag = bar.drag()?;
    let size = window.viewport_size();
    let (x, y) = (drag.pointer().x, drag.pointer().y);
    if x < 0.0 || y < 0.0 || x >= f32::from(size.width) || y >= f32::from(size.height) {
        return None;
    }
    let scale = window.scale_factor();
    let frame = bar.frame();
    let height = frame.strip.bottom - frame.strip.top - m::TAB_TOP_GAP;
    let settings = SettingsStore::read(cx);
    // A single tab in the bar shows the group it would land in, so joining or leaving a group is visible before
    // the drop; group members and detached tabs keep their own group.
    let target = bar.landing(tabs.strip()).map(|landing| match landing {
        Landing::In(group) => Some(group.color.to_rgba()),
        Landing::Ungrouped | Landing::NewGroup => None,
    });
    let mut layer =
        div().absolute().inset_0().opacity(if drag.detached() || frame.onto.is_some() { 0.75 } else { 1.0 });
    let left = frame.ghost.first().map_or(0.0, |g| g.x);
    let mut right = left;
    let mut line = None;
    // A dragged split view keeps its container.
    if let Some(first) = frame.ghost.first().filter(|g| matches!(g.kind, Kind::Pair(_))) {
        let end = frame.ghost.iter().map(|g| g.x + g.w).fold(first.x, f32::max);
        let container = paint::pair_container(end - first.x, height, p);
        layer = layer.child(div().absolute().left(px(first.x)).top(px(first.y)).child(container));
    }
    for g in &frame.ghost {
        let el = match g.kind {
            Kind::Pair(left) => {
                let shown = (tabs.splits().pair_of(tabs.strip().tabs(), left))
                    .and_then(|pair| Half::of(tabs.strip().active(), pair));
                paint::pair_handle(g.w, height, shown, paint::pair_ink(true, p))
            }
            Kind::Chip(i) => {
                line = Some(tabs.strip().groups().all()[i].color.to_rgba());
                paint::chip(&tabs.strip().groups().all()[i], drag.ids().len(), true, g.w, height, p)
            }
            Kind::Tab(i) => {
                let group = target.unwrap_or_else(|| tabs.strip().group_of(i).map(|g| g.color.to_rgba()));
                line = line.or(group);
                let tab = &tabs.strip().tabs()[i];
                let px = (m::ICON_SMALL * scale).round() as u32;
                // The icon the tab shows in the bar (a drive's, Documents'), already in the cache.
                let color = paint::folder_color(tab, settings);
                let place = super::sidebar::place_icon(tab.place(), color, cx);
                let path = tab.place().to_path();
                let icon = paint::TabIcon::of(tab, false, || {
                    let icons = cx.try_global::<crate::icons::Icons>();
                    BarIcon::at_once(icons.and_then(|icons| icons.ready_path_icon(place, &path, color, px)))
                });
                let active = i == tabs.strip().active();
                let look = paint::TabLook {
                    active,
                    highlight: paint::TabHighlight::of(false, active, false),
                    group,
                    separator: false,
                    icon,
                    title: tab.title(cx).into_owned().into(),
                    end: 0.0,
                };
                paint::tab(&tabs.strip().tabs()[i], look, g.w, height, p, settings)
            }
        };
        right = right.max(g.x + g.w);
        layer = layer.child(div().absolute().left(px(g.x)).top(px(g.y)).child(el));
    }
    if let (Some(color), Some(first)) = (line, frame.ghost.first()) {
        layer = layer.children(paint::group_line(left, right, first.y, color));
    }
    // Over the window like a popup: no popup is open while a tab is dragged.
    Some(Layer::WINDOW.popup().deferred(layer).into_any_element())
}

impl Root {
    /// Routes a pointer move with the left button held (window-level listener): to the navigation pane's splitter
    /// while it is dragged, else to the workspace's tab drag.
    fn pointer_moved(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.pointer_released(window, cx);
            return;
        }
        let pos = gpui::point(f32::from(e.position.x), f32::from(e.position.y));
        if self.panes.pane().sidebar.resizing() {
            let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
            let gap = p.pane_gap() + super::frame::margin(p, window);
            self.with_part(super::nav_pane::at, window, cx, |p, wcx| p.resize_sidebar(pos.x - gap, wcx.window));
            cx.notify();
            return;
        }
        self.with_part(workspace::at, window, cx, |w, wcx| w.moves().drag_moved(pos, wcx));
    }

    /// Routes the left button's release (window-level listener): the navigation pane's splitter ends its resize, the
    /// workspace a press or a drag of tabs.
    fn pointer_released(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.with_part(super::nav_pane::at, window, cx, |p, _| p.sidebar.take_resizing()) {
            crate::window_list::schedule_save(cx);
            cx.notify();
        }
        self.with_part(workspace::at, window, cx, |w, wcx| w.moves().drag_released(wcx));
    }
}
