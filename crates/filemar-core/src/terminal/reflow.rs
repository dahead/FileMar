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
    let mut new_cursor = (0, 0);
    let mut line: Vec<Cell> = Vec::with_capacity(cols * 2);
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
        line.extend_from_slice(&row.cells[..keep.min(row.cells.len())]);
        if !continues {
            wrap(&line, cols, line_cursor.take(), &mut rows, &mut new_cursor);
            line.clear();
        }
    }
    if !line.is_empty() || line_cursor.is_some() {
        wrap(&line, cols, line_cursor, &mut rows, &mut new_cursor);
    }

    // The screen ends with the last row, but always shows the cursor.
    let start = rows.len().saturating_sub(lines).min(new_cursor.0);
    let mut screen: Vec<Row> = rows.drain(start..).take(lines).collect();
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
    (new_cursor.0 - start, new_cursor.1.min(cols - 1))
}

/// Wraps one logical line into rows of `cols` cells; a double-width character never splits across rows.
fn wrap(line: &[Cell], cols: usize, cursor: Option<usize>, rows: &mut Vec<Row>, new_cursor: &mut (usize, usize)) {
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
            *new_cursor = (rows.len(), col);
        }
        row.cells[col] = cell;
        if width == 2 {
            row.cells[col + 1] = line.get(i + 1).copied().unwrap_or(Cell { attrs: attrs::SPACER, ..cell });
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
            *new_cursor = (rows.len(), (at - col).min(cols - 1));
        } else {
            *new_cursor = (rows.len(), at.min(cols - 1));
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
}
