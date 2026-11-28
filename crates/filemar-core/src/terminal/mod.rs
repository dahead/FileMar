//! A VT/xterm terminal emulator without UI: bytes from a shell go in ([`Term::feed`]), a grid of cells with
//! colors and attributes, a cursor and scrollback come out. [`input`] turns keys and mouse events into the bytes a
//! shell expects, [`shell`] holds what filemar knows about shells.
//!
//! Inside: `term` (the interface) feeds `vtparse`, whose actions an `emulator` sends to the parts: the `screen`
//! (primary and alternate `grid`s of `row`s of `cell`s, modes, scroll region, tab stops), the `writer` (cursor,
//! printing) and the `host` (title, folder, replies). `reflow` rewraps the primary screen on resize, `marks` keeps
//! a row's zero-width characters, `csi` reads CSI parameters and SGR.

mod cell;
mod csi;
mod cursor;
mod emulator;
mod grid;
mod host;
mod input;
mod marks;
mod modes;
mod reflow;
mod row;
mod screen;
mod shell;
mod term;
mod writer;

pub use cell::{Cell, Color};
pub use input::{Key, Mods, MouseButton, MouseEvent, encode_key, encode_mouse, encode_paste};
pub use modes::{CursorShape, Modes, MouseMode};
pub use row::Row;
pub use shell::{
    CustomShell, ShellFamily, ShellInfo, cd_command, find as find_shell, with_custom as with_custom_shells,
};
pub use term::{DEFAULT_SCROLLBACK, Term};
