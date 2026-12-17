//! Keys that move the keyboard focus, and moving what they reach into view: a [`NavigationKey`] is read once from
//! each keystroke; when the focus changed while one was handled, the element it reached is the [`Arrival`] until
//! that element is next prepainted, and an element that sends itself out ([`reveal_on_arrival`]) is then moved
//! into view by the scroll areas around it. A focus change from the program, or from the pointer, moves nothing.

use gpui::{
    App, Bounds, FocusHandle, Global, Keystroke, Pixels, Subscription, WeakFocusHandle, Window,
};
use gpui_scroll_area::RevealTarget;

/// The way Tab moves the focus through the Tab stops: forward, with Shift back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabDirection {
    Forward,
    Backward,
}

impl TabDirection {
    /// The way `keystroke` moves the focus, when it is Tab or Shift+Tab (no other modifier).
    pub fn of(keystroke: &Keystroke) -> Option<TabDirection> {
        match NavigationKey::of(keystroke) {
            Some(NavigationKey::Tab(direction)) => Some(direction),
            _ => None,
        }
    }

    /// Moves the focus one Tab stop this way, through the whole window.
    pub(crate) fn move_focus(self, window: &mut Window, cx: &mut App) {
        match self {
            TabDirection::Forward => window.focus_next(cx),
            TabDirection::Backward => window.focus_prev(cx),
        }
    }
}

/// A key that moves the keyboard focus or a cursor: Tab (with Shift back), the arrows, Home and End, Page Up and
/// Page Down, all without any other modifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NavigationKey {
    Tab(TabDirection),
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
}

impl NavigationKey {
    pub(crate) fn of(keystroke: &Keystroke) -> Option<NavigationKey> {
        let m = keystroke.modifiers;
        if m.control || m.alt || m.platform || m.function {
            return None;
        }
        let key = match keystroke.key.as_str() {
            "tab" if m.shift => return Some(NavigationKey::Tab(TabDirection::Backward)),
            "tab" => return Some(NavigationKey::Tab(TabDirection::Forward)),
            "up" => NavigationKey::Up,
            "down" => NavigationKey::Down,
            "left" => NavigationKey::Left,
            "right" => NavigationKey::Right,
            "home" => NavigationKey::Home,
            "end" => NavigationKey::End,
            "pageup" => NavigationKey::PageUp,
            "pagedown" => NavigationKey::PageDown,
            _ => return None,
        };
        (!m.shift).then_some(key)
    }
}

/// The element the keyboard focus reached with the last navigation key, until that element is prepainted next.
#[derive(Default)]
struct Arrival(Option<WeakFocusHandle>);

impl Global for Arrival {}

impl Arrival {
    /// Watches every keystroke of the application: a navigation key that changes the focus makes the element it
    /// reached the arrival; any other keystroke ends the last one.
    fn watch(cx: &mut App) -> Subscription {
        cx.intercept_keystrokes(|event, window, cx| {
            cx.default_global::<Arrival>().0 = None;
            if NavigationKey::of(&event.keystroke).is_none() {
                return;
            }
            let before = window.focused(cx);
            // The key's handlers run after the interceptors: look once they all have.
            window.defer(cx, move |window, cx| {
                let after = window.focused(cx);
                if after != before {
                    cx.default_global::<Arrival>().0 = after.map(|focus| focus.downgrade());
                }
            });
        })
    }

    /// Whether `focus` is the arrival; the question ends it, whatever the answer, so it is asked once.
    fn take(focus: &FocusHandle, cx: &mut App) -> bool {
        let Some(arrival) = cx.try_global::<Arrival>() else {
            return false;
        };
        if arrival.0.as_ref().is_none_or(|arrived| arrived != focus) {
            return false;
        }
        cx.global_mut::<Arrival>().0 = None;
        true
    }
}

/// Starts watching for navigation keys; call once when the application starts.
pub fn init(cx: &mut App) {
    Arrival::watch(cx).detach();
}

/// Call while prepainting an element that takes the keyboard focus with `focus`: when a navigation key has just
/// moved the focus to it, the scroll areas around it move `target` (the part to show, usually the element's
/// bounds) into view, drawn in the current clip.
pub fn reveal_on_arrival(
    focus: &FocusHandle,
    target: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    if Arrival::take(focus, cx) && focus.is_focused(window) {
        RevealTarget::drawn_at(target, window).reveal(window, cx);
    }
}
