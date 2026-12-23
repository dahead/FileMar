//! A text field for GPUI, one line, several or a paragraph that wraps: typing through the platform's input handler (input methods, dead
//! keys), selection by mouse and keyboard, clipboard, word moves (Ctrl+Left / Right), undo and redo. Editing keys
//! and presses of the mouse are handled by the field and stop propagating; Enter and Esc are reported as
//! [`InputEvent`]s to the owner. What it needs from the application – colors (the scroll bar's of several lines
//! too) and the texts of its context menu – comes from the [`FieldHost`]. The context menu is a `gpui_popup_menu`
//! menu on the layer above the field's ([`TextInput::on_layer`]); a field of several lines scrolls with a
//! `gpui_scroll_area` scroll bar, and a field that a navigation key (Tab, an arrow) gave the focus sends itself out
//! with `gpui_focus::reveal_on_arrival`, so the scroll areas around it move it into view; the application calls
//! `gpui_focus::init` once for that.
//!
//! Parts: the text model `buffer` (text, `selection`, the input method's marked text, the undo `history`), what the
//! last paint left behind (`painted`), the field's `shape` (one line, several with the multi-line state `area`
//! and its arithmetic in `lines`, or a wrapping `paragraph`), UTF-16 offsets for the input method (`utf16`), the owner's
//! `options`, what a key does (`keys`), the context menu (`menu`), the application's part (`host`), and the entity
//! `input` that joins them; painting is `element` (one line), `area_element` (several) and `paragraph_element`,
//! the platform input handler `ime`.

mod area;
mod area_element;
mod buffer;
mod element;
mod event;
mod history;
mod host;
mod ime;
mod input;
mod keys;
mod lines;
mod menu;
mod options;
mod painted;
mod paragraph;
mod paragraph_element;
mod selection;
mod shape;
mod utf16;

#[cfg(test)]
mod tests;

pub use event::{ForwardedKey, InputEvent};
pub use host::{FieldColors, FieldHost, set_field_host};
pub use input::TextInput;
pub use menu::FieldTexts;

/// The key context of a focused field: plain keys are text there, not commands.
pub const KEY_CONTEXT: &str = "TextInput";
