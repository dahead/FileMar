//! Mouse and keyboard in the space views. A click on a bar selects it (Ctrl toggles, Shift adds) and a drag from it
//! drags the selection; a click on the free ground lets the selection go. A double click on a folder browses there
//! (the chart glides into it), on the top row goes up, on a file opens it; a middle click opens a folder in a new
//! tab, a right click opens the context menu of the bar (selected first) or of the shown folder. Ctrl+wheel zooms
//! along the icicle's rows around the pointer, the wheel pans the zoomed rows; over the sunburst's side list the
//! wheel scrolls it, and a click on an arc shows that folder there. The arrows walk the bars: ←/→ the neighbors in
//! a row, ↑ the folder above (not above the top row), ↓ the largest child; Shift adds to the selection.

use super::{Space, SpaceLayout};
use crate::model::{Piece, Span};
use crate::theme as ts;
use filemar_core::keys::Key;
use filemar_fs::listing::SelectGesture;
use filemar_fs::usage::{NodeKind, UsageId};
use filemar_ui_base::geom::V2;
use filemar_ui_base::keys::Pressed;
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ListRequest, ViewMut};
use filemar_view::view_mouse::{RowsMove, ViewMouse};
use gpui::{
    App, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta, ScrollWheelEvent, Window,
};

/// GPUI reports a wheel notch as 3 lines.
const LINES_PER_NOTCH: f32 = 3.0;
/// Touchpad travel (pixels) that zooms as much as one wheel notch.
const PIXELS_PER_NOTCH: f32 = 50.0;

/// The left button held down: on the free ground without Ctrl, a click lets the selection go.
#[derive(Clone, Copy)]
pub(super) struct Press {
    clears: bool,
}

impl Space {
    /// A double click on `node`: the top row goes up, a folder is browsed to, a file opened (one of the list's
    /// items as the list opens it, a deeper one as a picked item).
    fn open(&mut self, vcx: &mut ViewMut<'_>, node: UsageId) {
        if node == self.framing.focus() {
            return vcx.request(ListRequest::GoUp);
        }
        let Some(items) = self.items_now(&vcx.read()) else { return };
        if items.get(node.index()).is_none_or(Option::is_none)
            && self.is_folder(node)
            && let Some(place) = self.place(&vcx.read(), node)
        {
            return vcx.request(ListRequest::Navigate { place, reselect: None });
        }
        self.select(vcx, node, SelectGesture::Only);
        vcx.request(ListRequest::OpenSelected);
    }

    /// Keys of the space views; returns whether the key was used.
    pub(crate) fn key_pressed(&mut self, vcx: &mut ViewMut<'_>, ks: &Keystroke) -> bool {
        let Some(tree) = self.slot.model().cloned() else { return false };
        let mods = ks.modifiers;
        if mods.alt || mods.control || mods.platform {
            return false;
        }
        self.sync_items(vcx);
        let focus = self.framing.focus();
        let cur = self.picks.cursor().filter(|&n| crate::model::is_below(&tree, n, focus)).unwrap_or(focus);
        let selectable = |n: &UsageId| !matches!(tree[*n].kind, NodeKind::SmallerFiles);
        let next = match Key::of(ks) {
            Some(Key::ArrowLeft | Key::ArrowRight) if cur != focus => {
                let siblings = &tree[tree[cur].parent.unwrap_or(UsageId::ROOT)].children;
                let at = siblings.iter().position(|&c| c == cur).unwrap_or(0);
                let mut it: Box<dyn Iterator<Item = &UsageId>> = if Key::of(ks) == Some(Key::ArrowRight) {
                    Box::new(siblings[at + 1..].iter())
                } else {
                    Box::new(siblings[..at].iter().rev())
                };
                it.find(|n| selectable(n)).copied()
            }
            Some(Key::ArrowUp) if cur != focus => tree[cur].parent,
            Some(Key::ArrowDown) => tree[cur].children.iter().copied().find(|n| selectable(n)),
            Some(Key::Escape) => {
                if self.drop_picks() {
                    vcx.notify();
                }
                return false;
            }
            Some(Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp) => None,
            _ => return false,
        };
        if let Some(n) = next {
            self.select(vcx, n, if mods.shift { SelectGesture::Add } else { SelectGesture::Only });
            match SpaceLayout::of(vcx.core.mode()) {
                Some(SpaceLayout::Sunburst) => self.sun_list_follow(Piece::Node(n)),
                Some(SpaceLayout::Icicle | SpaceLayout::Treemap) | None => {}
            }
            self.reveal(n);
            vcx.core.viewport_mut().set_keyboard_focus(true);
            vcx.notify();
        }
        true
    }

    /// Zooms out along the rows where `node` lies outside the zoomed part.
    fn reveal(&mut self, node: UsageId) {
        let Some(tree) = self.slot.model().cloned() else { return };
        let (shown, of) = (self.framing.window(), tree.spans().window(node));
        if !shown.holds(of) {
            self.framing.clamp_window(tree.spans(), Span::around(of.mid(), shown.width().max(of.width())));
        }
    }
}

