//! Input for a focused terminal: keys and typed text become shell input, Ctrl+C copies when something is selected
//! (else it interrupts), Ctrl+V / Ctrl+Shift+V paste, Shift+PageUp/PageDown scroll the history. The pointer
//! selects (double click: word, triple click: line) or, when the program asked for it, is reported to the program.

use super::TermSession;
use super::view::Selection;
use egui::{Event, Key, Modifiers, MouseWheelUnit, PointerButton, Response};
use filemar_core::terminal::input::{self as enc, Mods, MouseButton, MouseEvent};
use filemar_core::terminal::{Modes, MouseMode};

/// Presses closer than this (seconds) on the same cell count as double / triple click.
const DOUBLE_CLICK: f64 = 0.4;

/// What the keyboard handling asks the caller to do besides sending input.
#[derive(Default)]
pub struct KeyOutcome {
    /// Copy this text to the clipboard.
    pub copy: Option<String>,
    /// Ask the window for the clipboard text (it arrives as a paste event).
    pub request_paste: bool,
}

fn mods(m: Modifiers) -> Mods {
    Mods { shift: m.shift, alt: m.alt, ctrl: m.ctrl }
}

/// Takes the keyboard events of this frame for the terminal, except the shortcuts `reserved` keeps for the app.
pub fn keyboard(
    ctx: &egui::Context,
    s: &mut TermSession,
    reserved: &dyn Fn(Key, Option<Key>, Modifiers) -> bool,
) -> KeyOutcome {
    let modes = s.modes();
    let page = s.term().lines().saturating_sub(1).max(1) as isize;
    let has_selection = s.view.selection.is_some();
    let mut out = Vec::new();
    let mut outcome = KeyOutcome::default();
    let (mut copy, mut scroll) = (false, 0isize);
    ctx.input_mut(|i| {
        let held = i.modifiers;
        i.events.retain(|event| match event {
            Event::Key { key, physical_key, pressed, modifiers, .. } => {
                if reserved(*key, *physical_key, *modifiers) {
                    return true;
                }
                if *pressed {
                    match (key, modifiers) {
                        (Key::C, m) if m.ctrl && m.shift => copy = true,
                        (Key::V, m) if m.ctrl && m.shift => outcome.request_paste = true,
                        (Key::PageUp, m) if m.shift_only() => scroll += page,
                        (Key::PageDown, m) if m.shift_only() => scroll -= page,
                        _ => {
                            if let Some(k) = map_key(*key, *modifiers) {
                                enc::encode_key(k, mods(*modifiers), &modes, &mut out);
                            }
                        }
                    }
                }
                false
            }
            Event::Text(text) => {
                if held.alt && !held.ctrl {
                    out.push(0x1b);
                }
                out.extend_from_slice(text.as_bytes());
                false
            }
            Event::Copy => {
                if has_selection {
                    copy = true;
                } else {
                    out.push(0x03);
                }
                false
            }
            Event::Cut => {
                // Ctrl+X, or Shift+Delete on Windows.
                if held.ctrl {
                    out.push(0x18);
                } else {
                    out.extend_from_slice(b"\x1b[3;2~");
                }
                false
            }
            Event::Paste(text) => {
                enc::encode_paste(text, &modes, &mut out);
                false
            }
            _ => true,
        });
    });
    if copy && let Some(sel) = s.view.selection {
        let (a, b) = sel.range();
        outcome.copy = Some(s.term().text(a, b));
    }
    if scroll != 0 {
        let history = s.term().history_len() as isize;
        s.view.scroll = (s.view.scroll as isize + scroll).clamp(0, history) as usize;
    }
    if !out.is_empty() {
        // Typing follows the output again and ends the selection (like Windows Terminal).
        s.view.scroll = 0;
        s.view.selection = None;
        s.write(out);
    }
    outcome
}

