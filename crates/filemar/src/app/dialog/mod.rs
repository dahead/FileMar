//! Hosting the window's modal dialog: at most one dialog at a time, drawn over a dimmed backdrop
//! (`widgets::modal::overlay`). While it is open the window ignores shortcuts and the dialog has the keyboard focus,
//! which Tab moves inside the dialog only ([`FocusTrap`]); closing it gives the focus back to the element that had it
//! when the dialog opened (the file list when that is gone). The user moves the dialog inside the window with the
//! mouse; the next one opens in the middle again. The `open_*` entry points are in the `open` module. [`DialogHost`]
//! is the window's part for the modal stack: it holds the open dialog and closes it (`close`, the backdrop's click). A
//! part shows a dialog by asking for it ([`Ask`] in a `WindowRequest::Dialog`): its answers, and the cancel answer it
//! gets when another dialog replaces it, go through [`Root::with_part`] to that part.

use super::Root;
use super::part::{PartAt, WinCx, WindowRequest};
use crate::app::dialog;
use crate::dialogs::confirm::{Chosen, Confirm};
use crate::prefs::{SettingsAt, SettingsDialog};
use crate::widgets::drag;
use crate::widgets::modal::{DialogMove, DialogPlace};
use filemar_ui_base::theme::Palette;
use gpui::{
    AnyView, App, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Pixels, Point, Render,
    Subscription, Window,
};
use gpui_focus::{FocusTrap, PreviousFocus, Restored};
use std::rc::Rc;

mod open;

/// The window's dialog state.
#[derive(Default)]
pub(super) struct DialogHost {
    slot: Option<Slot>,
}

impl DialogHost {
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

