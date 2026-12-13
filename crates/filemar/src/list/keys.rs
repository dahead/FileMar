//! Keyboard handling of the list: arrow keys (in every view's geometry), Page Up/Down, Home/End (Shift extends,
//! Ctrl moves only the focus, Ctrl+Space toggles), Backspace goes up, and type-ahead: typing jumps to the next item
//! starting with the typed text; repeating one letter cycles through the items starting with it; a pause or Esc
//! starts a new input. Everything else (Enter, F2, Ctrl+A, Del, …) bubbles up to the window's command keymap.

use super::FileList;
use crate::list::view_states::ViewStates;
use filemar_core::keys::{Key, KeyboardShortcut};
use filemar_fs::listing::{Row, SelectMode, row_of};
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::metrics as m;
use filemar_view::layout::Nav;
use filemar_view::view_roles::KeyUse;
use gpui::{Context, KeyDownEvent, Modifiers, Window};
use std::time::{Duration, Instant};

impl FileList {
    /// Type-ahead took a key in a view that marks what it collects (the landscape's beams, the timeline's light, the
    /// metro map's faded stations): the marks go out with it, so a frame is asked for when it expires.
    pub(in crate::list) fn type_ahead_typed(&self, cx: &mut Context<Self>) {
        if !crate::app::views::registry().marks_type_ahead(self.core.mode()) {
            return;
        }
        cx.notify();
        let expiry = m::TYPE_AHEAD_RESET + Duration::from_millis(20);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(expiry).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    pub(super) fn key_down(
        &mut self,
        views: &mut ViewStates,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.rename.is_open() {
            return;
        }
        // Ctrl+PageUp / PageDown switch tabs: neither the list nor a view pages with them.
        if KeyboardShortcut::of(&event.keystroke).is_some_and(|s| crate::commands::switches_tab(s, cx)) {
            return;
        }
        match self.with_view(views, cx, |v, vcx, cx| v.key_down(vcx, event, window, cx)) {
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
                    self.core.select().toggle(item);
                    self.core.viewport_mut().set_keyboard_focus(true);
                    cx.notify();
                }
                cx.stop_propagation();
                return;
            }
            Some(Key::Backspace) if !command && !mods.alt && !mods.shift => {
                cx.stop_propagation();
                return self.go_up(views, cx);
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
                    && self.type_ahead(views, text, cx)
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

    pub(super) fn key_up(
        &mut self,
        views: &mut ViewStates,
        event: &gpui::KeyUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.with_view(views, cx, |v, vcx, cx| v.key_up(vcx, &event.keystroke, cx));
    }

    pub(super) fn modifiers_changed(
        &mut self,
        views: &mut ViewStates,
        event: &gpui::ModifiersChangedEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.with_view(views, cx, |v, vcx, cx| v.modifiers(vcx, event.modifiers, cx));
    }

    fn navigate_key(&mut self, nav: Nav, mods: Modifiers, cx: &mut Context<Self>) {
        let n = self.core.shown().view().len();
        if n == 0 {
            return;
        }
        self.interaction.type_ahead_mut().reset();
        let page = self.core.viewport().layout().page(self.core.viewport().scroll().viewport());
        let target = match self.core.sel().cursor().and_then(|c| row_of(self.core.shown().view(), c)) {
            None => Row::FIRST,
            Some(row) => match self.core.viewport().layout().step(row, nav, page, n) {
                Some(t) => t,
                None => return,
            },
        };
        self.move_to(target, mods, cx);
    }

    fn move_to(&mut self, row: Row, mods: Modifiers, cx: &mut Context<Self>) {
        let item = self.core.shown().view()[row];
        let command = mods.control || mods.platform;
        if mods.shift {
            self.core.select().range(row, if command { SelectMode::Add } else { SelectMode::Replace });
        } else if command {
            self.core.select().set_cursor(Some(item));
        } else {
            self.core.select().only(item);
        }
        self.core.viewport_mut().scroll_mut().to_item = Some(item);
        self.core.viewport_mut().set_keyboard_focus(true);
        cx.notify();
    }

    /// Returns whether the text was taken (Space alone is left to quick look).
    fn type_ahead(&mut self, views: &mut ViewStates, text: &str, cx: &mut Context<Self>) -> bool {
        let Some((prefix, skip_current)) = self.interaction.type_ahead_mut().push(text, Instant::now()) else {
            return false; // Space alone is quick look, not a search.
        };
        if self.with_view(views, cx, |v, vcx, cx| v.type_ahead(vcx, &prefix, skip_current, cx)) {
            self.type_ahead_typed(cx);
            return true;
        }
        let n = self.core.shown().view().len();
        if n == 0 {
            return true;
        }
        self.type_ahead_typed(cx);
        let cursor = self.core.sel().cursor().and_then(|c| row_of(self.core.shown().view(), c));
        let start = cursor.map_or(0, Row::as_usize) + skip_current as usize;
        let found = (0..n)
            .map(|k| Row::new((start + k) % n))
            .find(|&row| self.core.listing().lower(self.core.shown().view()[row]).starts_with(&prefix));
        if let Some(row) = found {
            self.move_to(row, Modifiers::none(), cx);
        }
        true
    }
}