/// egui key → terminal key. Plain characters come as text events instead; AltGr (Ctrl+Alt on Windows) too.
fn map_key(key: Key, m: Modifiers) -> Option<enc::Key> {
    use enc::Key as K;
    Some(match key {
        Key::Enter => K::Enter,
        Key::Tab => K::Tab,
        Key::Backspace => K::Backspace,
        Key::Escape => K::Escape,
        Key::ArrowUp => K::Up,
        Key::ArrowDown => K::Down,
        Key::ArrowLeft => K::Left,
        Key::ArrowRight => K::Right,
        Key::Home => K::Home,
        Key::End => K::End,
        Key::PageUp => K::PageUp,
        Key::PageDown => K::PageDown,
        Key::Insert => K::Insert,
        Key::Delete => K::Delete,
        Key::F1 => K::F(1),
        Key::F2 => K::F(2),
        Key::F3 => K::F(3),
        Key::F4 => K::F(4),
        Key::F5 => K::F(5),
        Key::F6 => K::F(6),
        Key::F7 => K::F(7),
        Key::F8 => K::F(8),
        Key::F9 => K::F(9),
        Key::F10 => K::F(10),
        Key::F11 => K::F(11),
        Key::F12 => K::F(12),
        // Plain and Alt characters arrive as text; Ctrl+Alt is AltGr on Windows (text as well).
        _ if !m.ctrl || m.alt => return None,
        _ => K::Char(key_char(key)?),
    })
}

/// The character a key stands for in Ctrl combinations.
fn key_char(key: Key) -> Option<char> {
    let name = key.symbol_or_name();
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Some(c.to_ascii_lowercase()),
        _ if key == Key::Space => Some(' '),
        _ => None,
    }
}

/// Pointer handling over the terminal's `response`: focus, selection, mouse reports, wheel.
pub fn pointer(ui: &egui::Ui, response: &Response, s: &mut TermSession) {
    let modes = s.modes();
    let (cols, lines) = {
        let t = s.term();
        (t.cols(), t.lines())
    };
    let report = modes.mouse != MouseMode::Off;
    let mut out = Vec::new();
    let events: Vec<Event> = if response.hovered() || s.view.mouse_down.is_some() || response.dragged() {
        ui.input(|i| i.events.clone())
    } else {
        Vec::new()
    };
    for event in &events {
        match event {
            Event::PointerButton { pos, button, pressed, modifiers } if report && !modifiers.shift => {
                if *pressed && !response.rect.contains(*pos) {
                    continue;
                }
                let Some(b) = mouse_button(*button) else { continue };
                let (row, col) = s.view.cell_at(*pos, cols, lines);
                let ev = if *pressed { MouseEvent::Press(b) } else { MouseEvent::Release(b) };
                s.view.mouse_down = pressed.then_some(b);
                s.view.last_cell = (row, col);
                enc::encode_mouse(ev, col, row, mods(*modifiers), &modes, &mut out);
            }
            Event::PointerMoved(pos) if report && response.rect.contains(*pos) => {
                let (row, col) = s.view.cell_at(*pos, cols, lines);
                if (row, col) != s.view.last_cell {
                    s.view.last_cell = (row, col);
                    let held = s.view.mouse_down.unwrap_or(MouseButton::None);
                    let m = ui.input(|i| i.modifiers);
                    enc::encode_mouse(MouseEvent::Motion(held), col, row, mods(m), &modes, &mut out);
                }
            }
            _ => {}
        }
    }
    wheel(ui, response, s, &modes, cols, lines, &mut out);
    let shift = ui.input(|i| i.modifiers.shift);
    if !report || shift {
        select(ui, response, s, cols, lines);
    }
    if !out.is_empty() {
        s.write(out);
    }
}

fn mouse_button(b: PointerButton) -> Option<MouseButton> {
    match b {
        PointerButton::Primary => Some(MouseButton::Left),
        PointerButton::Middle => Some(MouseButton::Middle),
        PointerButton::Secondary => Some(MouseButton::Right),
        _ => None,
    }
}

