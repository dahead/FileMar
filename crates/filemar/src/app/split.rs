//! The split view in the window (Ctrl+Shift+D, like Firefox and Chrome): the active tab and its other half shown
//! side by side with a splitter between them; each half is a full tab with its own list and shells. The active tab
//! is the focused half: commands and keys act on it, an accent line marks it, a press in the other half focuses
//! that one first. F7 / F8 copy / move the selection to the other half's folder.

use super::Root;
use crate::list::FileList;
use crate::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, Context, CursorStyle, Entity, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Pixels, Point, Styled as _, Window, canvas, div, prelude::FluentBuilder as _, px, relative,
};
use std::path::PathBuf;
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
    /// A dragged tab is over an edge of the list area: `Some(true)` the right one.
    edge: Option<bool>,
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

    /// The edge of the list area window point (`x`, `y`) is over: `Some(true)` the right one, `Some(false)` the
    /// left one.
    pub(super) fn edge_at(&self, x: f32, y: f32) -> Option<bool> {
        let b = self.area.get();
        let (left, top) = (f32::from(b.origin.x), f32::from(b.origin.y));
        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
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

    /// Marks the edge a dragged tab is over (`None`: none) and redraws when it changed.
    pub(super) fn set_edge(&mut self, edge: Option<bool>, cx: &mut Context<Root>) {
        if self.edge != edge {
            self.edge = edge;
            cx.notify();
        }
    }

    /// The edge a dragged tab was over, forgotten.
    pub(super) fn take_edge(&mut self) -> Option<bool> {
        self.edge.take()
    }

    /// The half of the list area a tab dropped now would fill.
    pub(super) fn edge_preview(&self, p: &Palette) -> Option<AnyElement> {
        let right = self.edge?;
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
}

impl Root {
    /// Frees a pointer the first-person view captured when no list on screen holds it any more (another tab came to
    /// the front or the tab closed): the hidden list does not paint, so it cannot free it itself.
    pub(super) fn release_stray_pointer(&self, window: &mut Window, cx: &Context<Self>) {
        if window.is_pointer_locked() && !self.shown_lists().any(|l| l.read(cx).holds_pointer()) {
            window.unlock_pointer();
        }
    }

    /// The lists on screen: the active tab's and its other half's.
    pub(crate) fn shown_lists(&self) -> impl Iterator<Item = &Entity<FileList>> {
        let partner = self.tabs.other_half().and_then(|i| self.tabs.strip().tabs()[i].content().list());
        self.tabs.strip().active_tab().content().list().into_iter().chain(partner)
    }

    /// The list commands act on: the active tab's (the focused half of a split view).
    pub(crate) fn active_list(&self) -> Option<Entity<FileList>> {
        self.tabs.strip().active_tab().content().list().cloned()
    }

    /// The other half's folder (target of Copy / Move to the other half, F7 / F8); `None` when it cannot take items.
    pub(super) fn other_half_folder(&self) -> Option<PathBuf> {
        let other = self.tabs.other_half()?;
        self.tabs.strip().tabs()[other].drop_folder()
    }

    /// Ctrl+Shift+D: splits the active tab (the new half opens in the same folder and gets the focus) or ends its
    /// split view (both tabs stay, side by side).
    pub(super) fn toggle_split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.tabs.strip().active();
        if self.tabs.splits().partner(self.tabs.strip().tabs(), active).is_some() {
            self.tabs.separate(active);
        } else {
            let folder = self.tabs.strip().active_tab().path().to_path_buf();
            self.tabs.split(active, folder);
        }
        self.activate_tab(self.tabs.strip().active(), window, cx);
        crate::window_list::schedule_save(cx);
    }

    /// Focuses half `index` of the shown split view (a press in it, Tab, F6).
    pub(super) fn focus_half(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index != self.tabs.strip().active() {
            self.activate_tab(index, window, cx);
        }
    }

    /// Which half of the shown split view tab `id` is (`Some(true)`: the right one).
    pub(super) fn half_of(&self, id: u64) -> Option<bool> {
        let (left, right) = self.tabs.splits().pair_of(self.tabs.strip().tabs(), self.tabs.strip().active())?;
        [(left, false), (right, true)]
            .into_iter()
            .find(|&(i, _)| self.tabs.strip().tabs()[i].id() == id)
            .map(|(_, r)| r)
    }

    /// The content of the list area: the active tab's list with its shells, or both halves of its split view.
    pub(super) fn content_area(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.tabs.strip().active();
        // The focused half draws its selection in the accent color, the other half in gray.
        if let Some(list) = self.tabs.strip().active_tab().content().list() {
            list.update(cx, |l, cx| l.set_inactive(false, cx));
        }
        if let Some(list) = self.tabs.other_half().and_then(|i| self.tabs.strip().tabs()[i].content().list().cloned()) {
            list.update(cx, |l, cx| l.set_inactive(true, cx));
        }
        let Some((left, right)) = self.tabs.splits().pair_of(self.tabs.strip().tabs(), active) else {
            return self.half(active, p, window, cx);
        };
        let ratio = self.tabs.splits().ratio(self.tabs.strip().tabs(), active);
        let dragging = self.split.drag.is_some();
        let measured = self.split.row.clone();
        let left_half = self.half(left, p, window, cx);
        let right_half = self.half(right, p, window, cx);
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
                cx.listener(move |root, e: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    root.split.drag = Some((f32::from(e.position.x), ratio));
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
                d.child(crate::widgets::drag::tracker(cx, Self::split_drag_move, |root, _, cx| root.split.end_drag(cx)))
            })
            .into_any_element()
    }

    /// Tab `index` as one half: in a split view its header line, then its list with its shells; a press in it
    /// focuses it, the focused half has the accent line at its top.
    fn half(&mut self, index: usize, p: &'static Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tab = &self.tabs.strip().tabs()[index];
        let id = tab.id();
        let split = self.tabs.splits().partner(self.tabs.strip().tabs(), index).is_some();
        let list: AnyElement = match (tab.content().list().cloned(), tab.content().jobs().cloned()) {
            (Some(list), _) => list.into_any_element(),
            (None, Some(jobs)) => jobs.into_any_element(),
            (None, None) => div().into_any_element(),
        };
        let marked = split && index == self.tabs.strip().active();
        let content = self.tab_area(index, list, p, window, cx);
        let header = split.then(|| self.half_header(index, marked, p, cx));
        div()
            .id(("half", id))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .capture_any_mouse_down(cx.listener(move |root, _, window, cx| {
                if let Some(i) = root.tabs.strip().position_of(id) {
                    root.focus_half(i, window, cx);
                }
            }))
            .children(header)
            .child(div().flex_1().min_h_0().child(content))
            .when(marked, |d| d.child(accent_line(p)))
            .into_any_element()
    }

    fn split_drag_move(&mut self, pos: Point<Pixels>, _: &mut Window, cx: &mut Context<Self>) {
        let Some(ratio) = self.split.dragged_ratio(f32::from(pos.x)) else { return };
        self.tabs.set_split_ratio(self.tabs.strip().active(), ratio);
        cx.notify();
    }
}

/// The 2-point accent line at the top of the focused half.
fn accent_line(p: &Palette) -> gpui::Div {
    div().absolute().top_0().left_0().right_0().h(px(m::FOCUS_LINE)).bg(p.accent)
}
