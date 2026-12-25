//! Keyboard focus for the shared controls (Fluent 2, Windows dialogs). Buttons, check boxes, radio buttons, chips,
//! links and drop-downs are maynard's [`Control`]s: Tab stops that take the focus when clicked, show a focus ring only
//! after keyboard input and move into view when a navigation key reaches them. A push button is clicked by Enter or
//! Space (GPUI turns the key's release into a click); a check box or radio button by Space only – Enter there is the
//! dialog's default button, as in Windows dialogs ([`dialog_keys`]). Tab and Shift+Tab move through the controls and
//! text fields of the open dialog and never leave it: every dialog host holds a `gpui_focus::FocusTrap` for its
//! dialog.

use super::key_context::KeyContext;
use filemar_core::keys::Key;
use filemar_core::step::Step;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{Div, ElementId, InteractiveElement, KeyDownEvent, Stateful, Window, px};
use gpui_focus::{FocusRing, FocusTrap, TabDirection};

pub(crate) use gpui_focus::Control;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Enter and Space click it.
    Button,
    /// Space clicks it; Enter belongs to the dialog.
    Toggle,
}

impl Kind {
    /// The key context a focused control of this kind sets.
    fn context(self) -> KeyContext {
        match self {
            Kind::Button => KeyContext::Button,
            Kind::Toggle => KeyContext::Toggle,
        }
    }
}

/// `inner` (with the element id `id`) as a focusable control of `kind`, ringed in the text color.
pub(crate) fn control(id: ElementId, inner: Stateful<Div>, kind: Kind, p: &Palette) -> Control {
    rounded_control(id, inner, kind, m::RADIUS_CONTROL as f32, p)
}

/// [`control`] whose own corners have `radius`: the ring follows them.
pub(crate) fn rounded_control(id: ElementId, inner: Stateful<Div>, kind: Kind, radius: f32, p: &Palette) -> Control {
    let ring = FocusRing::new(p.look.focus_line(p).into(), px(radius));
    gpui_focus::control(id, inner, ring).key_context(kind.context().as_str())
}

/// A modal dialog's keys, for its outermost element, which becomes the dialog host's `trap`: Tab and Shift+Tab move
/// the focus through its controls and text fields without leaving it, and Enter on a focused check box or radio
/// button is left to the dialog's default button (no click of the control).
pub(crate) fn dialog_keys<E: InteractiveElement>(trap: &FocusTrap, element: E) -> E {
    trap.around(element).capture_key_down(|e: &KeyDownEvent, window, _| {
        if Key::of(&e.keystroke) == Some(Key::Enter) && KeyContext::Toggle.is_active(window) {
            window.prevent_default();
        }
    })
}

/// The way Tab moves with modifiers `m`: forward, with Shift back.
pub(crate) fn tab_step(m: gpui::Modifiers) -> Step {
    if m.shift { Step::Previous } else { Step::Next }
}

/// What Tab does in a window with a modal dialog when no key handler inside the dialog took it (nothing has the
/// focus, or something outside the dialog): it goes on to the dialog's trap, which moves the focus into it.
pub(crate) fn tab_into(trap: &FocusTrap, e: &KeyDownEvent, window: &mut Window, cx: &mut gpui::App) -> bool {
    let Some(direction) = TabDirection::of(&e.keystroke) else { return false };
    trap.step(direction, window, cx);
    true
}

/// Enter goes to the focused push button: the dialog's own Enter (its default button) steps aside.
pub(crate) fn on_button(window: &Window) -> bool {
    KeyContext::Button.is_active(window)
}
