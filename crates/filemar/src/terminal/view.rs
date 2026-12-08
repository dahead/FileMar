//! What a terminal view shows of its emulator and how keys and the pointer move it, without GPUI's contexts: the
//! scroll back, the selection, the pointer's gesture, the grid's place on screen, the input method's composed text and
//! the rows' paint cache. Methods that read the emulator take it and return the bytes for the shell, so the session
//! writes them. The pointer selects (double click: word, triple click: line) or, when the program asked for it, is
//! reported to the program.

use super::input::{mods, mouse_button};
use super::rows::RowCaches;
use filemar_platform::pty::PtySize;
use filemar_term::{self as terminal, CellPos, LinePos, Mods, MouseButton, MouseEvent, MouseMode, ScreenKind, Term};
use gpui::{MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollDelta, ScrollWheelEvent, Size};

/// A cell, word or line: its first and last cell.
pub(super) type Unit = (LinePos, LinePos);

/// A selected range: the unit under the anchor (cell, word or line) and the unit under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Selection {
    anchor: Unit,
    head: Unit,
}

impl Selection {
    /// First and last selected cell.
    fn range(&self) -> Unit {
        (self.anchor.0.min(self.head.0), self.anchor.1.max(self.head.1))
    }
}

/// What a selection grows by while dragging.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SelectBy {
    #[default]
    Cell,
    Word,
    Line,
}

impl SelectBy {
    /// What the `clicks`-th click in a row selects: cell, word, line, then cell again.
    fn from_clicks(clicks: usize) -> SelectBy {
        match clicks.max(1) % 3 {
            1 => SelectBy::Cell,
            2 => SelectBy::Word,
            _ => SelectBy::Line,
        }
    }
}

/// What the pointer is doing.
#[derive(Default)]
struct Gesture {
    select_by: SelectBy,
    /// Unit under the press that started a selection drag.
    anchor: Option<Unit>,
    /// Button held for mouse reporting, and the cell last reported.
    held: Option<MouseButton>,
    last_cell: CellPos,
    /// Fractional wheel lines not applied yet.
    wheel: f32,
}

/// What a press did.
pub(super) enum Press {
    /// Reported to the program: these bytes.
    Report(Vec<u8>),
    /// Started a selection.
    Select,
    Ignored,
}

/// What moving the pointer with a button held did.
pub(super) enum Drag {
    Report(Vec<u8>),
    /// The selection changed.
    Selected,
    Unchanged,
}

/// Which way a page through the history goes: up to older lines or down to newer ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PageDirection {
    Up,
    Down,
}

#[derive(Default)]
pub(crate) struct TermView {
    /// Lines scrolled back into the history (0 = following the output).
    scroll: usize,
    selection: Option<Selection>,
    gesture: Gesture,
    /// Top-left of the grid and the size of one cell (set when laying out; used for hit-testing).
    origin: Point<Pixels>,
    cell: Size<Pixels>,
    /// Grid size last sent to the shell.
    size: Option<PtySize>,
    /// Text being composed by an input method (shown at the cursor).
    marked: Option<String>,
    rows: RowCaches,
}

impl TermView {
    pub(crate) fn has_selection(&self) -> bool {
        self.selection.is_some()
    }

    /// First and last selected cell, if anything is selected.
    pub(super) fn selection_range(&self) -> Option<Unit> {
        self.selection.map(|s| s.range())
    }

    /// The selected text, if any.
    pub(super) fn selected_text(&self, term: &Term) -> Option<String> {
        let (a, b) = self.selection_range()?;
        Some(term.text(a, b))
    }

    /// Input was typed: follow the output again and end the selection (like Windows Terminal).
    pub(super) fn follow_output(&mut self) {
        self.scroll = 0;
        self.selection = None;
    }

    /// The history was emptied (Clear scrollback).
    pub(super) fn clear(&mut self) {
        self.scroll = 0;
        self.selection = None;
    }

