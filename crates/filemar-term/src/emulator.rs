//! What escape sequences do: `vtparse` splits the shell's output into printable characters, C0/C1 controls, ESC,
//! CSI and OSC sequences and hands them to an [`Emulator`], which borrows the terminal's parts for one `feed` and
//! sends each action to the part it concerns: the [`Screen`], the [`Writer`] (cursor and printing) or the
//! [`Host`] (title, folder, replies).

use super::cell::Cell;
use super::csi::{self, Params};
use super::grid::Leaving;
use super::host::Host;
use super::modes::{CursorShape, Modes, MouseMode, ScreenKind};
use super::screen::Screen;
use super::writer::{SaveCursor, Writer};
use vtparse::{CsiParam, VTActor};

pub(crate) struct Emulator<'a> {
    screen: &'a mut Screen,
    writer: &'a mut Writer,
    host: &'a mut Host,
}

impl<'a> Emulator<'a> {
    pub(crate) fn new(screen: &'a mut Screen, writer: &'a mut Writer, host: &'a mut Host) -> Self {
        Emulator { screen, writer, host }
    }

    fn c0_or_c1(&mut self, control: u8) {
        match control {
            0x08 => self.writer.backspace(),
            0x09 => self.writer.tab_forward(self.screen, 1),
            0x0A..=0x0C => {
                if self.screen.modes().newline {
                    self.writer.carriage_return();
                }
                self.writer.linefeed(self.screen);
            }
            0x0D => self.writer.carriage_return(),
            0x0E => self.writer.shift(1),
            0x0F => self.writer.shift(0),
            0x84 => self.writer.linefeed(self.screen),
            0x85 => {
                self.writer.carriage_return();
                self.writer.linefeed(self.screen);
            }
            0x88 => self.screen.set_tab(self.writer.position().1),
            0x8D => self.writer.reverse_index(self.screen),
            // BEL (0x07) and the rest: nothing.
            _ => {}
        }
    }

    fn esc(&mut self, intermediates: &[u8], byte: u8) {
        match (intermediates, byte) {
            ([], b'7') => self.writer.save(self.screen),
            ([], b'8') => self.writer.restore(self.screen),
            ([], b'D') => self.writer.linefeed(self.screen),
            ([], b'E') => {
                self.writer.carriage_return();
                self.writer.linefeed(self.screen);
            }
            ([], b'H') => self.screen.set_tab(self.writer.position().1),
            ([], b'M') => self.writer.reverse_index(self.screen),
            ([], b'c') => self.reset(),
            ([], b'=') => self.screen.modes_mut().app_keypad = true,
            ([], b'>') => self.screen.modes_mut().app_keypad = false,
            ([b'('], set) => self.writer.designate(0, set == b'0'),
            ([b')'], set) => self.writer.designate(1, set == b'0'),
            ([b'#'], b'8') => {
                // DECALN: fill the screen with 'E' (alignment test).
                for row in self.screen.grid_mut().rows_mut() {
                    row.cells_mut().fill(Cell { ch: 'E', ..Cell::BLANK });
                    row.touch();
                }
                self.writer.goto(self.screen, 0, 0);
            }
            _ => {}
        }
    }

    fn osc(&mut self, params: &[&[u8]]) {
        let Some(&code) = params.first() else { return };
        match code {
            b"0" | b"2" => self.host.set_title(&params[1..]),
            b"7" => {
                if let Some(url) = params.get(1) {
                    self.host.report_folder(url);
                }
            }
            _ => {}
        }
    }

