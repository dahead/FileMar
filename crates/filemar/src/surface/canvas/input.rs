//! The user's input on a canvas: pointer, wheel and keys go to the plugin with the hit id under the pointer; items
//! with a target are selected with a click (Ctrl adds or removes), opened with a double click and have the
//! window's context menu. Keys reach the plugin only when filemar has no shortcut for them.

use super::super::{SurfaceEvent, SurfaceView};
use super::hit;
use filemar_plugin_api::abi::{
    BUTTON_LEFT, BUTTON_MIDDLE, BUTTON_RIGHT, MODIFIER_ALT, MODIFIER_CONTROL, MODIFIER_PLATFORM, MODIFIER_SHIFT,
};
use filemar_plugin_host::client::{CanvasInput, Event};
use gpui::{
    Context, DispatchPhase, Hitbox, KeyDownEvent, KeyUpEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ScrollWheelEvent, Window, px,
};
use std::path::PathBuf;
use std::time::Duration;

/// A changed selection is told to the plugin once it rests this long.
const SELECTION_REST: Duration = Duration::from_millis(250);
/// The pixels a wheel line moves.
const LINE: f32 = 20.0;

fn modifiers(m: Modifiers) -> u32 {
    [(m.shift, MODIFIER_SHIFT), (m.control, MODIFIER_CONTROL), (m.alt, MODIFIER_ALT), (m.platform, MODIFIER_PLATFORM)]
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, bit)| bit)
        .sum()
}

fn button(b: MouseButton) -> Option<u32> {
    match b {
        MouseButton::Left => Some(BUTTON_LEFT),
        MouseButton::Right => Some(BUTTON_RIGHT),
        MouseButton::Middle => Some(BUTTON_MIDDLE),
        _ => None,
    }
}

