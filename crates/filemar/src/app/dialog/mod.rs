//! Hosting the window's modal dialog: at most one dialog at
//! a time, drawn over a dimmed backdrop (`widgets::modal::overlay`). While it is open the window ignores shortcuts
//! (`keyboard.rs`) and the dialog has the keyboard focus; closing it gives the focus back to the file list.
//! The `open_*` entry points are in `open.rs`.

use super::Root;
use crate::dialogs::tab_sessions::TabSessions;
use crate::prefs::{Page, SettingsDialog};
use crate::theme::Palette;
use filemar_fs::rename::RenameOptions;
use gpui::{
    AnyView, App, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Render, Subscription, Window,
};
use std::rc::Rc;

mod open;

/// The window's dialog state.
#[derive(Default)]
pub(super) struct Dialogs {
    slot: Option<Slot>,
    /// Batch rename starts with the options used last (per window).
    rename_options: RenameOptions,
    /// The pattern of the last "Select by pattern" (per window).
    pattern: String,
    /// The address of the last "Connect to server" (per window).
    server: String,
}

impl Dialogs {
    /// Drops the open dialog without its close handling (the window is gone).
    pub(super) fn clear(&mut self) {
        self.slot = None;
    }

    pub(super) fn is_open(&self) -> bool {
        self.slot.is_some()
    }

    /// Takes the open dialog out (to be answered or put back).
    fn take_open(&mut self) -> Option<Slot> {
        self.slot.take()
    }

    /// Puts the dialog taken out back and gives it the keyboard again.
    fn restore(&mut self, open: Slot, window: &mut Window, cx: &mut App) {
        window.focus(&open.focus, cx);
        self.slot = Some(open);
    }

    /// Shows the dialog `open`.
    fn open(&mut self, open: Slot) {
        self.slot = Some(open);
    }

    /// The open dialog over its backdrop (drawn last, above everything).
    pub(super) fn overlay(&self, p: &Palette, cx: &mut Context<Root>) -> Option<impl IntoElement> {
        let slot = self.slot.as_ref()?;
        let root = cx.entity().downgrade();
        let dismiss = Rc::clone(&slot.dismiss);
        Some(crate::widgets::modal::overlay(
            slot.view.clone(),
            p,
            move |window, cx| {
                let _ = root.update(cx, |root, cx| root.backdrop_click(window, cx));
            },
            move |window, cx| dismiss(window, cx),
        ))
    }

    /// A click on the backdrop: true when it closes the open dialog; otherwise the dialog keeps the keyboard.
    fn backdrop_closes(&self, window: &mut Window, cx: &mut App) -> bool {
        let Some(slot) = &self.slot else { return false };
        let closes = match &slot.kind {
            Kind::Settings(s) => !s.read(cx).captures_keys(),
            _ => slot.closes_outside,
        };
        if !closes {
            // Keep typing where the user was.
            let focus = slot.focus.clone();
            if !focus.contains_focused(window, cx) {
                window.focus(&focus, cx);
            }
        }
        closes
    }

    /// Switches open settings to `page` (scrolled to `section`); false when the settings are not open.
    fn show_settings_page(&self, page: Page, section: Option<&'static str>, window: &mut Window, cx: &mut App) -> bool {
        let Some(Slot { kind: Kind::Settings(settings), .. }) = &self.slot else { return false };
        settings.update(cx, |s, cx| {
            s.show_page(page, window, cx);
            if let Some(section) = section {
                s.scroll_to_section(section);
            }
        });
        true
    }

    /// The open tab sessions dialog.
    fn tab_sessions(&self) -> Option<&Entity<TabSessions>> {
        match &self.slot {
            Some(Slot { kind: Kind::TabSessions(d), .. }) => Some(d),
            _ => None,
        }
    }
}

/// What the close button (X) of the open dialog does.
type Dismiss = Rc<dyn Fn(&mut Window, &mut App)>;

/// Answers the open dialog with its cancel answer at once (it is about to be replaced); `false`: it cannot be
/// cancelled now (it is working) and stays.
type CancelNow = Rc<dyn Fn(&mut Root, &mut Window, &mut Context<Root>) -> bool>;