    /// The lines scrolled back, kept within the history of `history_len` lines.
    pub(super) fn clamp_scroll(&mut self, history_len: usize) -> usize {
        self.scroll = self.scroll.min(history_len);
        self.scroll
    }

    /// One page up or down through the history (Shift+PageUp/PageDown).
    pub(super) fn page(&mut self, direction: PageDirection, term: &Term) {
        let page = term.lines().saturating_sub(1).max(1);
        let history = term.history_len();
        self.scroll = match direction {
            PageDirection::Up => (self.scroll + page).min(history),
            PageDirection::Down => self.scroll.saturating_sub(page),
        };
    }

    /// Where the grid is on screen; called when laying out.
    pub(super) fn place(&mut self, origin: Point<Pixels>, cell: Size<Pixels>) {
        self.origin = origin;
        self.cell = cell;
    }

    pub(super) fn origin(&self) -> Point<Pixels> {
        self.origin
    }

    pub(super) fn cell(&self) -> Size<Pixels> {
        self.cell
    }

    /// Records the grid size the view now has; true if it differs from the last one (the shell must hear of it).
    pub(super) fn take_size(&mut self, size: PtySize) -> bool {
        let changed = self.size != Some(size);
        self.size = Some(size);
        changed
    }

    pub(super) fn marked(&self) -> Option<&str> {
        self.marked.as_deref()
    }

    pub(super) fn set_marked(&mut self, text: Option<String>) {
        self.marked = text;
    }

    /// The rows' paint cache, taken for a frame and put back after painting.
    pub(super) fn take_rows(&mut self) -> RowCaches {
        std::mem::take(&mut self.rows)
    }

    pub(super) fn put_rows(&mut self, rows: RowCaches) {
        self.rows = rows;
    }

    /// A button or the wheel is held: the pointer is followed outside the view, too.
    pub(super) fn tracking(&self) -> bool {
        self.gesture.anchor.is_some() || self.gesture.held.is_some()
    }

    /// The cell under `pos` (clamped to the grid).
    fn cell_at(&self, pos: Point<Pixels>, cols: usize, lines: usize) -> CellPos {
        let rel = pos - self.origin;
        let w = f32::from(self.cell.width).max(1.0);
        let h = f32::from(self.cell.height).max(1.0);
        let col = (f32::from(rel.x) / w).floor().clamp(0.0, cols as f32 - 1.0) as usize;
        let row = (f32::from(rel.y) / h).floor().clamp(0.0, lines as f32 - 1.0) as usize;
        CellPos { row, col }
    }

    /// Cell, word or line under `cell` as a selection unit.
    fn unit_at(&self, term: &Term, cell: CellPos, by: SelectBy) -> Unit {
        let line = term.view_line(self.scroll, cell.row);
        let at = LinePos { line, col: cell.col };
        let cols = |first, last| (LinePos { line, col: first }, LinePos { line, col: last });
        match by {
            SelectBy::Line => cols(0, term.cols() - 1),
            SelectBy::Word => term.word_at(at).map_or((at, at), |word| cols(word.first, word.last)),
            SelectBy::Cell => (at, at),
        }
    }

    /// A button went down: reported to a program that asked for the mouse (unless Shift is held), else the left
    /// button starts a selection by cell, word or line (the right button opens the area's context menu).
    pub(super) fn press(&mut self, e: &MouseDownEvent, term: &Term) -> Press {
        let cell = self.cell_at(e.position, term.cols(), term.lines());
        let modes = term.modes();
        if modes.mouse != MouseMode::Off && !e.modifiers.shift {
            let Some(b) = mouse_button(e.button) else { return Press::Ignored };
            let mut out = Vec::new();
            terminal::encode_mouse(MouseEvent::Press(b), cell, mods(e.modifiers), modes, &mut out);
            self.gesture.held = Some(b);
            self.gesture.last_cell = cell;
            return Press::Report(out);
        }
        if e.button != gpui::MouseButton::Left {
            return Press::Ignored;
        }
        let by = SelectBy::from_clicks(e.click_count);
        self.gesture.select_by = by;
        let unit = self.unit_at(term, cell, by);
        self.selection = (by != SelectBy::Cell).then_some(Selection { anchor: unit, head: unit });
        self.gesture.anchor = Some(unit);
        Press::Select
    }

