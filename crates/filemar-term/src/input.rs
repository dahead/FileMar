//! Keys and mouse events → the bytes a program in the terminal expects (xterm encoding).
//!
//! Printable text is sent as it is typed (UTF-8, with ESC in front while Alt is held); this module covers the keys
//! without text of their own and Ctrl/Alt combinations.

use super::modes::{Modes, MouseMode};
use super::pos::CellPos;
use std::io::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A character key pressed together with Ctrl and/or Alt.
    Char(char),
    Enter,
    Tab,
    Backspace,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    F(FunctionKey),
}

/// One of the function keys F1 … F12.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FunctionKey(u8);

impl FunctionKey {
    /// The key F`number`; `None` unless `number` is 1 … 12.
    pub fn new(number: u8) -> Option<FunctionKey> {
        (1..=12).contains(&number).then_some(FunctionKey(number))
    }

    /// 1 for F1 … 12 for F12.
    pub fn number(self) -> u8 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

impl Mods {
    /// xterm's modifier parameter: 1 + shift + 2·alt + 4·ctrl (1 = none).
    fn param(self) -> u8 {
        1 + self.shift as u8 + 2 * self.alt as u8 + 4 * self.ctrl as u8
    }
}

/// Appends the bytes for `key` to `out`; false if the key sends nothing.
pub fn encode_key(key: Key, mods: Mods, modes: &Modes, out: &mut Vec<u8>) -> bool {
    let m = mods.param();
    let esc_if_alt = |out: &mut Vec<u8>| {
        if mods.alt {
            out.push(0x1b);
        }
    };
    match key {
        Key::Char(c) => return encode_char(c, mods, out),
        Key::Enter => {
            esc_if_alt(out);
            out.push(b'\r');
        }
        Key::Tab if mods.shift => out.extend_from_slice(b"\x1b[Z"),
        Key::Tab => {
            esc_if_alt(out);
            out.push(b'\t');
        }
        Key::Backspace => {
            esc_if_alt(out);
            out.push(if mods.ctrl { 0x08 } else { 0x7f });
        }
        Key::Escape => {
            esc_if_alt(out);
            out.push(0x1b);
        }
        Key::Up | Key::Down | Key::Right | Key::Left | Key::Home | Key::End => {
            let c = match key {
                Key::Up => b'A',
                Key::Down => b'B',
                Key::Right => b'C',
                Key::Left => b'D',
                Key::Home => b'H',
                _ => b'F',
            };
            if m > 1 {
                let _ = write!(out, "\x1b[1;{m}{}", c as char);
            } else if modes.app_cursor {
                out.extend_from_slice(&[0x1b, b'O', c]);
            } else {
                out.extend_from_slice(&[0x1b, b'[', c]);
            }
        }
        Key::Insert | Key::Delete | Key::PageUp | Key::PageDown => {
            let n = match key {
                Key::Insert => 2,
                Key::Delete => 3,
                Key::PageUp => 5,
                _ => 6,
            };
            tilde(n, m, out);
        }
        Key::F(f) => match usize::from(f.number()) {
            n @ 1..=4 => {
                let c = b"PQRS"[n - 1] as char;
                if m > 1 {
                    let _ = write!(out, "\x1b[1;{m}{c}");
                } else {
                    let _ = write!(out, "\x1bO{c}");
                }
            }
            n => tilde([15, 17, 18, 19, 20, 21, 23, 24][n - 5], m, out),
        },
    }
    true
}

fn tilde(n: u8, m: u8, out: &mut Vec<u8>) {
    if m > 1 {
        let _ = write!(out, "\x1b[{n};{m}~");
    } else {
        let _ = write!(out, "\x1b[{n}~");
    }
}

/// Ctrl+character → control code; Alt+character → ESC + character.
fn encode_char(c: char, mods: Mods, out: &mut Vec<u8>) -> bool {
    if mods.ctrl {
        let code = match c.to_ascii_lowercase() {
            c @ 'a'..='z' => c as u8 - b'a' + 1,
            ' ' | '@' | '2' => 0,
            '[' | '3' => 0x1b,
            '\\' | '4' => 0x1c,
            ']' | '5' => 0x1d,
            '^' | '6' => 0x1e,
            '_' | '/' | '-' | '7' => 0x1f,
            '8' | '?' => 0x7f,
            _ => return false,
        };
        if mods.alt {
            out.push(0x1b);
        }
        out.push(code);
        return true;
    }
    if mods.alt {
        out.push(0x1b);
        let mut buf = [0; 4];
        out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        return true;
    }
    false
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    /// Motion without a button (mode 1003).
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseEvent {
    Press(MouseButton),
    Release(MouseButton),
    /// Pointer moved to another cell (with the button held, or [`MouseButton::None`]).
    Motion(MouseButton),
    WheelUp,
    WheelDown,
}

/// Appends a mouse report for the cell `at` if the program asked for this kind of event.
pub fn encode_mouse(event: MouseEvent, at: CellPos, mods: Mods, modes: &Modes, out: &mut Vec<u8>) -> bool {
    let wanted = match (event, modes.mouse) {
        (_, MouseMode::Off) => false,
        (MouseEvent::Motion(MouseButton::None), mode) => mode == MouseMode::Motion,
        (MouseEvent::Motion(_), mode) => mode != MouseMode::Click,
        _ => true,
    };
    if !wanted {
        return false;
    }
    let button = |b: MouseButton| match b {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
        MouseButton::None => 3,
    };
    let (mut code, release) = match event {
        MouseEvent::Press(b) => (button(b), false),
        MouseEvent::Release(b) => (button(b), true),
        MouseEvent::Motion(b) => (button(b) + 32, false),
        MouseEvent::WheelUp => (64, false),
        MouseEvent::WheelDown => (65, false),
    };
    code += 4 * mods.shift as u32 + 8 * mods.alt as u32 + 16 * mods.ctrl as u32;
    if modes.sgr_mouse {
        let end = if release { 'm' } else { 'M' };
        let _ = write!(out, "\x1b[<{code};{};{}{end}", at.col + 1, at.row + 1);
    } else {
        // Classic encoding: release has no button, coordinates are limited to 223.
        let code = if release { 3 + (code & !3) } else { code };
        let pos = |v: usize| (v.min(222) + 33) as u8;
        out.extend_from_slice(&[0x1b, b'[', b'M', (code + 32) as u8, pos(at.col), pos(at.row)]);
    }
    true
}

/// Text for pasting: line breaks become carriage returns, and with bracketed paste the text is framed so the shell
/// does not run it line by line (ESC inside the text is dropped, so it cannot end the frame early).
pub fn encode_paste(text: &str, modes: &Modes, out: &mut Vec<u8>) {
    if modes.bracketed_paste {
        out.extend_from_slice(b"\x1b[200~");
    }
    let mut last_cr = false;
    for b in text.bytes() {
        match b {
            0x1b if modes.bracketed_paste => {}
            b'\n' if last_cr => {}
            b'\n' => out.push(b'\r'),
            _ => out.push(b),
        }
        last_cr = b == b'\r';
    }
    if modes.bracketed_paste {
        out.extend_from_slice(b"\x1b[201~");
    }
}