    /// The trap of the open dialog, which takes a Tab that nothing inside the dialog took.
    pub(super) fn trap(&self) -> Option<&FocusTrap> {
        self.slot.as_ref().map(|slot| &slot.trap)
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
    pub(super) fn overlay(&self, p: &Palette, window: &Window, cx: &mut Context<Root>) -> Option<impl IntoElement> {
        let slot = self.slot.as_ref()?;
        let root = cx.entity().downgrade();
        let dismiss = Rc::clone(&slot.dismiss);
        let close =
            (!slot.kind.has_own_close(p)).then_some(move |window: &mut Window, cx: &mut App| dismiss(window, cx));
        let grabbed = root.clone();
        let following = slot.moving.map(|_| {
            drag::tracker(
                cx,
                |root: &mut Root, at, window, cx| root.with_part(dialog::at, window, cx, |d, wcx| d.move_to(at, wcx)),
                |root: &mut Root, window, cx| root.with_part(dialog::at, window, cx, |d, _| d.release()),
            )
        });
        Some(crate::widgets::modal::overlay(
            slot.view.clone(),
            &slot.trap,
            slot.place,
            p,
            window,
            cx,
            move |window, cx| {
                let _ = root.update(cx, |root, cx| {
                    root.with_part(dialog::at, window, cx, |d, wcx| d.backdrop_click(wcx));
                });
            },
            close,
            move |at, window, cx| {
                let _ = grabbed.update(cx, |root, cx| {
                    root.with_part(dialog::at, window, cx, |d, wcx| d.grab(at, wcx));
                });
            },
            following,
        ))
    }

    /// The pointer pressed the open dialog at `at` where it can be moved: it follows the pointer until the button
    /// is released.
    fn grab(&mut self, at: Point<Pixels>, wcx: &mut WinCx<'_, '_>) {
        if let Some(slot) = &mut self.slot {
            slot.moving = Some(slot.place.start_move(at, wcx.window.viewport_size()));
            wcx.request(WindowRequest::Notify);
        }
    }

    /// The pointer is at `at` while the open dialog follows it.
    fn move_to(&mut self, at: Point<Pixels>, wcx: &mut WinCx<'_, '_>) {
        if let Some(slot) = &mut self.slot
            && let Some(moving) = slot.moving
        {
            slot.place = moving.to(at, wcx.window.viewport_size());
            wcx.request(WindowRequest::Notify);
        }
    }

    /// The button that moved the open dialog was released.
    fn release(&mut self) {
        if let Some(slot) = &mut self.slot {
            slot.moving = None;
        }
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

    /// Switches open settings to `at`; false when the settings are not open.
    fn show_settings(&self, at: SettingsAt, window: &mut Window, cx: &mut App) -> bool {
        let Some(Slot { kind: Kind::Settings(settings), .. }) = &self.slot else { return false };
        settings.update(cx, |s, cx| s.show(at, window, cx));
        true
    }

    /// Closes the open dialog; the element that had the keyboard before it gets it back (the list when that is
    /// gone), unless the dialog's answer moved it elsewhere.
    pub(in crate::app) fn close(&mut self, wcx: &mut WinCx<'_, '_>) {
        if let Some(open) = self.take_open() {
            if open.previous.restore(open.trap.focus_handle(), wcx.window, wcx.cx) == Restored::Gone {
                wcx.request(WindowRequest::FocusList);
            }
            wcx.request(WindowRequest::Notify);
        }
    }

    /// A click on the backdrop closes the dialog where nothing typed could be lost.
    fn backdrop_click(&mut self, wcx: &mut WinCx<'_, '_>) {
        if self.backdrop_closes(wcx.window, wcx.cx) {
            self.close(wcx);
        }
    }
}

/// A dialog a part asks the window to show (`WindowRequest::Dialog`); its answers go to that part.
pub(in crate::app) struct Ask(ShowAsked);

/// Shows an asked dialog on the window.
type ShowAsked = Box<dyn FnOnce(&mut Root, &mut Window, &mut Context<Root>)>;

impl Ask {
    /// `dialog`, shown like [`Root::show_dialog`]'s; each answer (also the cancel answer when another dialog
    /// replaces it) calls `answer` on the part `at` gives, through [`Root::with_part`].
    pub(in crate::app) fn new<V, E, P: 'static, T: 'static>(
        dialog: Entity<V>,
        kind: Kind,
        closes_outside: bool,
        cancel: fn(&V) -> Option<E>,
        at: PartAt<P, T>,
        answer: impl Fn(&mut P, &E, &mut WinCx<'_, '_, T>) + 'static,
    ) -> Self
    where
        V: Render + Focusable + EventEmitter<E>,
        E: 'static,
    {
        Ask(Box::new(move |root, window, cx| {
            let on_event = move |root: &mut Root, e: &E, window: &mut Window, cx: &mut Context<Root>| {
                root.with_part(at, window, cx, |part, wcx| answer(part, e, wcx));
            };
            root.show_dialog(dialog, kind, closes_outside, cancel, on_event, window, cx);
        }))
    }

    /// A question (`dialogs::confirm`); `answer` gets the chosen button's answer (the cancel button's also for Esc
    /// and the close button), and the dialog closes after it returned.
    pub(in crate::app) fn confirm<P: 'static, A: Copy + 'static, T: 'static>(
        confirm: Entity<Confirm<A>>,
        at: PartAt<P, T>,
        answer: impl Fn(&mut P, A, &mut WinCx<'_, '_, T>) + 'static,
    ) -> Self {
        let cancel = |c: &Confirm<A>| c.cancel_answer().map(Chosen);
        Self::new(confirm, Kind::Question, false, cancel, at, move |part, Chosen(a): &Chosen<A>, wcx| {
            wcx.request(WindowRequest::CloseDialog);
            answer(part, *a, wcx);
        })
    }

    /// Shows the dialog (a request's turn).
    pub(in crate::app) fn show(self, root: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
        (self.0)(root, window, cx);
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
    /// The element around the dialog that Tab does not leave.
    trap: FocusTrap,
    /// What had the keyboard when the dialog opened (for a dialog that replaced another: before that one).
    previous: PreviousFocus,
    /// Where the user moved it.
    place: DialogPlace,
    /// The move that follows the pointer now.
    moving: Option<DialogMove>,
    kind: Kind,
    /// A click on the backdrop closes the dialog (not where typed input could be lost).
    closes_outside: bool,
    /// The close button (X): the dialog's Esc.
    dismiss: Dismiss,
    cancel_now: CancelNow,
    _sub: Subscription,
}

impl Slot {
    /// `dialog` with the keyboard focus, which goes back to `previous` when it closes; `cancel` is the answer of its
    /// close button (X), `on_event` handles its answers.
    #[expect(clippy::too_many_arguments, reason = "one generic entry point for every dialog")]
    fn new<V, E>(
        dialog: Entity<V>,
        previous: PreviousFocus,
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
        Slot {
            view,
            focus,
            trap: FocusTrap::new(cx),
            previous,
            place: DialogPlace::default(),
            moving: None,
            kind,
            closes_outside,
            dismiss,
            cancel_now,
            _sub: sub,
        }
    }
}

pub(super) enum Kind {
    Settings(Entity<SettingsDialog>),
    /// maynard's color dialog: it has its own title and close button, so the window adds no close button.
    ColorDialog,
    /// A question, which some looks let only an answer close.
    Question,
    Other,
}

impl Kind {
    /// The window adds no close button: the dialog draws its own, or has none in this look.
    fn has_own_close(&self, p: &Palette) -> bool {
        match self {
            Kind::ColorDialog => true,
            Kind::Question => p.look.sizes().dialog.alert.is_some(),
            Kind::Settings(_) | Kind::Other => false,
        }
    }
}

impl Root {
    /// Something modal has the keyboard: a dialog, the tab bar's overlays, the delete / extract question.
    pub(super) fn is_modal(&self) -> bool {
        self.dialogs.is_open() || self.bars.frame().overlay().is_some() || self.transfers.dialogs.is_open()
    }

    /// The trap of the topmost modal layer, as drawn: the tab bar's overlay over the window's dialog over the
    /// dialog of a file operation.
    pub(super) fn modal_trap(&self) -> Option<&FocusTrap> {
        let frame = self.bars.frame();
        frame
            .overlay()
            .map(|_| frame.overlay_trap())
            .or_else(|| self.dialogs.trap())
            .or_else(|| self.transfers.dialogs.trap())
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
        let previous = match self.dialogs.take_open() {
            Some(open) if !(open.cancel_now)(self, window, cx) => {
                // The open dialog is busy: it stays, the new one is cancelled.
                let new_cancel = cancel(dialog.read(cx));
                if let Some(e) = new_cancel {
                    on_event(self, &e, window, cx);
                }
                self.dialogs.restore(open, window, cx);
                return;
            }
            // The new dialog replaces the open one: the keyboard goes back to where it was before that one.
            Some(open) => open.previous,
            None => PreviousFocus::remember(window, cx),
        };
        self.dialogs.open(Slot::new(dialog, previous, kind, closes_outside, cancel, on_event, window, cx));
        cx.notify();
    }
}

super::part::part_at!(
    /// The dialog part, for [`Root::with_part`].
    at: DialogHost = dialogs
);