    /// The pointer moved while a button is held (anywhere in the window): reported motion or the selection.
    pub(super) fn drag(&mut self, at: Point<Pixels>, term: &Term) -> Drag {
        let cell = self.cell_at(at, term.cols(), term.lines());
        if let Some(held) = self.gesture.held {
            return Drag::Report(self.report_motion(term, held, cell, Mods::default()));
        }
        let Some(anchor) = self.gesture.anchor else { return Drag::Unchanged };
        let head = self.unit_at(term, cell, self.gesture.select_by);
        if self.gesture.select_by != SelectBy::Cell || anchor != head {
            let selection = Some(Selection { anchor, head });
            if self.selection != selection {
                self.selection = selection;
                return Drag::Selected;
            }
        }
        Drag::Unchanged
    }

    /// The button went up (anywhere in the window): the release for a program that has the mouse.
    pub(super) fn release(&mut self, term: &Term) -> Vec<u8> {
        self.gesture.anchor = None;
        let mut out = Vec::new();
        if let Some(b) = self.gesture.held.take() {
            terminal::encode_mouse(
                MouseEvent::Release(b),
                self.gesture.last_cell,
                Mods::default(),
                term.modes(),
                &mut out,
            );
        }
        out
    }

    /// Hovering without a button: reported to programs that track all motion (mode 1003).
    pub(super) fn hover(&mut self, e: &MouseMoveEvent, term: &Term) -> Vec<u8> {
        if e.pressed_button.is_some() || term.modes().mouse == MouseMode::Off || e.modifiers.shift {
            return Vec::new();
        }
        let cell = self.cell_at(e.position, term.cols(), term.lines());
        self.report_motion(term, MouseButton::None, cell, mods(e.modifiers))
    }

    fn report_motion(&mut self, term: &Term, held: MouseButton, cell: CellPos, m: Mods) -> Vec<u8> {
        let mut out = Vec::new();
        if cell == self.gesture.last_cell {
            return out;
        }
        self.gesture.last_cell = cell;
        terminal::encode_mouse(MouseEvent::Motion(held), cell, m, term.modes(), &mut out);
        out
    }

    /// Wheel: reported to the program, arrow keys in full-screen programs without mouse support, else the history.
    /// `None` while the wheel has not moved a whole line yet.
    pub(super) fn wheel(&mut self, e: &ScrollWheelEvent, term: &Term) -> Option<Vec<u8>> {
        let delta = match e.delta {
            ScrollDelta::Lines(l) => l.y,
            ScrollDelta::Pixels(p) => f32::from(p.y) / f32::from(self.cell.height).max(1.0),
        };
        self.gesture.wheel += delta;
        let steps = self.gesture.wheel.trunc() as isize;
        self.gesture.wheel -= steps as f32;
        if steps == 0 {
            return None;
        }
        let modes = term.modes();
        let cell = self.cell_at(e.position, term.cols(), term.lines());
        let m = mods(e.modifiers);
        let mut out = Vec::new();
        for _ in 0..steps.unsigned_abs() {
            let up = steps > 0;
            if modes.mouse != MouseMode::Off {
                let ev = if up { MouseEvent::WheelUp } else { MouseEvent::WheelDown };
                terminal::encode_mouse(ev, cell, m, modes, &mut out);
            } else if modes.screen == ScreenKind::Alternate {
                let key = if up { terminal::Key::Up } else { terminal::Key::Down };
                terminal::encode_key(key, Mods::default(), modes, &mut out);
            } else {
                let history = term.history_len();
                self.scroll = if up { (self.scroll + 1).min(history) } else { self.scroll.saturating_sub(1) };
            }
        }
        Some(out)
    }
}