    fn csi(&mut self, raw: &[CsiParam], byte: u8) {
        let p = Params::parse(raw);
        let (row, col) = self.writer.position();
        let (cols, lines) = (self.screen.cols(), self.screen.lines());
        let (top, bottom) = self.screen.region();
        let (screen, writer) = (&mut *self.screen, &mut *self.writer);
        match (p.private(), p.inter(), byte) {
            (0, 0, b'@') => screen.grid_mut().insert_cells(row, col, p.n(0), writer.blank()),
            (0, 0, b'A') => writer.goto(screen, row.saturating_sub(p.n(0)).max(if row >= top { top } else { 0 }), col),
            (0, 0, b'B' | b'e') => {
                let bottom = if row < bottom { bottom } else { lines };
                writer.goto(screen, (row + p.n(0)).min(bottom - 1), col);
            }
            (0, 0, b'C' | b'a') => writer.goto(screen, row, col + p.n(0)),
            (0, 0, b'D') => writer.goto(screen, row, col.saturating_sub(p.n(0))),
            (0, 0, b'E') => writer.goto(screen, (row + p.n(0)).min(bottom.max(row + 1) - 1), 0),
            (0, 0, b'F') => writer.goto(screen, row.saturating_sub(p.n(0)).max(top.min(row)), 0),
            (0, 0, b'G' | b'`') => writer.goto(screen, row, p.n(0) - 1),
            (0, 0, b'H' | b'f') => writer.goto_origin(screen, p.n(0) - 1, p.n(1) - 1),
            (0, 0, b'I') => writer.tab_forward(screen, p.n(0)),
            (0 | b'?', 0, b'J') => self.erase_display(p.raw(0)),
            (0 | b'?', 0, b'K') => self.erase_line(p.raw(0)),
            (0, 0, b'L') => self.insert_lines(p.n(0)),
            (0, 0, b'M') => self.delete_lines(p.n(0)),
            (0, 0, b'P') => screen.grid_mut().delete_cells(row, col, p.n(0), writer.blank()),
            (0, 0, b'S') => screen.scroll_up(p.n(0), writer.blank()),
            (0, 0, b'T') if p.len() <= 1 => screen.scroll_down(p.n(0), writer.blank()),
            (0, 0, b'X') => {
                screen.grid_mut().erase(row, col, col + p.n(0), writer.blank());
                writer.clear_wrap();
            }
            (0, 0, b'Z') => writer.tab_backward(screen, p.n(0)),
            (0, 0, b'b') => {
                let c = writer.last_char();
                for _ in 0..p.n(0).min(cols * lines) {
                    writer.print(screen, c);
                }
            }
            (0, 0, b'c') => self.host.reply(b"\x1b[?62;22c"),
            (b'>', 0, b'c') => self.host.reply(b"\x1b[>0;10;1c"),
            (0, 0, b'd') => writer.goto_origin(screen, p.n(0) - 1, col),
            (0, 0, b'g') => match p.raw(0) {
                0 => screen.clear_tab(col),
                3 => screen.clear_tabs(),
                _ => {}
            },
            (private, 0, b'h' | b'l') => {
                for &mode in p.values() {
                    self.set_mode(private == b'?', mode, byte == b'h');
                }
            }
            (0, 0, b'm') => csi::sgr(writer.pen_mut(), &p),
            (0, 0, b'n') => self.report(p.raw(0)),
            (0, b' ', b'q') => writer.set_shape(CursorShape::from_param(p.raw(0))),
            (0, b'!', b'p') => self.soft_reset(),
            (0, 0, b'r') => {
                let top = p.n(0) - 1;
                let bottom = (p.get(1, lines as u16) as usize).min(lines);
                if top + 1 < bottom {
                    screen.set_region(top, bottom);
                    writer.goto_origin(screen, 0, 0);
                }
            }
            (0, 0, b's') => writer.save(screen),
            (0, 0, b'u') => writer.restore(screen),
            (0, 0, b't') if p.raw(0) == 18 => self.host.reply_fmt(format_args!("\x1b[8;{lines};{cols}t")),
            _ => {}
        }
    }

    fn erase_display(&mut self, mode: u16) {
        let ((row, col), cols, lines, blank) =
            (self.writer.position(), self.screen.cols(), self.screen.lines(), self.writer.blank());
        let grid = self.screen.grid_mut();
        match mode {
            0 => {
                grid.erase(row, col, cols, blank);
                (row + 1..lines).for_each(|r| grid.erase(r, 0, cols, blank));
            }
            1 => {
                (0..row).for_each(|r| grid.erase(r, 0, cols, blank));
                grid.erase(row, 0, col + 1, blank);
            }
            2 => (0..lines).for_each(|r| grid.erase(r, 0, cols, blank)),
            3 => self.screen.clear_history(),
            _ => {}
        }
        self.writer.clear_wrap();
    }

    fn erase_line(&mut self, mode: u16) {
        let ((row, col), cols, blank) = (self.writer.position(), self.screen.cols(), self.writer.blank());
        let grid = self.screen.grid_mut();
        match mode {
            0 => grid.erase(row, col, cols, blank),
            1 => grid.erase(row, 0, col + 1, blank),
            2 => grid.erase(row, 0, cols, blank),
            _ => {}
        }
        self.writer.clear_wrap();
    }

