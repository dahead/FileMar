//! Reflow on resize (primary screen): lines that wrapped automatically are joined and wrapped again at the new
//! width, so a narrower window does not cut text off and a wider one undoes the wrapping. Full-screen programs run
//! on the alternate screen and redraw themselves; that screen is only cut or padded.

use super::grid::{Cell, Grid, Row, attrs};

/// Rewraps history and screen of `grid` to `cols` columns and `lines` rows. `cursor` is (row, column) on the
/// screen; returns the cursor's new position.
pub fn reflow(grid: &mut Grid, cols: usize, lines: usize, cursor: (usize, usize)) -> (usize, usize) {
    let history_len = grid.history.len();
    let mut old: Vec<Row> = grid.history.drain(..).collect();
    old.append(&mut grid.rows);
    let cursor_abs = history_len + cursor.0;
    // Screen rows below the cursor that hold nothing are not content: they would only push the text up.
    while old.len() > cursor_abs + 1 && old.last().is_some_and(|r| r.text_len() == 0 && !r.wrapped) {
        old.pop();
    }

    let mut rows: Vec<Row> = Vec::with_capacity(old.len());
    let mut new_cursor = None;
    let mut line: Vec<Cell> = Vec::with_capacity(cols * 2);
    // Zero-width characters of the line's cells, indexed by their `marks` (rewritten while the rows are joined).
    let mut marks: Vec<Box<str>> = Vec::new();
    let mut line_cursor: Option<usize> = None;
    for (i, mut row) in old.into_iter().enumerate() {
        let continues = row.wrapped;
        // Fast path (most lines): a whole line in one row that fits keeps its row. A longer row is cut (only blanks
        // go); a shorter one stays short – history rows need no padding, screen rows get it below.
        if !continues && line.is_empty() && i != cursor_abs && row.text_len() <= cols {
            if row.cells.len() > cols {
                row.cells.truncate(cols);
                row.dirty = true;
            }
            rows.push(row);
            continue;
        }
        let keep = if continues { row.cells.len() } else { row.text_len() };
        if i == cursor_abs {
            line_cursor = Some(line.len() + cursor.1);
        }
        let from = line.len();
        line.extend_from_slice(&row.cells[..keep.min(row.cells.len())]);
        for cell in line[from..].iter_mut().filter(|c| c.marks != 0) {
            marks.push(row.take_marks(cell));
            cell.marks = u16::try_from(marks.len()).unwrap_or(0);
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
    let new_cursor = new_cursor.unwrap_or((rows.len().saturating_sub(1), 0));
    // The screen ends with the last row; no row is dropped, so a cursor above the screen goes to its first row.
    let start = rows.len().saturating_sub(lines);
    let mut screen: Vec<Row> = rows.split_off(start);
    screen.resize_with(lines, || Row::new(cols, Cell::BLANK));
    for row in &mut screen {
        if row.cells.len() < cols {
            row.cells.resize(cols, Cell::BLANK);
            row.dirty = true;
        }
    }
    let excess = rows.len().saturating_sub(grid.max_history);
    grid.dropped += excess as u64;
    grid.history = rows
        .into_iter()
        .skip(excess)
        .map(|mut row| {
            row.trim();
            row
        })
        .collect();
    grid.rows = screen;
    grid.cols = cols;
    (new_cursor.0.saturating_sub(start), new_cursor.1.min(cols - 1))
}

/// Wraps one logical line into rows of `cols` cells; a double-width character never splits across rows. `marks`
/// holds the zero-width characters of the line's cells (a cell's `marks` is its 1-based index).
fn wrap(
    line: &[Cell],
    marks: &mut [Box<str>],
    cols: usize,
    cursor: Option<usize>,
    rows: &mut Vec<Row>,
    new_cursor: &mut Option<(usize, usize)>,
) {
    let mut row = Row::new(cols, Cell::BLANK);
    let mut col = 0;
    let mut i = 0;
    while i < line.len() {
        let cell = line[i];
        let width = if cell.attrs & attrs::WIDE != 0 { 2 } else { 1 };
        if col + width > cols {
            row.wrapped = true;
            rows.push(std::mem::replace(&mut row, Row::new(cols, Cell::BLANK)));
            col = 0;
        }
        if cursor == Some(i) {
            *new_cursor = Some((rows.len(), col));
        } else if width == 2 && cursor == Some(i + 1) {
            // The cursor stands on the right half of a double-width character.
            *new_cursor = Some((rows.len(), col + 1));
        }
        row.cells[col] = Cell { marks: 0, ..cell };
        if let Some(m) = (cell.marks != 0).then(|| marks.get_mut(usize::from(cell.marks) - 1)).flatten() {
            row.set_marks(col, std::mem::take(m));
        }
        if width == 2 {
            let spacer = Cell { attrs: attrs::SPACER, marks: 0, ..cell };
            row.cells[col + 1] = line.get(i + 1).copied().unwrap_or(spacer);
            i += 1;
        }
        col += width;
        i += 1;
    }
    if let Some(c) = cursor.filter(|&c| c >= line.len()) {
        // The cursor stands behind the text (after the prompt): keep its distance, wrapping if needed.
        let at = col + (c - line.len());
        if at >= cols && col > 0 {
            row.wrapped = true;
            rows.push(std::mem::replace(&mut row, Row::new(cols, Cell::BLANK)));
            *new_cursor = Some((rows.len(), (at - col).min(cols - 1)));
        } else {
            *new_cursor = Some((rows.len(), at.min(cols - 1)));
        }
    }
    rows.push(row);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid_with(cols: usize, lines: usize, text: &[(&str, bool)]) -> Grid {
        let mut g = Grid::new(cols, lines, 100);
        for (r, (t, wrapped)) in text.iter().enumerate() {
            for (c, ch) in t.chars().enumerate() {
                g.rows[r].cells[c].ch = ch;
            }
            g.rows[r].wrapped = *wrapped;
        }
        g
    }

    fn screen_text(g: &Grid) -> Vec<String> {
        g.rows.iter().map(|r| r.cells.iter().map(|c| c.ch).collect::<String>().trim_end().to_owned()).collect()
    }

    #[test]
    fn narrower_wraps_long_lines() {
        let mut g = grid_with(10, 3, &[("abcdefghij", false), ("$", false)]);
        let cursor = reflow(&mut g, 5, 3, (1, 2));
        assert_eq!(screen_text(&g), ["abcde", "fghij", "$"]);
        assert!(g.rows[0].wrapped && !g.rows[1].wrapped);
        assert_eq!(cursor, (2, 2));
    }

    #[test]
    fn wider_joins_wrapped_rows() {
        let mut g = grid_with(5, 3, &[("abcde", true), ("fghij", false), ("$", false)]);
        let cursor = reflow(&mut g, 10, 3, (2, 1));
        assert_eq!(screen_text(&g), ["abcdefghij", "$", ""]);
        assert_eq!(cursor, (1, 1));
    }

    #[test]
    fn rows_that_leave_the_screen_go_into_the_history() {
        let mut g = grid_with(10, 2, &[("abcdefghij", false), ("$", false)]);
        let cursor = reflow(&mut g, 5, 2, (1, 1));
        assert_eq!(g.history.len(), 1);
        assert_eq!(screen_text(&g), ["fghij", "$"]);
        assert_eq!(cursor, (1, 1));
    }

    #[test]
    fn marks_move_with_their_cell_into_the_next_row() {
        let mut g = grid_with(6, 2, &[("abcdq", false), ("$", false)]);
        g.rows[0].add_mark(4, '\u{323}');
        reflow(&mut g, 3, 3, (1, 0));
        assert_eq!(screen_text(&g), ["abc", "dq", "$"]);
        assert_eq!(g.rows[1].marks(&g.rows[1].cells[1]), "\u{323}");
        assert_eq!(g.rows[0].cells.iter().filter(|c| c.marks != 0).count(), 0);
    }

    #[test]
    fn wide_characters_move_to_the_next_row_whole() {
        let mut g = Grid::new(6, 2, 10);
        g.rows[0].cells[0].ch = 'a';
        g.rows[0].cells[1] = Cell { ch: '漢', attrs: attrs::WIDE, ..Cell::BLANK };
        g.rows[0].cells[2] = Cell { attrs: attrs::SPACER, ..Cell::BLANK };
        reflow(&mut g, 2, 2, (1, 0));
        assert_eq!(g.history.len() + 2, 3);
        let first = g.history.front().map(|r| r.cells[0].ch);
        assert_eq!(first, Some('a'));
        assert_eq!(g.rows[0].cells[0].ch, '漢');
        assert_eq!(g.rows[0].cells[1].attrs & attrs::SPACER, attrs::SPACER);
    }

    fn term_text(term: &super::super::Term) -> Vec<String> {
        let (first, end) = term.line_range();
        (first..end).map(|l| term.text((l, 0), (l, term.cols() - 1))).collect()
    }

    #[test]
    fn a_cursor_on_the_right_half_of_a_wide_character_keeps_the_history() {
        let mut term = super::super::Term::new(6, 3, 100);
        // Four lines, then a wide character with the cursor moved back onto its right half (column 2, 1-based).
        term.feed("1\r\n2\r\n3\r\n4\r\n漢\x1b[2G".as_bytes());
        term.resize(4, 3);
        assert_eq!(term_text(&term), ["1", "2", "3", "4", "漢"]);
        assert_eq!(term.history_len(), 2);
        let (row, col, _) = term.cursor();
        assert_eq!((row, col), (2, 1));
    }

    #[test]
    fn shrinking_inside_a_full_screen_program_keeps_the_shell_output() {
        let mut term = super::super::Term::new(10, 4, 100);
        term.feed(b"a\r\nb\r\nc\r\n$ ");
        // Enter the alternate screen (saving the cursor) and move to its top, as an editor does.
        term.feed(b"\x1b[?1049h\x1b[H");
        term.resize(10, 2);
        term.feed(b"\x1b[?1049l");
        assert_eq!(term_text(&term), ["a", "b", "c", "$"]);
        assert_eq!(term.history_len(), 2);
        let (row, col, _) = term.cursor();
        assert_eq!((row, col), (1, 2));
    }
}