struct Slot {
    view: AnyView,
    focus: FocusHandle,
    kind: Kind,
    /// A click on the backdrop closes the dialog (not where typed input could be lost).
    closes_outside: bool,
    /// The close button (X): the dialog's Esc.
    dismiss: Dismiss,
    cancel_now: CancelNow,
    _sub: Subscription,
}

impl Slot {
    /// `dialog` with the keyboard focus; `cancel` is the answer of its close button (X), `on_event` handles its
    /// answers.
    fn new<V, E>(
        dialog: Entity<V>,
        kind: Kind,
        closes_outside: bool,
        cancel: fn(&V) -> Option<E>,
        on_event: Rc<impl Fn(&mut Root, &E, &mut Window, &mut Context<Root>) + 'static>,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) -> Self
    where
        V: Render + Focusable + EventEmitter<E>,
        E: 'static,
    {
        let handler = Rc::clone(&on_event);
        let sub = cx.subscribe_in(&dialog, window, move |root, _, e: &E, window, cx| handler(root, e, window, cx));
        let answered = dialog.downgrade();
        let cancel_now: CancelNow = Rc::new(move |root, window, cx| {
            let Ok(Some(e)) = answered.read_with(cx, |v, _| cancel(v)) else { return false };
            on_event(root, &e, window, cx);
            true
        });
        let focus = dialog.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        let weak = dialog.downgrade();
        let dismiss: Dismiss = Rc::new(move |_, cx| {
            let _ = weak.update(cx, |v, cx| {
                if let Some(e) = cancel(v) {
                    cx.emit(e);
                }
            });
        });
        let view = dialog.into();
        Slot { view, focus, kind, closes_outside, dismiss, cancel_now, _sub: sub }
    }
}

pub(super) enum Kind {
    Settings(Entity<SettingsDialog>),
    TabSessions(Entity<TabSessions>),
    Other,
}

impl Root {
    pub(crate) fn has_dialog(&self) -> bool {
        self.dialogs.is_open()
    }

    /// Something modal has the keyboard: a dialog, the tab bar's overlays, the delete / extract question.
    pub(super) fn is_modal(&self) -> bool {
        self.has_dialog() || self.chrome.overlay().is_some() || self.fops.dialog().is_some()
    }

    /// Shows `dialog` and gives it the keyboard focus; `on_event` handles its answers. `cancel` is the answer of the
    /// close button (X), the same as Esc (`None`: not now, e.g. while it works). An open dialog is answered with its
    /// cancel answer before it is replaced (the exit question waits for it); one that cannot be cancelled
    /// now stays, and the new one is answered with its own cancel answer instead.
    #[expect(clippy::too_many_arguments, reason = "one generic entry point for every dialog")]
    pub(super) fn show_dialog<V, E>(
        &mut self,
        dialog: Entity<V>,
        kind: Kind,
        closes_outside: bool,
        cancel: fn(&V) -> Option<E>,
        on_event: impl Fn(&mut Root, &E, &mut Window, &mut Context<Root>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) where
        V: Render + Focusable + EventEmitter<E>,
        E: 'static,
    {
        let on_event = Rc::new(on_event);
        if let Some(open) = self.dialogs.take_open()
            && !(open.cancel_now)(self, window, cx)
        {
            // The open dialog is busy: it stays, the new one is cancelled.
            let new_cancel = cancel(dialog.read(cx));
            if let Some(e) = new_cancel {
                on_event(self, &e, window, cx);
            }
            self.dialogs.restore(open, window, cx);
            return;
        }
        self.dialogs.open(Slot::new(dialog, kind, closes_outside, cancel, on_event, window, cx));
        cx.notify();
    }

    pub(crate) fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialogs.take_open().is_some() {
            self.focus_list(window, cx);
            cx.notify();
        }
    }

    fn backdrop_click(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialogs.backdrop_closes(window, cx) {
            self.close_dialog(window, cx);
        }
    }
}
