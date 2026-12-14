//! The window's previews as one part: the preview pane right of the tab's content (Alt+P, shown while
//! `show_preview` is set) and quick look over everything (Space). Both follow the active list's focused item. The
//! part owns the commands Quick look and Preview pane.

use super::Root;
use super::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use super::preview;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::preview::{PreviewPane, QuickLook, QuickLookEvent};
use filemar_core::keys::Key;
use filemar_fs::path::Item;
use filemar_ui_base::keys::Pressed;
use gpui::{AnyElement, App, AppContext as _, Context, Entity, IntoElement, KeyDownEvent, Subscription, Window};

pub(super) struct PreviewPart {
    pane: Option<Entity<PreviewPane>>,
    quick_look: Entity<QuickLook>,
    _quick_look_events: Subscription,
}

impl PreviewPart {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Root>) -> Self {
        let quick_look = cx.new(|cx| QuickLook::new(window, cx));
        let sub = cx.subscribe_in(&quick_look, window, |root, _, event: &QuickLookEvent, window, cx| {
            let event = *event;
            root.with_part(preview::at, window, cx, |p, wcx| p.quick_look_event(event, wcx));
        });
        PreviewPart { pane: None, quick_look, _quick_look_events: sub }
    }

    /// Quick look asked to close, or to open its item (closed first, then the window runs Open).
    fn quick_look_event(&mut self, event: QuickLookEvent, wcx: &mut WinCx<'_, '_>) {
        self.close_quick_look(wcx.cx);
        match event {
            QuickLookEvent::Open => wcx.request(WindowRequest::Run(Cmd::Open)),
            QuickLookEvent::Close => {}
        }
    }

    /// Called while rendering: creates or drops the pane with the setting and hands both previews the active list's
    /// focused item (they load only when it changed). `others_cover`: a dialog, menu or the palette lies over the
    /// pane.
    pub(super) fn sync(&mut self, others_cover: bool, wcx: &mut WinCx<'_, '_>) {
        // A pane hidden while it had the keyboard gives it back to the list.
        let had_keyboard = self.pane_focused(wcx.window, wcx.cx);
        let shown = self.sync_pane(wcx.window, wcx.cx);
        if had_keyboard && self.pane.is_none() {
            wcx.request(WindowRequest::FocusList);
        }
        if !shown {
            return;
        }
        let quick_look_open = self.quick_look_open(wcx.cx);
        let target = wcx.read.active_list().and_then(|l| l.read(wcx.cx).current_item());
        if quick_look_open && target.is_none() {
            // The selection went away (folder changed, Esc in the list): nothing left to show.
            self.close_quick_look(wcx.cx);
        }
        self.set_target(target, quick_look_open || others_cover, wcx.cx);
    }

    /// Creates or drops the pane with the setting; whether a preview is shown (the pane or quick look).
    fn sync_pane(&mut self, window: &mut Window, cx: &mut Context<Root>) -> bool {
        let show_pane = SettingsStore::read(cx).layout.show_preview;
        match (&self.pane, show_pane) {
            (None, true) => self.pane = Some(cx.new(PreviewPane::new)),
            (Some(pane), false) => {
                pane.update(cx, |pane, _| pane.clear(window));
                self.pane = None;
            }
            _ => {}
        }
        self.pane.is_some() || self.quick_look_open(cx)
    }

    /// Hands both previews the item to show (they load only when it changed); `covered`: something lies over the pane.
    fn set_target(&mut self, target: Option<Item>, covered: bool, cx: &mut Context<Root>) {
        if let Some(pane) = self.pane.clone() {
            let target = target.clone();
            pane.update(cx, |pane, cx| {
                pane.set_target(target, cx);
                pane.set_covered(covered, cx);
            });
        }
        self.quick_look.update(cx, |q, cx| q.set_target(target, cx));
    }

    /// The pane for the slot right of the tab's content, while it is shown.
    pub(super) fn pane_element(&self) -> Option<AnyElement> {
        self.pane.clone().map(IntoElement::into_any_element)
    }

    /// Whether the pane is shown and has the keyboard.
    pub(super) fn pane_focused(&self, window: &Window, cx: &App) -> bool {
        self.pane.as_ref().is_some_and(|pane| pane.read(cx).focus_handle().is_focused(window))
    }

    /// Gives the pane the keyboard, while it is shown.
    pub(super) fn focus_pane(&self, window: &mut Window, cx: &mut App) {
        if let Some(pane) = &self.pane {
            let focus = pane.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
        }
    }

    /// Quick look, over the whole window (draws nothing while closed).
    pub(super) fn quick_look_element(&self) -> AnyElement {
        self.quick_look.clone().into_any_element()
    }

    fn quick_look_open(&self, cx: &App) -> bool {
        self.quick_look.read(cx).is_open()
    }

    fn close_quick_look(&mut self, cx: &mut Context<Root>) {
        self.quick_look.update(cx, |q, cx| q.set_open(false, cx));
    }

    /// Esc closes quick look before the list sees it (capture phase; the list keeps the keyboard).
    pub(super) fn key(&mut self, e: &KeyDownEvent, wcx: &mut WinCx<'_, '_>) {
        let m = e.keystroke.modifiers;
        if Key::of(&e.keystroke) == Some(Key::Escape) && !m.modified() && self.quick_look_open(wcx.cx) {
            self.close_quick_look(wcx.cx);
            wcx.cx.stop_propagation();
        }
    }

    /// Whether the active list has a selection (quick look needs one to open).
    fn selected(read: WinRead<'_>, cx: &App) -> bool {
        read.active_list().is_some_and(|l| l.read(cx).has_selection())
    }
}

impl CommandTarget for PreviewPart {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        match cmd {
            // Space: opens quick look when something is selected (without a selection Space does nothing; closing
            // always works).
            Cmd::QuickLook => {
                let open = !self.quick_look_open(wcx.cx) && Self::selected(wcx.read, wcx.cx);
                self.quick_look.update(wcx.cx, |q, cx| q.set_open(open, cx));
            }
            _ => return,
        }
        wcx.request(WindowRequest::Notify);
    }

    fn enabled(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool> {
        match cmd {
            Cmd::QuickLook => Some(Self::selected(read, cx) || self.quick_look_open(cx)),
            _ => None,
        }
    }

    fn checked(&self, cmd: Cmd, _: WinRead<'_>, cx: &App) -> Option<bool> {
        match cmd {
            Cmd::QuickLook => Some(self.quick_look_open(cx)),
            _ => None,
        }
    }
}

pub(super) use super::side_panes::preview_at as at;
