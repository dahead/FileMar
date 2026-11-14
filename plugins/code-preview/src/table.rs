//! CSV / TSV as a table with aligned columns; the first row is the header, drawn in the accent color.

use filemar_plugin_api::{DocLine, LineStyle, SpanStyle};

/// Rows shown, and the widest a cell is shown.
const MAX_ROWS: usize = 300;
const MAX_CELL: usize = 32;

pub struct Table {
    pub lines: Vec<DocLine>,
    /// Data rows (without the header) and columns of the whole text.
    pub rows: usize,
    pub columns: usize,
    /// Rows were left out.
    pub cut: bool,
}

pub fn table(content: &str, separator: char) -> Table {
    let rows: Vec<Vec<String>> = content.lines().take(MAX_ROWS).map(|line| split_row(line, separator)).collect();
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut widths = vec![0usize; columns];
    for row in &rows {
        for (w, cell) in widths.iter_mut().zip(row) {
            *w = (*w).max(cell.chars().count().min(MAX_CELL));
        }
    }
    let mut lines = Vec::with_capacity(rows.len());
    for (n, row) in rows.iter().enumerate() {
        let mut out = String::new();
        for (i, w) in widths.iter().enumerate() {
            let cell = row.get(i).map_or("", String::as_str);
            let shown: String = if cell.chars().count() > MAX_CELL {
                cell.chars().take(MAX_CELL - 1).chain(std::iter::once('…')).collect()
            } else {
                cell.to_owned()
            };
            let pad = w.saturating_sub(shown.chars().count());
            out.push_str(&shown);
            if i + 1 < widths.len() {
                out.extend(std::iter::repeat_n(' ', pad + 2));
            }
        }
        let style = if n == 0 { SpanStyle::Accent } else { SpanStyle::Text };
        let spans = if out.is_empty() { Vec::new() } else { vec![(out, style)] };
        lines.push(DocLine { style: LineStyle::Mono, spans, image: None });
    }
    let total = content.lines().count();
    Table { lines, rows: total.saturating_sub(1), columns, cut: total > MAX_ROWS }
}

/// One CSV row: separator-split, double quotes group (with `""` for a quote inside).
fn split_row(line: &str, separator: char) -> Vec<String> {
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == separator && !quoted => cells.push(std::mem::take(&mut cell)),
            '\r' => {}
            c => cell.push(c),
        }
    }
    cells.push(cell);
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_rows_with_quotes() {
        assert_eq!(split_row(r#"a,"b, c","say ""hi""""#, ','), ["a", "b, c", "say \"hi\""]);
        assert_eq!(split_row("x\ty", '\t'), ["x", "y"]);
    }

    #[test]
    fn table_aligns_columns() {
        let t = table("name,size\nlonger name,1\n", ',');
        let lines: Vec<&str> = t.lines.iter().map(|l| l.spans[0].0.as_str()).collect();
        assert_eq!(lines, ["name         size", "longer name  1"]);
        assert_eq!(t.lines[0].spans[0].1, SpanStyle::Accent);
        assert_eq!((t.rows, t.columns, t.cut), (1, 2, false));
    }
}
