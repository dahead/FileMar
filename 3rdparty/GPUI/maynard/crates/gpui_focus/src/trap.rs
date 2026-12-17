//! Keeping Tab inside a dialog: a [`FocusTrap`] is the element around a dialog's content. GPUI's Tab order covers
//! the whole window, so Tab inside a trap walks it until the focus is back inside; the trap that acts is the
//! innermost one holding the focus, as the key goes from the focused element outwards.

use crate::navigation::TabDirection;
use gpui::{App, FocusHandle, InteractiveElement, KeyDownEvent, Window};

/// A region that Tab and Shift+Tab never leave: a dialog, or one open layer of dialogs. Its own focus handle is
/// not a Tab stop; the trap takes the focus itself only when none of its Tab stops can be reached.
///
/// The key only reaches the trap while the focus is inside it. With nothing focused, the dialog host, which knows
/// its open layers, hands Tab to the topmost trap ([`FocusTrap::step`]). A clone is the same trap.
#[derive(Clone)]
pub struct FocusTrap {
    focus: FocusHandle,
}

impl FocusTrap {
    pub fn new(cx: &mut App) -> Self {
        Self {
            focus: cx.focus_handle(),
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Whether the focus is inside the trap (or on the trap itself).
    pub fn holds_focus(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
    }

    /// Makes `element` the trap: it tracks the trap's focus handle, and Tab or Shift+Tab inside it moves the focus
    /// to the next or previous Tab stop of the trap.
    pub fn around<E: InteractiveElement>(&self, element: E) -> E {
        let focus = self.focus.clone();
        element
            .track_focus(&self.focus)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if let Some(direction) = TabDirection::of(&event.keystroke) {
                    cx.stop_propagation();
                    step_inside(&focus, direction, window, cx);
                }
            })
    }

    /// Moves the focus to the next or previous Tab stop inside the trap, from wherever it is (also from nowhere).
    pub fn step(&self, direction: TabDirection, window: &mut Window, cx: &mut App) {
        step_inside(&self.focus, direction, window, cx);
    }
}

/// Walks GPUI's Tab order `direction` until the focus is inside the trap tracked by `trap`. It stops as soon as a
/// Tab stop comes round again (none of the trap's can be reached), and the trap then takes the focus itself.
fn step_inside(trap: &FocusHandle, direction: TabDirection, window: &mut Window, cx: &mut App) {
    let mut passed: Vec<FocusHandle> = window.focused(cx).into_iter().collect();
    loop {
        direction.move_focus(window, cx);
        let Some(reached) = window.focused(cx) else {
            break;
        };
        if trap.contains_focused(window, cx) {
            return;
        }
        if passed.contains(&reached) {
            break;
        }
        passed.push(reached);
    }
    window.focus(trap, cx);
}