/// Wheel: reported to the program, arrow keys in full-screen programs without mouse support, else the history.
fn wheel(
    ui: &egui::Ui,
    response: &Response,
    s: &mut TermSession,
    modes: &Modes,
    cols: usize,
    lines: usize,
    out: &mut Vec<u8>,
) {
    if !response.hovered() {
        return;
    }
    // Wheel events in lines (mice) or points (touchpads): one terminal line per wheel line.
    let delta: f32 = ui.input(|i| {
        i.events
            .iter()
            .map(|e| match e {
                Event::MouseWheel { unit: MouseWheelUnit::Line, delta, .. } => delta.y,
                Event::MouseWheel { unit: MouseWheelUnit::Point, delta, .. } => delta.y / s.view.cell.y.max(1.0),
                Event::MouseWheel { unit: MouseWheelUnit::Page, delta, .. } => delta.y * lines as f32,
                _ => 0.0,
            })
            .sum()
    });
    if delta == 0.0 {
        return;
    }
    s.view.wheel += delta;
    let steps = s.view.wheel.trunc() as isize;
    s.view.wheel -= steps as f32;
    if steps == 0 {
        return;
    }
    let pos = ui.input(|i| i.pointer.hover_pos()).unwrap_or(response.rect.min);
    let (row, col) = s.view.cell_at(pos, cols, lines);
    let m = mods(ui.input(|i| i.modifiers));
    for _ in 0..steps.unsigned_abs() {
        let up = steps > 0;
        if modes.mouse != MouseMode::Off {
            let ev = if up { MouseEvent::WheelUp } else { MouseEvent::WheelDown };
            enc::encode_mouse(ev, col, row, m, modes, out);
        } else if modes.alt_screen {
            let key = if up { enc::Key::Up } else { enc::Key::Down };
            enc::encode_key(key, Mods::default(), modes, out);
        } else {
            let history = s.term().history_len();
            s.view.scroll = if up { (s.view.scroll + 1).min(history) } else { s.view.scroll.saturating_sub(1) };
        }
    }
}

/// Selecting text with the primary button: drag for cells, double click for words, triple click for lines.
fn select(ui: &egui::Ui, response: &Response, s: &mut TermSession, cols: usize, lines: usize) {
    let Some(pos) = response.interact_pointer_pos() else { return };
    let (row, col) = s.view.cell_at(pos, cols, lines);
    let line = s.term().view_line(s.view.scroll, row);
    let unit = |s: &TermSession, by: u8| -> ((u64, usize), (u64, usize)) {
        match by {
            3 => ((line, 0), (line, cols - 1)),
            2 => s.term().word_at(line, col).map_or(((line, col), (line, col)), |(a, b)| ((line, a), (line, b))),
            _ => ((line, col), (line, col)),
        }
    };
    let (pressed, now) = ui.input(|i| (i.pointer.button_pressed(PointerButton::Primary), i.time));
    if pressed {
        // Count clicks on press (egui reports double clicks on release, too late to select while dragging).
        let (last, at, count) = s.view.last_press;
        let clicks = if now - last < DOUBLE_CLICK && at == (row, col) { count % 3 + 1 } else { 1 };
        s.view.last_press = (now, (row, col), clicks);
        s.view.select_by = clicks;
        let u = unit(s, clicks);
        s.view.selection = (clicks > 1).then_some(Selection { anchor: u, head: u });
        s.view.drag_anchor = Some(u);
    } else if response.dragged_by(PointerButton::Primary)
        && let Some(anchor) = s.view.drag_anchor
    {
        let head = unit(s, s.view.select_by.max(1));
        if s.view.select_by > 1 || anchor != head {
            s.view.selection = Some(Selection { anchor, head });
        }
    }
    if !ui.input(|i| i.pointer.primary_down()) {
        s.view.drag_anchor = None;
    }
}
