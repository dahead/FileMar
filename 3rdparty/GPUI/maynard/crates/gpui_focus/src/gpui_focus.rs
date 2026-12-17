//! Keyboard focus for GPUI applications, with no platform code; colors come from the application.
//!
//! - A [`control`] (button, check box, link, drop-down) is a Tab stop that takes the focus when clicked and draws
//!   its [`FocusRing`] only after keyboard input.
//! - A [`FocusTrap`] is the element around a dialog: Tab and Shift+Tab ([`TabDirection`]) move through its Tab
//!   stops and never leave it; the innermost trap holding the focus acts.
//! - Moving into view: when a navigation key (Tab, the arrows, Home/End, Page Up/Down, without other modifiers)
//!   moves the focus, the element it reached sends its bounds and clip out as a `gpui_scroll_area::RevealTarget`
//!   while it is prepainted next ([`reveal_on_arrival`]; a control does so itself), and the scroll areas around it
//!   move it into view. A focus change from the program or the pointer moves nothing. [`init`] starts watching
//!   the keys, once per application.
//! - [`PreviousFocus`] is what a dialog, menu or drop-down remembers when it opens, to give the focus back to that
//!   element when it closes, unless what was chosen in it moved the focus elsewhere ([`Restored`]).
//!
//! Parts: `navigation` (the keys and moving into view), `trap` (Tab inside a dialog), `control` (the focusable
//! control and its ring) and `previous` (giving the focus back).

mod control;
mod navigation;
mod previous;
mod trap;

#[cfg(test)]
mod tests;

pub use control::{Control, FocusRing, control};
pub use navigation::{TabDirection, init, reveal_on_arrival};
pub use previous::{PreviousFocus, Restored};
pub use trap::FocusTrap;