impl ViewMouse for Space {
    fn mouse_down(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, _: &mut Window, _: &mut App) {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        vcx.core.viewport_mut().set_keyboard_focus(false);
        vcx.request(ListRequest::EndTypeAhead);
        self.sync_items(vcx);
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        let hit = self.hit(p);
        let node = hit.and_then(|h| h.node()).filter(|&n| self.selectable(n));
        // A click on an arc of the sunburst shows that folder (or the clicked file's) in the side list.
        if let Some(h) = hit.filter(|h| h.arc().is_some() && e.button == MouseButton::Left) {
            self.sun_list_follow(h.piece());
        }
        match (e.button, node) {
            (MouseButton::Left, Some(n)) if e.click_count == 2 && !command && !mods.shift => {
                self.open(vcx, n);
            }
            (MouseButton::Left, _) if e.click_count == 2 => {}
            (MouseButton::Left, Some(n)) => {
                let gesture = match (command, mods.shift) {
                    (true, _) => SelectGesture::Toggle,
                    (false, true) => SelectGesture::Add,
                    (false, false) => SelectGesture::Only,
                };
                self.select(vcx, n, gesture);
                vcx.core.pointer_mut().drag_armed = self.selected(&vcx.read(), n);
                self.drops.set_press(Some(Press { clears: false }));
            }
            (MouseButton::Left, None) => self.drops.set_press(Some(Press { clears: !command })),
            (MouseButton::Middle, Some(n)) => {
                if let Some(place) = self.place(&vcx.read(), n).filter(|_| self.is_folder(n)) {
                    vcx.emit(ViewEvent::OpenInNewTab(place));
                }
            }
            (MouseButton::Right, Some(n)) => {
                if !self.selected(&vcx.read(), n) {
                    self.select(vcx, n, SelectGesture::Only);
                }
                self.picks.set_cursor(Some(n));
                vcx.emit(ViewEvent::ContextMenu(p.to_point()));
            }
            (MouseButton::Right, None) => {
                self.clear_selection(vcx);
                vcx.emit(ViewEvent::ContextMenu(p.to_point()));
            }
            _ => {}
        }
        vcx.notify();
    }

    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, _: &mut App) -> Option<RowsMove> {
        let p = V2::from_point(e.position);
        vcx.core.pointer_mut().pos = p;
        if self.drops.pressing() && e.pressed_button != Some(MouseButton::Left) {
            self.drops.set_press(None);
        }
        let hit = if over { self.hit(p) } else { None };
        let hovered = hit.and_then(|h| h.node());
        if hovered != self.hover.hovered() || hit.is_some() || self.hover.tip().is_some() {
            // A new bar lights up, or the tooltip (also a tail's) waits for the pointer to rest.
            vcx.notify();
        }
        None
    }

    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, e: &MouseUpEvent, _: &mut App) -> bool {
        if e.button != MouseButton::Left {
            return false;
        }
        vcx.core.pointer_mut().drag_armed = false;
        if self.drops.take_press().is_some_and(|p| p.clears) {
            self.clear_selection(vcx);
            vcx.notify();
        }
        false
    }

    fn wheel(&mut self, vcx: &mut ViewMut<'_>, e: &ScrollWheelEvent, cx: &mut App) -> bool {
        let p = V2::from_point(e.position);
        match SpaceLayout::of(vcx.core.mode()) {
            Some(SpaceLayout::Icicle) => {}
            Some(SpaceLayout::Sunburst) => {
                // The user's lines per wheel notch, as rows of the side list.
                let rows = vcx.host().prefs(cx).scroll_lines.get() as f32;
                let dy = match e.delta {
                    ScrollDelta::Lines(d) => d.y / LINES_PER_NOTCH * rows * ts::LIST_ROW,
                    ScrollDelta::Pixels(d) => f32::from(d.y),
                };
                if self.sun_list_wheel(p, dy) {
                    vcx.notify();
                }
                return false;
            }
            Some(SpaceLayout::Treemap) | None => return false,
        }
        if e.modifiers.control || e.modifiers.platform {
            let notches = match e.delta {
                ScrollDelta::Lines(d) => d.y / LINES_PER_NOTCH,
                ScrollDelta::Pixels(d) => f32::from(d.y) / PIXELS_PER_NOTCH,
            };
            if notches != 0.0 {
                self.zoom_at(ts::ZOOM_STEP.powf(f64::from(notches)), p.x);
                vcx.notify();
            }
            return false;
        }
        let (dx, dy) = match e.delta {
            ScrollDelta::Lines(d) => (d.x * ts::WHEEL_STEP / LINES_PER_NOTCH, d.y * ts::WHEEL_STEP / LINES_PER_NOTCH),
            ScrollDelta::Pixels(d) => (f32::from(d.x), f32::from(d.y)),
        };
        let d = if dx != 0.0 { dx } else { dy };
        if d != 0.0 {
            self.pan(d);
            vcx.notify();
        }
        false
    }
}
