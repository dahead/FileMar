//! Giving the focus back: what something that takes the keyboard (a dialog, a menu, a drop-down) remembers when it
//! opens, so the focus returns there when it closes.

use gpui::{App, FocusHandle, WeakFocusHandle, Window};

/// The element that had the keyboard focus when something opened over it. Held weakly: an element that is gone
/// by then gets nothing back.
pub struct PreviousFocus(Option<WeakFocusHandle>);

/// Where the focus is after [`PreviousFocus::restore`].
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restored {
    /// The remembered element has it again.
    Back,
    /// What was chosen in the closing element moved it elsewhere, and it stays there.
    Elsewhere,
    /// No element had it on opening, or that element is gone: the caller decides where it goes.
    Gone,
}

impl PreviousFocus {
    /// What has the focus in `window` now.
    pub fn remember(window: &Window, cx: &App) -> Self {
        Self(window.focused(cx).map(|focus| focus.downgrade()))
    }

    /// `closing` (what opened over the element) closes: the remembered element gets the focus back, unless
    /// something outside `closing` has it by now.
    pub fn restore(&self, closing: &FocusHandle, window: &mut Window, cx: &mut App) -> Restored {
        if window.focused(cx).is_some() && !closing.contains_focused(window, cx) {
            return Restored::Elsewhere;
        }
        match self.0.as_ref().and_then(|focus| focus.upgrade()) {
            Some(focus) => {
                window.focus(&focus, cx);
                Restored::Back
            }
            None => Restored::Gone,
        }
    }
}
