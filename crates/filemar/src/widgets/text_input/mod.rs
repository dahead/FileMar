//! A text field (address bar, search box, rename, dialogs, palette), one line or several: typing through the
//! platform's input handler (input methods, dead keys), selection by mouse and keyboard, clipboard, word moves
//! (Ctrl+Left / Right), undo and redo. Editing keys are handled by the field and stop propagating; Enter and Esc
//! are reported as [`InputEvent`]s to the owner. What it needs from the application – colors, the context menu, the
//! scroll bar of several lines, moving a field focused by keyboard into view – comes from the [`FieldHost`].
//!
//! Parts: the text model `buffer` (text, `selection`, the input method's marked text, the undo `history`), what the
//! last paint left behind (`painted`), the field's `shape` (one line, or several with the multi-line state `area`
//! and its arithmetic in `lines`), UTF-16 offsets for the input method (`utf16`), the owner's
//! `options`, what a key does (`keys`), the context menu (`menu`), the application's part (`host`), and the entity
//! `input` that joins them; painting is `element` (one line) and `area_element` (several), the platform input handler
//! `ime`.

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
mod selection;
mod shape;
mod utf16;

pub(crate) use event::{ForwardedKey, InputEvent};
pub(crate) use host::{FieldColors, FieldHost, MenuClosed, OpenMenu, set_field_host};
pub(crate) use input::TextInput;
pub(crate) use menu::{FieldTexts, MenuItem};
pub(crate) use painted::scrolled_into_view;

/// The key context of a focused field: plain keys are text there, not commands.
pub(crate) const KEY_CONTEXT: &str = "TextInput";
