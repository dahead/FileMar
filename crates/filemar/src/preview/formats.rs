//! More preview formats, read on the preview worker: folder contents, the table of contents of ZIP files, CSV/TSV as
//! an aligned table, and a hex dump of the beginning of other binary files.

use super::load::{Loaded, Syntax};
use crate::list::format;
use filemar_core::listing::{ATTR_DIRECTORY, ATTR_HIDDEN};
use filemar_platform::Platform;
use std::fmt::Write;
use std::io::Read;
use std::path::Path;

/// Entries listed for folders and archives.
const MAX_ENTRIES: usize = 1000;
/// Rows and column width of a table preview.
const MAX_ROWS: usize = 300;
const MAX_CELL: usize = 32;
/// Columns shown; a wide first row would otherwise pad every row out to its width.
const MAX_COLUMNS: usize = 40;
/// Bytes shown in a hex dump.
const HEX_BYTES: usize = 4096;

fn text(text: String, syntax: Syntax, truncated: bool, caption: String) -> Loaded {
    Loaded::Text { doc: super::load::build(&text, syntax), truncated, caption: Some(caption) }
}

/// The folder's items, folders first, with a summary as the caption.
pub fn folder(platform: &dyn Platform, path: &Path) -> Loaded {
    let mut entries: Vec<(bool, String, u64)> = Vec::new();
    let (mut files, mut folders, mut bytes) = (0u64, 0u64, 0u64);
    let result = platform.dir_reader().read_dir(path, &mut |name, meta| {
        let dir = meta.attrs & ATTR_DIRECTORY != 0;
        if dir {
            folders += 1;
        } else {
            files += 1;
            bytes += meta.size;
        }
        if entries.len() < MAX_ENTRIES && meta.attrs & ATTR_HIDDEN == 0 {
            entries.push((dir, name.to_string_lossy().into_owned(), meta.size));
        }
    });
    if let Err(e) = result {
        return Loaded::Message(filemar_core::tf!("preview.cannot_read_folder", e));
    }
    if entries.is_empty() && files + folders == 0 {
        return Loaded::Message(filemar_core::i18n::t("common.folder_empty").into());
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| filemar_core::listing::sort::natural_cmp(&a.1, &b.1)));
    let mut out = String::new();
    let mut size = String::new();
    for (dir, name, len) in &entries {
        if *dir {
            let _ = writeln!(out, "{name}{}", std::path::MAIN_SEPARATOR);
        } else {
            format::size_human(*len, &mut size);
            let _ = writeln!(out, "{name}  ·  {size}");
        }
    }
    format::size_human(bytes, &mut size);
    let caption = filemar_core::tf!("preview.folders_files", folders, files, size);
    text(out, Syntax::Listing, files + folders > entries.len() as u64, caption)
}

/// The paths inside a ZIP file with their sizes.
pub fn zip(path: &Path) -> Loaded {
    let index = match filemar_core::archive::ArchiveIndex::open(path, &|| false) {
        Ok(index) => index,
        Err(e) => return Loaded::Message(filemar_core::tf!("preview.cannot_read_zip_file", e)),
    };
    let mut entries: Vec<_> = index.entries.iter().collect();
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    let (files, bytes) = entries.iter().filter(|e| !e.is_dir).fold((0u64, 0u64), |(n, b), e| (n + 1, b + e.size));
    let mut out = String::new();
    let mut size = String::new();
    for e in entries.iter().take(MAX_ENTRIES) {
        if e.is_dir {
            let _ = writeln!(out, "{}/", e.path);
        } else {
            format::size_human(e.size, &mut size);
            let _ = writeln!(out, "{}  ·  {size}", e.path);
        }
    }
    format::size_human(bytes, &mut size);
    let caption = filemar_core::tf!("preview.zip_file_files_unpacked", files, size);
    text(out, Syntax::Listing, entries.len() > MAX_ENTRIES, caption)
}

/// CSV / TSV as a table with aligned columns (the first row is the header).
pub fn table(content: &str, separator: char, truncated: bool) -> Loaded {
    let rows: Vec<Vec<String>> = content.lines().take(MAX_ROWS).map(|line| split_row(line, separator)).collect();
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut widths = vec![0usize; columns.min(MAX_COLUMNS)];
    for row in &rows {
        for (w, cell) in widths.iter_mut().zip(row) {
            *w = (*w).max(cell.chars().count().min(MAX_CELL));
        }
    }
    let mut out = String::new();
    for row in &rows {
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
        out.push('\n');
    }
    let total = content.lines().count();
    let caption = filemar_core::tf!("preview.rows_columns", total.saturating_sub(1), columns);
    text(out, Syntax::Table, truncated || total > MAX_ROWS || columns > MAX_COLUMNS, caption)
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
            c => cell.push(c),
        }
    }
    cells.push(cell);
    cells
}

/// The first bytes as offset, hex and printable characters (`xxd`-like).
pub fn hex(path: &Path) -> Loaded {
    let mut bytes = Vec::with_capacity(HEX_BYTES);
    let len = match std::fs::File::open(path).and_then(|f| {
        let len = f.metadata()?.len();
        f.take(HEX_BYTES as u64).read_to_end(&mut bytes)?;
        Ok(len)
    }) {
        Ok(len) => len,
        Err(e) => return Loaded::Message(filemar_core::tf!("common.cannot_read_file", e)),
    };
    let mut out = String::with_capacity(bytes.len() * 4 + bytes.len() / 16 * 12);
    for (row, chunk) in bytes.chunks(16).enumerate() {
        let _ = write!(out, "{:08x}  ", row * 16);
        for i in 0..16 {
            match chunk.get(i) {
                Some(b) => {
                    let _ = write!(out, "{b:02x} ");
                }
                None => out.push_str("   "),
            }
            if i == 7 {
                out.push(' ');
            }
        }
        out.push(' ');
        out.extend(chunk.iter().map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '.' }));
        out.push('\n');
    }
    let mut size = String::new();
    format::size_human(len, &mut size);
    let caption = filemar_core::tf!("preview.binary_file", size);
    text(out, Syntax::Hex, len > HEX_BYTES as u64, caption)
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
        let Loaded::Text { doc, .. } = table("name,size\nlonger name,1\n", ',', false) else { panic!() };
        let lines: Vec<&str> = doc.lines.iter().map(|l| l.text.as_ref()).collect();
        assert_eq!(lines, ["name         size", "longer name  1"]);
    }

    #[test]
    fn wide_tables_show_the_first_columns() {
        let wide = format!("{}\n1,2\n", vec!["c"; 5000].join(","));
        let Loaded::Text { doc, truncated, .. } = table(&wide, ',', false) else { panic!() };
        assert!(truncated);
        assert!(doc.lines.iter().all(|l| l.text.chars().count() < MAX_COLUMNS * 3));
    }
}
