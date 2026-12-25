//! The split view in the window (Ctrl+Shift+D, like Firefox and Chrome): the active tab and its other half shown
//! side by side with a splitter between them; each half is a full tab with its own list and shells. The active tab
//! is the focused half: commands and keys act on it, an accent line marks it, a press in the other half focuses
//! that one first. F7 / F8 copy / move the selection to the other half's folder.

use super::Root;
use super::part::{OwnTabs, WinCx};
use super::workspace;
use crate::tabs::{Half, TabKind, Tabs};
use filemar_core::session::SplitRatio;
use filemar_ui_base::theme::look::EffectMark;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, Context, CursorStyle, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels,
    Point, Styled as _, canvas, div, prelude::FluentBuilder as _, px, relative,
};
use std::rc::Rc;

/// Window state of the split view: the splitter drag and the width of the row the halves share.
#[derive(Default)]
pub(super) struct SplitUi {
    /// The splitter is dragged: pointer x and the left half's share when it started.
    drag: Option<(f32, f32)>,
    /// Width of the row both halves share (measured while drawing).
    row: Rc<std::cell::Cell<f32>>,
    /// Bounds of the list area in window points (measured while drawing).
    area: Rc<std::cell::Cell<gpui::Bounds<Pixels>>>,
    /// A dragged tab is over the edge of this half of the list area.
    edge: Option<Half>,
}

/// Share of the list area's width at either edge that pairs a dropped tab.
const EDGE_SHARE: f32 = 0.3;

impl SplitUi {
    /// Width of the row both halves share, as measured while drawing (0 before the first split view was drawn).
    pub(super) fn row_width(&self) -> f32 {
        self.row.get()
    }

    /// An element over the list area that measures it while drawing.
    pub(super) fn area_probe(&self) -> impl IntoElement + use<> {
        let area = self.area.clone();
        canvas(move |b, _, _| area.set(b), |_, _, _, _| {}).absolute().inset_0()
    }

    /// The half of the list area whose edge window point (`x`, `y`) is over.
    pub(super) fn edge_at(&self, x: f32, y: f32) -> Option<Half> {
        let b = self.area.get();
        let (left, top) = (f32::from(b.origin.x), f32::from(b.origin.y));
        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
        if w <= 0.0 || x < left || x >= left + w || y < top || y >= top + h {
            return None;
        }
        let zone = w * EDGE_SHARE;
        if x < left + zone {
            Some(Half::Left)
        } else if x >= left + w - zone {
            Some(Half::Right)
        } else {
            None
        }
    }

    /// Marks the edge a dragged tab is over (`None`: none) and redraws when it changed.
    pub(super) fn set_edge(&mut self, edge: Option<Half>, cx: &mut Context<Root>) {
        if self.edge != edge {
            self.edge = edge;
            cx.notify();
        }
    }

    /// The edge a dragged tab was over, forgotten.
    pub(super) fn take_edge(&mut self) -> Option<Half> {
        self.edge.take()
    }

    /// The half of the list area a tab dropped now would fill.
    pub(super) fn edge_preview(&self, p: &Palette) -> Option<AnyElement> {
        let half = self.edge?;
        let fill = gpui::Rgba { a: 0.14, ..p.accent };
        let preview = div()
            .absolute()
            .top(px(4.0))
            .bottom(px(4.0))
            .w(relative(0.5))
            .map(|d| match half {
                Half::Left => d.left(px(4.0)),
                Half::Right => d.right(px(4.0)),
            })
            .rounded(px(p.look.sizes().radii.panel))
            .bg(fill)
            .border_2()
            .border_color(p.accent);
        Some(preview.into_any_element())
    }

    /// The left half's share while the splitter is dragged with the pointer at `x` (`None`: not dragged).
    fn dragged_ratio(&self, x: f32) -> Option<f32> {
        let (x0, ratio0) = self.drag?;
        let row = self.row.get().max(1.0);
        let ratio = ratio0 + (x - x0) / row;
        let min = (m::SPLIT_MIN_WIDTH / row).min(0.5);
        Some(ratio.clamp(min, 1.0 - min))
    }

    fn end_drag(&mut self, cx: &mut Context<Root>) {
        self.drag = None;
        crate::window_list::schedule_save(cx);
        cx.notify();
    }

    /// The splitter follows the pointer at `pos`.
    fn drag_move(&mut self, tabs: &mut Tabs, pos: Point<Pixels>, cx: &mut Context<Root>) {
        let Some(ratio) = self.dragged_ratio(f32::from(pos.x)) else { return };
        tabs.set_split_ratio(tabs.strip().active(), SplitRatio::new(ratio));
        cx.notify();
    }