    fn insert_lines(&mut self, n: usize) {
        let ((row, _), (top, bottom), blank) = (self.writer.position(), self.screen.region(), self.writer.blank());
        if row < top || row >= bottom {
            return;
        }
        self.screen.grid_mut().scroll_down(row, bottom, n, blank);
        self.writer.carriage_return();
    }

    fn delete_lines(&mut self, n: usize) {
        let ((row, _), (top, bottom), blank) = (self.writer.position(), self.screen.region(), self.writer.blank());
        if row < top || row >= bottom {
            return;
        }
        self.screen.grid_mut().scroll_up(row, bottom, n, blank, Leaving::Discard);
        self.writer.carriage_return();
    }

    fn set_mode(&mut self, private: bool, mode: u16, on: bool) {
        let m = self.screen.modes_mut();
        match (private, mode) {
            (false, 4) => m.insert = on,
            (false, 20) => m.newline = on,
            (true, 1) => m.app_cursor = on,
            (true, 6) => {
                m.origin = on;
                self.writer.goto_origin(self.screen, 0, 0);
            }
            (true, 7) => m.autowrap = on,
            (true, 25) => m.cursor_visible = on,
            (true, 47 | 1047) => self.writer.switch_screen(self.screen, screen_of(on), SaveCursor::No),
            (true, 1048) => {
                if on {
                    self.writer.save(self.screen);
                } else {
                    self.writer.restore(self.screen);
                }
            }
            (true, 1049) => self.writer.switch_screen(self.screen, screen_of(on), SaveCursor::Yes),
            (true, 1000) => m.mouse = if on { MouseMode::Click } else { MouseMode::Off },
            (true, 1002) => m.mouse = if on { MouseMode::Drag } else { MouseMode::Off },
            (true, 1003) => m.mouse = if on { MouseMode::Motion } else { MouseMode::Off },
            (true, 1004) => m.focus_events = on,
            (true, 1006) => m.sgr_mouse = on,
            (true, 2004) => m.bracketed_paste = on,
            _ => {}
        }
    }

    fn report(&mut self, what: u16) {
        match what {
            5 => self.host.reply(b"\x1b[0n"),
            6 => {
                let top = if self.screen.modes().origin { self.screen.region().0 } else { 0 };
                let (row, col) = self.writer.position();
                let (row, col) = (row - top.min(row) + 1, col + 1);
                self.host.reply_fmt(format_args!("\x1b[{row};{col}R"));
            }
            _ => {}
        }
    }

    /// DECSTR: modes, pen, scroll region and saved cursor back to their defaults; the screen stays.
    fn soft_reset(&mut self) {
        let screen = self.screen.modes().screen;
        *self.screen.modes_mut() = Modes { screen, ..Default::default() };
        let lines = self.screen.lines();
        self.screen.set_region(0, lines);
        self.writer.soft_reset();
    }

    /// Back to the initial state (RIS), keeping size and scrollback.
    fn reset(&mut self) {
        self.screen.reset();
        *self.writer = Writer::new();
        self.host.reset();
    }
}

impl VTActor for Emulator<'_> {
    fn print(&mut self, c: char) {
        self.writer.print(self.screen, c);
    }

    fn execute_c0_or_c1(&mut self, control: u8) {
        self.c0_or_c1(control);
    }

    fn dcs_hook(&mut self, _mode: u8, _params: &[i64], _intermediates: &[u8], _ignored: bool) {}

    fn dcs_put(&mut self, _byte: u8) {}

    fn dcs_unhook(&mut self) {}

    fn esc_dispatch(&mut self, _params: &[i64], intermediates: &[u8], _ignored: bool, byte: u8) {
        self.esc(intermediates, byte);
    }

    fn csi_dispatch(&mut self, params: &[CsiParam], _truncated: bool, byte: u8) {
        self.csi(params, byte);
    }

    fn osc_dispatch(&mut self, params: &[&[u8]]) {
        self.osc(params);
    }

    fn apc_dispatch(&mut self, _data: Vec<u8>) {}
}

/// The screen a set (`on`) or reset alternate-screen mode (47, 1047, 1049) asks for.
fn screen_of(on: bool) -> ScreenKind {
    if on { ScreenKind::Alternate } else { ScreenKind::Primary }
}
