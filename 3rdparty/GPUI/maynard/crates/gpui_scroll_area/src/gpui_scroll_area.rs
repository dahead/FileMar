//! Scroll areas for GPUI. A [`ScrollArea`] scrolls its children on the [`ScrollAxes`] it is given and draws a thin
//! overlay [`Scrollbar`] on each of them whenever the children do not fit: wider under the pointer, draggable, a
//! press beside the thumb moves it there. A scroll bar alone also serves any other element tracked by a
//! `ScrollHandle` (a multi-line text field, a `uniform_list`).
//!
//! Moving into view: something that wants to be seen sends a [`RevealTarget`] (its bounds and the clip it was drawn
//! in) along the path keys take, from the focused element out to the window. Every scroll area on that path
//! scrolls as little as needed on its axes and hands on the part of the target it now shows, so nested areas all
//! scroll, from the inside out. An area whose view does not hold the target's clip (a popup on a deferred layer
//! over it) stays where it is.
//!
//! Colors and form come from the application ([`ScrollbarStyle`]); there is no platform code.
//!
//! Parts: `axes` (what an area scrolls), `reveal` (the target, its trip out to the window and the arithmetic of
//! moving into view), `bar` (the scroll bar) and `area` (the element that joins them).

mod area;
mod axes;
mod bar;
mod reveal;

#[cfg(test)]
mod tests;

pub use area::{ScrollArea, scroll_area};
pub use axes::ScrollAxes;
pub use bar::{BarDrawing, BarEnd, BarParts, Scrollbar, ScrollbarStyle, Thumb};
pub use reveal::{RevealTarget, scrolled_into_view};
