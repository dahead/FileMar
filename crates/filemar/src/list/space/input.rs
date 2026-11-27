//! Mouse and keyboard in the space views. A click on a bar selects it (Ctrl toggles, Shift adds) and a drag from it
//! drags the selection; a click on the free ground lets the selection go. A double click on a folder browses there
//! (the chart glides into it), on the top row goes up, on a file opens it; a middle click opens a folder in a new
//! tab, a right click opens the context menu of the bar (selected first) or of the shown folder. Ctrl+wheel zooms
//! along the icicle's rows around the pointer, the wheel pans the zoomed rows; over the sunburst's side list the
//! wheel scrolls it, and a click on an arc shows that folder there. The arrows walk the bars: ←/→ the neighbors in
//! a row, ↑ the folder above (not above the top row), ↓ the largest child; Shift adds to the selection.

use super::super::geom::V2;
use super::super::{FileList, ListEvent};
use super::NONE;
use crate::theme::space as ts;
use filemar_core::disk_usage::NodeKind;
use filemar_core::settings::ViewMode;
use gpui::{
    Context, DispatchPhase, Hitbox, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta,
    ScrollWheelEvent, WeakEntity, Window,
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

impl FileList {
    fn space_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.core.focus, cx);
        if self.rename.is_some() {
            self.finish_rename(true, window, cx);
        }
        let p = V2::from_point(e.position);
        self.core.pointer.pos = p;
        self.core.keyboard_focus = false;
        self.type_ahead.reset();
        self.space_sync_items();
        let mods = e.modifiers;
        let command = mods.control || mods.platform;
        let hit = self.views.space.hit(p);
        let node = hit.map(|h| h.node).filter(|&n| self.space_selectable(n));
        // A click on an arc of the sunburst shows that folder (or the clicked file's) in the side list.
        if let Some(h) = hit.filter(|h| h.arc.is_some() && e.button == MouseButton::Left) {
            self.sun_list_follow(h.node, h.parent);
        }
        match (e.button, node) {
            (MouseButton::Left, Some(n)) if e.click_count == 2 && !command && !mods.shift => {
                self.space_open(n, cx);
            }
            (MouseButton::Left, _) if e.click_count == 2 => {}
            (MouseButton::Left, Some(n)) => {
                self.space_select(n, command, mods.shift);
                self.core.pointer.drag_armed = self.space_selected(n);
                self.views.space.press = Some(Press { clears: false });
            }
            (MouseButton::Left, None) => self.views.space.press = Some(Press { clears: !command }),
            (MouseButton::Middle, Some(n)) => {
                let path = match self.space_item(n) {
                    Some(item) => Some(self.item_path(item as usize)),
                    None => self.space_path(n),
                };
                if let Some(path) = path.filter(|_| self.space_is_folder(n)) {
                    cx.emit(ListEvent::OpenInNewTab(path));
                }
            }
            (MouseButton::Right, Some(n)) => {
                if !self.space_selected(n) {
                    self.space_select(n, false, false);
                }
                self.views.space.cursor = Some(n);
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            (MouseButton::Right, None) => {
                self.space_clear_selection();
                cx.emit(ListEvent::ContextMenu(p.to_point()));
            }
            _ => {}
        }
        cx.notify();
    }

    /// A double click on `node`: the top row goes up, a folder is browsed to, a file opened (one of the list's
    /// items as the list opens it, a deeper one as a picked item).
    fn space_open(&mut self, node: u32, cx: &mut Context<Self>) {
        if node == self.views.space.focus {
            return self.go_up(cx);
        }
        if self.space_item(node).is_none()
            && self.space_is_folder(node)
            && let Some(path) = self.space_path(node)
        {
            return self.navigate(path, cx);
        }
        self.space_select(node, false, false);
        self.open_selected(cx);
    }

    fn space_mouse_move(&mut self, e: &MouseMoveEvent, over: bool, cx: &mut Context<Self>) {
        let p = V2::from_point(e.position);
        self.core.pointer.pos = p;
        if self.views.space.press.is_some() && e.pressed_button != Some(MouseButton::Left) {
            self.views.space.press = None;
        }
        let hit = if over { self.views.space.hit(p) } else { None };
        let hovered = hit.map(|h| h.node).filter(|&n| n != NONE);
        if hovered != self.views.space.hovered || hit.is_some() || self.views.space.tip.is_some() {
            // A new bar lights up, or the tooltip (also a tail's) waits for the pointer to rest.
            cx.notify();
        }
    }

    fn space_mouse_up(&mut self, cx: &mut Context<Self>) {
        self.core.pointer.drag_armed = false;
        if self.views.space.press.take().is_some_and(|p| p.clears) {
            self.space_clear_selection();
            cx.notify();
        }
    }

    fn space_wheel(&mut self, e: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let p = V2::from_point(e.position);
        if self.core.mode() == ViewMode::Sunburst {
            // The user's lines per wheel notch, as rows of the side list.
            let rows = crate::shared::Shared::get(cx).settings.scroll_lines as f32;
            let dy = match e.delta {
                ScrollDelta::Lines(d) => d.y / LINES_PER_NOTCH * rows * ts::LIST_ROW,
                ScrollDelta::Pixels(d) => f32::from(d.y),
            };
            if self.sun_list_wheel(p, dy) {
                cx.notify();
            }
            return;
        }
        if self.core.mode() != ViewMode::Icicle {
            return;
        }
        if e.modifiers.control || e.modifiers.platform {
            let notches = match e.delta {
                ScrollDelta::Lines(d) => d.y / LINES_PER_NOTCH,
                ScrollDelta::Pixels(d) => f32::from(d.y) / PIXELS_PER_NOTCH,
            };
            if notches != 0.0 {
                self.views.space.zoom_at(ts::ZOOM_STEP.powf(f64::from(notches)), p.x);
                cx.notify();
            }
            return;
        }
        let (dx, dy) = match e.delta {
            ScrollDelta::Lines(d) => (d.x * ts::WHEEL_STEP / LINES_PER_NOTCH, d.y * ts::WHEEL_STEP / LINES_PER_NOTCH),
            ScrollDelta::Pixels(d) => (f32::from(d.x), f32::from(d.y)),
        };
        let d = if dx != 0.0 { dx } else { dy };
        if d != 0.0 {
            self.views.space.pan(d);
            cx.notify();
        }
    }

    /// Keys of the space views; returns whether the key was used.
    pub(in crate::list) fn space_key_down(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(tree) = self.views.space.tree.clone() else { return false };
        let mods = ks.modifiers;
        if mods.alt || mods.control || mods.platform {
            return false;
        }
        self.space_sync_items();
        let focus = self.views.space.focus;
        let cur = self.views.space.cursor.filter(|&n| filemar_core::space::is_below(&tree, n, focus)).unwrap_or(focus);
        let selectable = |n: &u32| tree.nodes[*n as usize].kind != NodeKind::SmallerFiles;
        let next = match ks.key.as_str() {
            "left" | "right" if cur != focus => {
                let siblings = &tree.nodes[tree.nodes[cur as usize].parent as usize].children;
                let at = siblings.iter().position(|&c| c == cur).unwrap_or(0);
                let mut it: Box<dyn Iterator<Item = &u32>> = if ks.key == "right" {
                    Box::new(siblings[at + 1..].iter())
                } else {
                    Box::new(siblings[..at].iter().rev())
                };
                it.find(|n| selectable(n)).copied()
            }
            "up" if cur != focus => Some(tree.nodes[cur as usize].parent),
            "down" => tree.nodes[cur as usize].children.iter().copied().find(|n| selectable(n)),
            "escape" => {
                if self.space_drop_picks() {
                    cx.notify();
                }
                return false;
            }
            "left" | "right" | "up" => None,
            _ => return false,
        };
        if let Some(n) = next {
            self.space_select(n, false, mods.shift);
            if self.core.mode() == ViewMode::Sunburst {
                self.sun_list_follow(n, tree.nodes[n as usize].parent);
            }
            self.space_reveal(n);
            self.core.keyboard_focus = true;
            cx.notify();
        }
        true
    }

    /// Zooms out along the rows where `node` lies outside the zoomed part.
    fn space_reveal(&mut self, node: u32) {
        let (a, b) = self.views.space.window;
        let (start, end) = filemar_core::space::icicle::window_of(&self.views.space.spans, node);
        if start < a || end > b {
            let w = (b - a).max(end - start);
            let mid = (start + end) / 2.0;
            self.views.space.clamp_window(mid - w / 2.0, mid + w / 2.0);
        }
    }
}

/// The window-level mouse listeners of a space view's frame.
pub(super) fn listen(this: WeakEntity<FileList>, hitbox: Hitbox, window: &mut Window) {
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hb.is_hovered(window) {
            return;
        }
        let _ = list.update(cx, |l, cx| l.space_mouse_down(e, window, cx));
    });
    let (list, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble {
            let over = hb.is_hovered(window);
            let _ = list.update(cx, |l, cx| l.space_mouse_move(e, over, cx));
        }
    });
    let list = this.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
            let _ = list.update(cx, |l, cx| l.space_mouse_up(cx));
        }
    });
    window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        let _ = this.update(cx, |l, cx| l.space_wheel(e, cx));
        cx.stop_propagation();
    });
}