    /// The content of the list area: the active tab's list with its shells, or both halves of its split view.
    pub(super) fn render(&self, tabs: &Tabs, p: &'static Palette, wcx: &mut WinCx<'_, '_, OwnTabs>) -> AnyElement {
        let active = tabs.strip().active();
        // The focused half draws its selection in the accent color, the other half in gray.
        if let Some(list) = tabs.strip().active_tab().content().list() {
            list.update(wcx.cx, |l, cx| l.set_inactive(false, cx));
        }
        if let Some(list) = tabs.other_half().and_then(|i| tabs.strip().tabs()[i].content().list().cloned()) {
            list.update(wcx.cx, |l, cx| l.set_inactive(true, cx));
        }
        let Some((left, right)) = tabs.splits().pair_of(tabs.strip().tabs(), active) else {
            return half(tabs, active, p, wcx);
        };
        let ratio = tabs.splits().ratio(tabs.strip().tabs(), active).get();
        let dragging = self.drag.is_some();
        let measured = self.row.clone();
        let left_half = half(tabs, left, p, wcx);
        let right_half = half(tabs, right, p, wcx);
        let splitter = div()
            .id("split_splitter")
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(-m::SPLITTER_GRIP / 2.0))
            .w(px(m::SPLITTER_GRIP))
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(
                MouseButton::Left,
                wcx.cx.listener(move |root, e: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let x = f32::from(e.position.x);
                    root.with_part(workspace::at, window, cx, |w, _| w.split.drag = Some((x, ratio)));
                }),
            );
        div()
            .relative()
            .size_full()
            .flex()
            .flex_row()
            .child(div().flex_none().h_full().w(relative(ratio)).child(left_half))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .border_l_1()
                    .border_color(if dragging { p.accent } else { p.divider })
                    .child(right_half)
                    .child(splitter),
            )
            .child(canvas(move |b, _, _| measured.set(f32::from(b.size.width)), |_, _, _, _| {}).absolute().inset_0())
            .when(dragging, |d| {
                d.child(crate::widgets::drag::tracker(
                    wcx.cx,
                    |root, pos, window, cx| {
                        root.with_part(workspace::at, window, cx, |w, wcx| w.split.drag_move(&mut w.tabs, pos, wcx.cx))
                    },
                    |root, window, cx| root.with_part(workspace::at, window, cx, |w, wcx| w.split.end_drag(wcx.cx)),
                ))
            })
            .into_any_element()
    }
}

impl Root {
    /// The lists on screen: the active tab's and its other half's (the process level's question, for the watcher).
    pub(crate) fn shown_lists(&self) -> impl Iterator<Item = &gpui::Entity<crate::list::FileList>> {
        self.workspace.tabs.shown_lists()
    }
}

/// Tab `index` as one half: in a split view its header line, then its list with its shells; a press in it focuses
/// it, the focused half has the accent line at its top.
fn half(tabs: &Tabs, index: usize, p: &'static Palette, wcx: &mut WinCx<'_, '_, OwnTabs>) -> AnyElement {
    let tab = &tabs.strip().tabs()[index];
    let id = tab.id();
    let split = tabs.splits().partner(tabs.strip().tabs(), index).is_some();
    let list: AnyElement = match tab.kind() {
        TabKind::Folder => tab.content().pane().cloned().map(IntoElement::into_any_element),
        TabKind::Jobs => tab.content().jobs().cloned().map(IntoElement::into_any_element),
        TabKind::Shells => None,
    }
    .unwrap_or_else(|| div().into_any_element());
    let marked = split && index == tabs.strip().active();
    let content = super::terminal::tab_area(tabs, index, list, p, wcx);
    let header = split.then(|| super::half_header::half_header(tabs, index, marked, p, wcx.cx));
    div()
        .id(("half", id.get()))
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .capture_any_mouse_down(wcx.cx.listener(move |root, _, window, cx| {
            root.with_part(workspace::at, window, cx, |w, wcx| {
                if let Some(i) = w.tabs.strip().position_of(id) {
                    w.focus_half(i, wcx);
                }
            });
        }))
        .children(header)
        .child(div().flex_1().min_h_0().child(content))
        .when(marked && p.look.sizes().in_effect == EffectMark::Accent, |d| d.child(accent_line(p)))
        .into_any_element()
}

/// The 2-point accent line at the top of the focused half.
fn accent_line(p: &Palette) -> gpui::Div {
    div().absolute().top_0().left_0().right_0().h(px(m::FOCUS_LINE)).bg(p.accent)
}
