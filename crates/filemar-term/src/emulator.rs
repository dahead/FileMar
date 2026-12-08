//! What escape sequences do: `vtparse` splits the shell's output into printable characters, C0/C1 controls, ESC,
//! CSI and OSC sequences and hands them to an [`Emulator`], which borrows the terminal's parts for one `feed` and
//! sends each action to the part it concerns: the [`Screen`], the [`Writer`] (cursor and printing) or the
//! [`Host`] (title, folder, replies).

use super::cell::Cell;
use super::charset::{Charset, Slot};
use super::csi::{self, Intermediate, Params, Private};
use super::grid::Leaving;
use super::host::Host;
use super::modes::{CursorShape, Modes, MouseMode, ScreenKind};
use super::pos::{CellPos, RowRange};
use super::request::{AnsiMode, DecMode, EraseDisplay, EraseRange, Mode, StatusReport, TabClear};
use super::screen::Screen;
use super::writer::Writer;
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
            0x0E => self.writer.shift(Slot::G1),
            0x0F => self.writer.shift(Slot::G0),
            0x84 => self.writer.linefeed(self.screen),
            0x85 => {
                self.writer.carriage_return();
                self.writer.linefeed(self.screen);
            }
            0x88 => self.screen.set_tab(self.writer.position().col),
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
            ([], b'H') => self.screen.set_tab(self.writer.position().col),
            ([], b'M') => self.writer.reverse_index(self.screen),
            ([], b'c') => self.reset(),
            ([], b'=') => self.screen.modes_mut().app_keypad = true,
            ([], b'>') => self.screen.modes_mut().app_keypad = false,
            ([b'('], set) => self.writer.designate(Slot::G0, Charset::from_final(set)),
            ([b')'], set) => self.writer.designate(Slot::G1, Charset::from_final(set)),
            ([b'#'], b'8') => {
                // DECALN: fill the screen with 'E' (alignment test).
                for row in self.screen.grid_mut().rows_mut() {
                    row.cells_mut().fill(Cell { ch: 'E', ..Cell::BLANK });
                    row.touch();
                }
                self.writer.goto(self.screen, CellPos::default());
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
        let at = self.writer.position();
        let CellPos { row, col } = at;
        let (cols, lines) = (self.screen.cols(), self.screen.lines());
        let RowRange { top, bottom } = self.screen.region();
        let (screen, writer) = (&mut *self.screen, &mut *self.writer);
        match (p.private(), p.inter(), byte) {
            (None, None, b'@') => screen.grid_mut().insert_cells(row, col, p.n(0), writer.blank()),
            (None, None, b'A') => {
                let top = if row >= top { top } else { 0 };
                writer.goto(screen, at.with_row(row.saturating_sub(p.n(0)).max(top)));
            }
            (None, None, b'B' | b'e') => {
                let bottom = if row < bottom { bottom } else { lines };
                writer.goto(screen, at.with_row((row + p.n(0)).min(bottom - 1)));
            }
            (None, None, b'C' | b'a') => writer.goto(screen, at.with_col(col + p.n(0))),
            (None, None, b'D') => writer.goto(screen, at.with_col(col.saturating_sub(p.n(0)))),
            (None, None, b'E') => {
                writer.goto(screen, CellPos { row: (row + p.n(0)).min(bottom.max(row + 1) - 1), col: 0 });
            }
            (None, None, b'F') => {
                writer.goto(screen, CellPos { row: row.saturating_sub(p.n(0)).max(top.min(row)), col: 0 });
            }
            (None, None, b'G' | b'`') => writer.goto(screen, at.with_col(p.n(0) - 1)),
            (None, None, b'H' | b'f') => writer.goto_origin(screen, CellPos { row: p.n(0) - 1, col: p.n(1) - 1 }),
            (None, None, b'I') => writer.tab_forward(screen, p.n(0)),
            (None | Some(Private::Question), None, b'J') => {
                if let Some(erase) = EraseDisplay::from_param(p.param(0)) {
                    self.erase_display(erase);
                }
            }
            (None | Some(Private::Question), None, b'K') => {
                if let Some(range) = EraseRange::from_param(p.param(0)) {
                    self.erase_line(range);
                }
            }
            (None, None, b'L') => self.insert_lines(p.n(0)),
            (None, None, b'M') => self.delete_lines(p.n(0)),
            (None, None, b'P') => screen.grid_mut().delete_cells(row, col, p.n(0), writer.blank()),
            (None, None, b'S') => screen.scroll_up(p.n(0), writer.blank()),
            (None, None, b'T') if p.len() <= 1 => screen.scroll_down(p.n(0), writer.blank()),
            (None, None, b'X') => {
                screen.grid_mut().erase(row, col..col + p.n(0), writer.blank());
                writer.clear_wrap();
            }
            (None, None, b'Z') => writer.tab_backward(screen, p.n(0)),
            (None, None, b'b') => {
                let c = writer.last_char();
                for _ in 0..p.n(0).min(cols * lines) {
                    writer.print(screen, c);
                }
            }
            (None, None, b'c') => self.host.reply(b"\x1b[?62;22c"),
            (Some(Private::Greater), None, b'c') => self.host.reply(b"\x1b[>0;10;1c"),
            (None, None, b'd') => writer.goto_origin(screen, at.with_row(p.n(0) - 1)),
            (None, None, b'g') => match TabClear::from_param(p.param(0)) {
                Some(TabClear::Here) => screen.clear_tab(col),
                Some(TabClear::All) => screen.clear_tabs(),
                None => {}
            },
            (private, None, b'h' | b'l') => {
                for &param in p.values() {
                    if let Some(mode) = Mode::from_param(private, param) {
                        self.set_mode(mode, byte == b'h');
                    }
                }
            }
            (None, None, b'm') => csi::sgr(writer.pen_mut(), &p),
            (None, None, b'n') => {
                if let Some(report) = StatusReport::from_param(p.param(0)) {
                    self.report(report);
                }
            }
            (None, Some(Intermediate::Space), b'q') => writer.set_shape(CursorShape::from_param(p.param(0))),
            (None, Some(Intermediate::Bang), b'p') => self.soft_reset(),
            (None, None, b'r') => {
                let region = RowRange { top: p.n(0) - 1, bottom: p.param(1).map_or(lines, usize::from).min(lines) };
                if region.top + 1 < region.bottom {
                    screen.set_region(region);
                    writer.goto_origin(screen, CellPos::default());
                }
            }
            (None, None, b's') => writer.save(screen),
            (None, None, b'u') => writer.restore(screen),
            (None, None, b't') if p.param(0) == Some(18) => {
                self.host.reply_fmt(format_args!("\x1b[8;{lines};{cols}t"));
            }
            _ => {}
        }
    }

    fn erase_display(&mut self, erase: EraseDisplay) {
        let (at, cols, lines, blank) =
            (self.writer.position(), self.screen.cols(), self.screen.lines(), self.writer.blank());
        match erase {
            EraseDisplay::Screen(range) => {
                let grid = self.screen.grid_mut();
                grid.erase(at.row, range.cols(at.col, cols), blank);
                range.whole_rows(at.row, lines).for_each(|row| grid.erase(row, 0..cols, blank));
            }
            EraseDisplay::History => self.screen.clear_history(),
        }
        self.writer.clear_wrap();
    }

    fn erase_line(&mut self, range: EraseRange) {
        let (at, cols, blank) = (self.writer.position(), self.screen.cols(), self.writer.blank());
        self.screen.grid_mut().erase(at.row, range.cols(at.col, cols), blank);
        self.writer.clear_wrap();
    }

    fn insert_lines(&mut self, n: usize) {
        let (row, region, blank) = (self.writer.position().row, self.screen.region(), self.writer.blank());
        if !region.contains(row) {
            return;
        }
        self.screen.grid_mut().scroll_down(RowRange { top: row, ..region }, n, blank);
        self.writer.carriage_return();
    }

    fn delete_lines(&mut self, n: usize) {
        let (row, region, blank) = (self.writer.position().row, self.screen.region(), self.writer.blank());
        if !region.contains(row) {
            return;
        }
        self.screen.grid_mut().scroll_up(RowRange { top: row, ..region }, n, blank, Leaving::Discard);
        self.writer.carriage_return();
    }

    fn set_mode(&mut self, mode: Mode, on: bool) {
        let m = self.screen.modes_mut();
        let mode = match mode {
            Mode::Ansi(AnsiMode::Insert) => return m.insert = on,
            Mode::Ansi(AnsiMode::Newline) => return m.newline = on,
            Mode::Dec(mode) => mode,
        };
        match mode {
            DecMode::AppCursor => m.app_cursor = on,
            DecMode::Origin => {
                m.origin = on;
                self.writer.goto_origin(self.screen, CellPos::default());
            }
            DecMode::Autowrap => m.autowrap = on,
            DecMode::CursorVisible => m.cursor_visible = on,
            DecMode::AltScreen(save) => self.writer.switch_screen(self.screen, screen_of(on), save),
            DecMode::SavedCursor => {
                if on {
                    self.writer.save(self.screen);
                } else {
                    self.writer.restore(self.screen);
                }
            }
            DecMode::MouseClick | DecMode::MouseDrag | DecMode::MouseMotion => {
                m.mouse = mode.mouse().filter(|_| on).unwrap_or(MouseMode::Off);
            }
            DecMode::FocusEvents => m.focus_events = on,
            DecMode::SgrMouse => m.sgr_mouse = on,
            DecMode::BracketedPaste => m.bracketed_paste = on,
        }
    }

    fn report(&mut self, report: StatusReport) {
        match report {
            StatusReport::Status => self.host.reply(b"\x1b[0n"),
            StatusReport::Cursor => {
                let top = if self.screen.modes().origin { self.screen.region().top } else { 0 };
                let CellPos { row, col } = self.writer.position();
                let (row, col) = (row - top.min(row) + 1, col + 1);
                self.host.reply_fmt(format_args!("\x1b[{row};{col}R"));
            }
        }
    }

    /// DECSTR: modes, pen, scroll region and saved cursor back to their defaults; the screen stays.
    fn soft_reset(&mut self) {
        let screen = self.screen.modes().screen;
        *self.screen.modes_mut() = Modes { screen, ..Default::default() };
        let lines = self.screen.lines();
        self.screen.set_region(RowRange { top: 0, bottom: lines });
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
