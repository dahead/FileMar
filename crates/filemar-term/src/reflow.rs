//! Reflow on resize (primary screen): lines that wrapped automatically are joined and wrapped again at the new
//! width, so a narrower window does not cut text off and a wider one undoes the wrapping. Full-screen programs run
//! on the alternate screen and redraw themselves; that screen is only cut or padded.

use super::cell::{Cell, Width};
use super::marks::MarkRef;
use super::pos::CellPos;
use super::row::Row;

/// The rows of a reflow: the ones above the screen (all of them; the grid keeps as many as its history holds), the
/// screen, and the cursor on it.
pub(crate) struct Rewrapped {
    pub(crate) above: Vec<Row>,
    pub(crate) screen: Vec<Row>,
    pub(crate) cursor: CellPos,
}

/// Rewraps `old` (history and screen, oldest first) to `cols` columns; the last `lines` rows become the screen.
/// `cursor` is the cursor's cell, its row counted in `old`.
pub(crate) fn rewrap(mut old: Vec<Row>, cursor: CellPos, cols: usize, lines: usize) -> Rewrapped {
    let cursor_abs = cursor.row;
    // Screen rows below the cursor that hold nothing are not content: they would only push the text up.
    while old.len() > cursor_abs + 1 && old.last().is_some_and(|r| r.text_len() == 0 && !r.is_wrapped()) {
        old.pop();
    }

    let mut rows: Vec<Row> = Vec::with_capacity(old.len());
    let mut new_cursor = None;
    let mut line: Vec<Cell> = Vec::with_capacity(cols * 2);
    // Zero-width characters of the line's cells, which refer to them here (rewritten while the rows are joined).
    let mut marks: Vec<Box<str>> = Vec::new();
    let mut line_cursor: Option<usize> = None;
    for (i, mut row) in old.into_iter().enumerate() {
        let continues = row.is_wrapped();
        // Fast path (most lines): a whole line in one row that fits keeps its row. A longer row is cut (only blanks
        // go); a shorter one stays short – history rows need no padding, screen rows get it below.
        if !continues && line.is_empty() && i != cursor_abs && row.text_len() <= cols {
            if row.cells().len() > cols {
                row.cells_mut().truncate(cols);
                row.touch();
            }
            rows.push(row);
            continue;
        }
        let keep = if continues { row.cells().len() } else { row.text_len() };
        if i == cursor_abs {
            line_cursor = Some(line.len() + cursor.col);
        }
        let from = line.len();
        line.extend_from_slice(&row.cells()[..keep.min(row.cells().len())]);
        for cell in line[from..].iter_mut().filter(|c| c.marks.is_some()) {
            cell.marks = row.take_marks(cell).and_then(|taken| {
                marks.push(taken);
                MarkRef::to(marks.len() - 1)
            });
        }
        if !continues {
            wrap(&line, &mut marks, cols, line_cursor.take(), &mut rows, &mut new_cursor);
            line.clear();
            marks.clear();
        }
    }
    if !line.is_empty() || line_cursor.is_some() {
        wrap(&line, &mut marks, cols, line_cursor, &mut rows, &mut new_cursor);
    }

    // Always placed by `wrap`; should that ever fail, the cursor goes to the last row rather than to the oldest one.
    let new_cursor = new_cursor.unwrap_or(CellPos { row: rows.len().saturating_sub(1), col: 0 });
    // The screen ends with the last row; no row is dropped, so a cursor above the screen goes to its first row.
    let start = rows.len().saturating_sub(lines);
    let mut screen: Vec<Row> = rows.split_off(start);
    screen.resize_with(lines, || Row::new(cols, Cell::BLANK));
    for row in &mut screen {
        if row.cells().len() < cols {
            row.cells_mut().resize(cols, Cell::BLANK);
            row.touch();
        }
    }
    let cursor = CellPos { row: new_cursor.row.saturating_sub(start), col: new_cursor.col.min(cols - 1) };
    Rewrapped { above: rows, screen, cursor }
}

/// Wraps one logical line into rows of `cols` cells; a double-width character never splits across rows. `marks`
/// holds the zero-width characters of the line's cells (a cell's `marks` refers to its entry).
fn wrap(
    line: &[Cell],
    marks: &mut [Box<str>],
    cols: usize,
    cursor: Option<usize>,
    rows: &mut Vec<Row>,
    new_cursor: &mut Option<CellPos>,
) {
    let mut row = Row::new(cols, Cell::BLANK);
    let mut col = 0;
    let mut i = 0;
    while i < line.len() {
        let cell = line[i];
        let width = cell.width().cells();
        if col + width > cols {
            row.set_wrapped(true);
            rows.push(std::mem::replace(&mut row, Row::new(cols, Cell::BLANK)));
            col = 0;
        }
        if cursor == Some(i) {
            *new_cursor = Some(CellPos { row: rows.len(), col });
        } else if width == 2 && cursor == Some(i + 1) {
            // The cursor stands on the right half of a double-width character.
            *new_cursor = Some(CellPos { row: rows.len(), col: col + 1 });
        }
        row.cells_mut()[col] = Cell { marks: None, ..cell };
        if let Some(m) = cell.marks.and_then(|m| marks.get_mut(m.index())) {
            row.set_marks(col, std::mem::take(m));
        }
        if width == 2 {
            let spacer = Cell { ch: ' ', width: Width::WideTail, marks: None, ..cell };
            row.cells_mut()[col + 1] = line.get(i + 1).copied().unwrap_or(spacer);
            i += 1;
        }
        col += width;
        i += 1;
    }
    if let Some(c) = cursor.filter(|&c| c >= line.len()) {
        // The cursor stands behind the text (after the prompt): keep its distance, wrapping if needed.
        let at = col + (c - line.len());
        if at >= cols && col > 0 {
            row.set_wrapped(true);
            rows.push(std::mem::replace(&mut row, Row::new(cols, Cell::BLANK)));
            *new_cursor = Some(CellPos { row: rows.len(), col: (at - col).min(cols - 1) });
        } else {
            *new_cursor = Some(CellPos { row: rows.len(), col: at.min(cols - 1) });
        }
    }
    rows.push(row);
}
