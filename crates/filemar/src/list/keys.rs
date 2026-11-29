//! Keyboard handling of the list: arrow keys (in every view's geometry), Page Up/Down, Home/End (Shift extends,
//! Ctrl moves only the focus, Ctrl+Space toggles), Backspace goes up, and type-ahead: typing jumps to the next item
//! starting with the typed text; repeating one letter cycles through the items starting with it; a pause or Esc
//! starts a new input. Everything else (Enter, F2, Ctrl+A, Del, …) bubbles up to the window's command keymap.

use super::FileList;
use super::layout::Nav;
use super::view::KeyUse;
use crate::keys::Key;
use crate::theme::metrics as m;
use filemar_fs::listing::row_of;
use gpui::{Context, KeyDownEvent, Modifiers, Window};
use std::time::{Duration, Instant};

impl FileList {
    /// Type-ahead took a key in the landscape, the timeline or the metro map: its beams, its light or the map's
    /// faded stations go out with it, so a frame is asked for when it expires.
    pub(in crate::list) fn type_ahead_typed(&self, cx: &mut Context<Self>) {
        if !self.is_landscape() && !self.is_timeline() && !self.is_metro() {
            return;
        }
        cx.notify();
        let expiry = Duration::from_secs_f64(m::TYPE_AHEAD_RESET) + Duration::from_millis(20);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(expiry).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    pub(super) fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.rename.is_open() {
            return;
        }
        match self.with_view(cx, |v, vcx, cx| v.key_down(vcx, event, window, cx)) {
            KeyUse::Used => return cx.stop_propagation(),
            KeyUse::Unused => return,
            KeyUse::ListKeys => {}
        }
        let ks = &event.keystroke;
        let mods = ks.modifiers;
        let command = mods.control || mods.platform;
        let nav = match Key::of(ks) {
            Some(Key::ArrowUp) => Nav::Up,
            Some(Key::ArrowDown) => Nav::Down,
            Some(Key::ArrowLeft) => Nav::Left,
            Some(Key::ArrowRight) => Nav::Right,
            Some(Key::PageUp) => Nav::PageUp,
            Some(Key::PageDown) => Nav::PageDown,
            Some(Key::Home) => Nav::Home,
            Some(Key::End) => Nav::End,
            Some(Key::Space) if command && !mods.alt => {
                if let Some(item) = self.core.sel().cursor() {
                    self.core.sel_mut().toggle(item);
                    self.core.viewport_mut().set_keyboard_focus(true);
                    cx.notify();
                }
                cx.stop_propagation();
                return;
            }
            Some(Key::Backspace) if !command && !mods.alt && !mods.shift => {
                cx.stop_propagation();
                return self.go_up(cx);
            }
            Some(Key::Escape) => {
                // Esc also reaches the window (closing quick look, stopping a search).
                self.interaction.type_ahead_mut().reset();
                return;
            }
            _ => {
                if !command
                    && !mods.alt
                    && let Some(text) = ks.key_char.as_deref()
                    && !text.chars().any(char::is_control)
                    && self.type_ahead(text, cx)
                {
                    cx.stop_propagation();
                }
                return;
            }
        };
        // Alt+arrows are commands (back, forward, up).
        if !mods.alt {
            cx.stop_propagation();
            self.navigate_key(nav, mods, cx);
        }
    }

    pub(super) fn key_up(&mut self, event: &gpui::KeyUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.with_view(cx, |v, vcx, cx| v.key_up(vcx, &event.keystroke, cx));
    }

    pub(super) fn modifiers_changed(
        &mut self,
        event: &gpui::ModifiersChangedEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.with_view(cx, |v, vcx, cx| v.modifiers(vcx, event.modifiers, cx));
    }

    fn navigate_key(&mut self, nav: Nav, mods: Modifiers, cx: &mut Context<Self>) {
        let n = self.core.shown().view().len();
        if n == 0 {
            return;
        }
        self.interaction.type_ahead_mut().reset();
        let page = self.core.viewport().layout().page(self.core.viewport().scroll().viewport());
        let target = match self.core.sel().cursor().and_then(|c| row_of(self.core.shown().view(), c)) {
            None => 0,
            Some(row) => match self.core.viewport().layout().step(row, nav, page, n) {
                Some(t) => t,
                None => return,
            },
        };
        self.move_to(target, mods, cx);
    }

    fn move_to(&mut self, row: usize, mods: Modifiers, cx: &mut Context<Self>) {
        let item = self.core.shown().view()[row];
        let command = mods.control || mods.platform;
        if mods.shift {
            let p = self.core.parts();
            let (view, sel) = (p.shown.view(), p.sel);
            sel.select_range(view, row, command);
        } else if command {
            self.core.sel_mut().set_cursor(Some(item));
        } else {
            self.core.sel_mut().select_only(item);
        }
        self.core.viewport_mut().scroll_mut().to_item = Some(item);
        self.core.viewport_mut().set_keyboard_focus(true);
        cx.notify();
    }

    /// Returns whether the text was taken (Space alone is left to quick look).
    fn type_ahead(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let Some((prefix, skip_current)) = self.interaction.type_ahead_mut().push(text, Instant::now()) else {
            return false; // Space alone is quick look, not a search.
        };
        if self.with_view(cx, |v, vcx, cx| v.type_ahead(vcx, &prefix, skip_current, cx)) {
            self.type_ahead_typed(cx);
            return true;
        }
        let n = self.core.shown().view().len();
        if n == 0 {
            return true;
        }
        self.type_ahead_typed(cx);
        let start = self.core.sel().cursor().and_then(|c| row_of(self.core.shown().view(), c)).unwrap_or(0)
            + skip_current as usize;
        let found = (0..n)
            .map(|k| (start + k) % n)
            .find(|&row| self.core.listing().lower(self.core.shown().view()[row]).starts_with(&prefix));
        if let Some(row) = found {
            self.move_to(row, Modifiers::none(), cx);
        }
        true
    }
}
