//! A VT/xterm terminal emulator without UI: bytes from a shell go in ([`Term::feed`]), a grid of cells with
//! colors and attributes, a cursor and scrollback come out. [`input`] turns keys and mouse events into the bytes a
//! shell expects. What filemar knows about shells (which to start, how to change their folder) is core's
//! `launch`.
//!
//! Inside: `term` (the interface) feeds `vtparse`, whose actions an `emulator` sends to the parts: the `screen`
//! (primary and alternate `grid`s of `row`s of `cell`s, modes, scroll region, tab stops), the `writer` (cursor,
//! printing) and the `host` (title, folder, replies). `reflow` rewraps the primary screen on resize, `marks` keeps
//! a row's zero-width characters, `csi` reads CSI parameters and SGR, `request` names what a sequence asks for,
//! `charset` maps the line drawing set, `pos` holds the positions and ranges all of them speak in.

mod cell;
mod charset;
mod csi;
mod cursor;
mod emulator;
mod grid;
mod host;
mod input;
mod marks;
mod modes;
mod pos;
mod reflow;
mod request;
mod row;
mod screen;
mod term;
mod writer;

pub use cell::{Attrs, Cell, Color, Width};
pub use input::{FunctionKey, Key, Mods, MouseButton, MouseEvent, encode_key, encode_mouse, encode_paste};
pub use modes::{CursorShape, Modes, MouseMode, ScreenKind};
pub use pos::{CellPos, ColRange, CursorState, LineNo, LinePos};
pub use row::Row;
pub use term::{DEFAULT_SCROLLBACK, Term};