impl SurfaceView {
    /// The window-level mouse listeners of one paint.
    pub(super) fn canvas_listeners(&mut self, hitbox: Hitbox, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let (down, up, moved, wheel) = (view.clone(), view.clone(), view.clone(), view);
        let hb = hitbox.clone();
        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && hb.is_hovered(window) {
                let _ = down.update(cx, |v, cx| v.canvas_down(e, window, cx));
            }
        });
        window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Bubble {
                let _ = up.update(cx, |v, cx| v.canvas_up(e, cx));
            }
        });
        let hb = hitbox.clone();
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble {
                let over = hb.is_hovered(window);
                let _ = moved.update(cx, |v, cx| v.canvas_move(e, over, cx));
            }
        });
        window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && hitbox.is_hovered(window) {
                let d = e.delta.pixel_delta(px(LINE));
                let _ = wheel.update(cx, |v, cx| {
                    let (x, y, hit) = v.canvas_at(e.position);
                    let modifiers = modifiers(e.modifiers);
                    let (dx, dy) = (-f32::from(d.x), -f32::from(d.y));
                    v.canvas_tell(CanvasInput::Wheel { x, y, dx, dy, modifiers, hit }, cx);
                });
                cx.stop_propagation();
            }
        });
    }

    /// `position` (window) in the canvas's coordinates, and the hit id of the topmost item there.
    fn canvas_at(&mut self, position: Point<Pixels>) -> (f32, f32, u64) {
        let pane = self.canvas();
        let (x, y) = (f32::from(position.x) - pane.origin[0], f32::from(position.y) - pane.origin[1]);
        let id = hit::topmost(&pane.hits, x, y).and_then(|a| pane.hit_of(a)).map_or(0, |h| h.id);
        (x, y, id)
    }

    /// The target of the topmost item at (x, y) that has one.
    fn canvas_target(&mut self, x: f32, y: f32) -> Option<String> {
        let pane = self.canvas();
        let area = hit::topmost(&pane.hits, x, y)?;
        pane.hit_of(area).map(|h| h.target.clone()).filter(|t| !t.is_empty())
    }

    fn canvas_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let Some(b) = button(e.button) else { return };
        let (x, y, hit) = self.canvas_at(e.position);
        self.canvas().pressed |= b;
        let ctrl = e.modifiers.control || e.modifiers.platform;
        let input = CanvasInput::PointerDown {
            x,
            y,
            button: b,
            clicks: e.click_count as u32,
            modifiers: modifiers(e.modifiers),
            hit,
        };
        self.canvas_tell(input, cx);
        self.canvas_press(b, (x, y), (e.click_count, ctrl), e.position, cx);
    }

    /// What filemar does with a press itself: selecting, opening and the context menu of items with a target.
    fn canvas_press(
        &mut self,
        b: u32,
        (x, y): (f32, f32),
        (clicks, ctrl): (usize, bool),
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let target = self.canvas_target(x, y);
        let pane = self.canvas();
        let before = (pane.selected.clone(), pane.focused.clone());
        match (&target, b) {
            (Some(t), BUTTON_LEFT) if ctrl => match pane.selected.iter().position(|s| s == t) {
                Some(at) => drop(pane.selected.remove(at)),
                None => pane.selected.push(t.clone()),
            },
            (Some(t), BUTTON_LEFT | BUTTON_RIGHT) if !pane.selected.contains(t) => pane.selected = vec![t.clone()],
            (None, BUTTON_LEFT) if !ctrl => pane.selected.clear(),
            _ => {}
        }
        if target.is_some() && b != BUTTON_MIDDLE {
            pane.focused.clone_from(&target);
        }
        if (pane.selected.clone(), pane.focused.clone()) != before {
            self.canvas_selection_changed(cx);
        }
        match (target, b) {
            (Some(t), BUTTON_LEFT) if clicks >= 2 => cx.emit(SurfaceEvent::OpenTarget(PathBuf::from(t))),
            (Some(_), BUTTON_RIGHT) => {
                let targets = self.canvas().selected.iter().map(PathBuf::from).collect();
                cx.emit(SurfaceEvent::TargetMenu { targets, at });
            }
            _ => {}
        }
        cx.notify();
    }

    fn canvas_up(&mut self, e: &MouseUpEvent, cx: &mut Context<Self>) {
        let Some(b) = button(e.button) else { return };
        if self.canvas().pressed & b == 0 {
            return;
        }
        self.canvas().pressed &= !b;
        let (x, y, hit) = self.canvas_at(e.position);
        self.canvas_tell(CanvasInput::PointerUp { x, y, button: b, modifiers: modifiers(e.modifiers), hit }, cx);
    }

    fn canvas_move(&mut self, e: &MouseMoveEvent, over: bool, cx: &mut Context<Self>) {
        let (x, y, hit) = self.canvas_at(e.position);
        let pane = self.canvas();
        let (buttons, hover) = (pane.pressed, pane.hover);
        // The tooltip of the item the pointer is on.
        let tip = if over && buttons == 0 {
            hit::topmost(&pane.hits, x, y).map(|a| pane.hits.iter().position(|h| h == a))
        } else {
            None
        };
        let tip = tip.flatten();
        if tip != pane.tip {
            pane.tip = tip;
            cx.notify();
        }
        if buttons != 0 || (hover && over) {
            self.canvas_tell(CanvasInput::PointerMove { x, y, buttons, modifiers: modifiers(e.modifiers), hit }, cx);
        }
    }

    /// A key while the canvas has the keyboard: filemar's shortcuts first (except those about the list's items,
    /// which do not run while a surface has the keyboard), the rest goes to the plugin.
    pub(in crate::surface) fn canvas_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let ks = &e.keystroke;
        if filemar_takes(ks) {
            return;
        }
        cx.stop_propagation();
        let text = ks.key_char.clone().unwrap_or_default();
        let input =
            CanvasInput::KeyDown { key: ks.key.clone(), text, modifiers: modifiers(ks.modifiers), repeat: e.is_held };
        self.canvas_tell(input, cx);
    }

    pub(in crate::surface) fn canvas_key_up(&mut self, e: &KeyUpEvent, cx: &mut Context<Self>) {
        let ks = &e.keystroke;
        if !filemar_takes(ks) {
            self.canvas_tell(CanvasInput::KeyUp { key: ks.key.clone(), modifiers: modifiers(ks.modifiers) }, cx);
        }
    }

    /// The selection changed: the plugin hears it once it rests.
    fn canvas_selection_changed(&mut self, cx: &mut Context<Self>) {
        let pane = self.canvas();
        pane.changes += 1;
        let changes = pane.changes;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SELECTION_REST).await;
            let _ = this.update(cx, |this, cx| {
                let pane = this.canvas();
                if pane.changes != changes {
                    return;
                }
                let (paths, focused) = (pane.selected.clone(), pane.focused.clone().unwrap_or_default());
                let event = Event::SurfaceSelection {
                    surface: this.def.key.id.clone(),
                    window: this.window.clone(),
                    paths,
                    focused,
                };
                this.tell(event, cx);
            });
        })
        .detach();
    }
}

/// Whether filemar keeps the key: a shortcut of a command that runs while a surface has the keyboard, the panes'
/// Tab and the menu bar's F10.
fn filemar_takes(ks: &gpui::Keystroke) -> bool {
    use crate::commands::key::KeyboardShortcut;
    let m = ks.modifiers;
    let plain = !(m.control || m.alt || m.platform);
    if plain && matches!(ks.key.as_str(), "tab" | "f10") {
        return true;
    }
    let Some(shortcut) = KeyboardShortcut::from_keystroke(ks) else { return false };
    crate::commands::keymap::command_in(shortcut, false)
        .is_some_and(|command| !crate::commands::scope::about_items(command.id))
}
