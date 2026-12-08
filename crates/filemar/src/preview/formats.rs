//! More preview formats, read on the preview worker: folder contents, the table of contents of archives, CSV/TSV as
//! an aligned table, and a hex dump of the beginning of other binary files.

use super::format::Separator;
use super::loaded::{Loaded, NoPreview, Syntax, build};
use filemar_fs::archive::FolderFormat;
use filemar_fs::listing::Attr;
use filemar_fs::path::LocalPath;
use filemar_ui_base::format;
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
    Loaded::Text { doc: build(&text, syntax), truncated, caption: Some(caption) }
}

/// The folder's items, folders first, with a summary as the caption.
pub(super) fn folder(path: &LocalPath) -> Loaded {
    let platform = filemar_platform::current();
    /// One line of the listing.
    struct Entry {
        folder: bool,
        name: String,
        size: u64,
    }
    let mut entries: Vec<Entry> = Vec::new();
    let (mut files, mut folders, mut bytes) = (0u64, 0u64, 0u64);
    let result = platform.dir_reader().read_dir(path, &mut |name, meta| {
        let folder = meta.kind.is_folder();
        if folder {
            folders += 1;
        } else {
            files += 1;
            bytes += meta.size;
        }
        if entries.len() < MAX_ENTRIES && !meta.attrs.has(Attr::Hidden) {
            entries.push(Entry { folder, name: name.to_string_lossy().into_owned(), size: meta.size });
        }
    });
    if let Err(e) = result {
        return Loaded::Nothing(NoPreview::FolderUnreadable(e));
    }
    if entries.is_empty() && files + folders == 0 {
        return Loaded::Nothing(NoPreview::FolderEmpty);
    }
    entries.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| filemar_fs::listing::natural_cmp(&a.name, &b.name)));
    let mut out = String::new();
    let mut size = String::new();
    for Entry { folder, name, size: len } in &entries {
        if *folder {
            let _ = writeln!(out, "{name}{}", std::path::MAIN_SEPARATOR);
        } else {
            format::size_human(*len, &mut size);
            let _ = writeln!(out, "{name}  ·  {size}");
        }
    }
    format::size_human(bytes, &mut size);
    let caption = filemar_i18n::tf!("preview.folders_files", folders, files, size);
    text(out, Syntax::Listing, files + folders > entries.len() as u64, caption)
}

/// The paths inside an archive of `format` with their sizes.
pub(super) fn archive(path: &Path, format: FolderFormat) -> Loaded {
    let index = match filemar_fs::archive::ArchiveIndex::open(path, format, filemar_fs::control::Control::never()) {
        Ok(index) => index,
        Err(e) => return Loaded::Nothing(NoPreview::ArchiveUnreadable(e)),
    };
    let mut entries: Vec<_> = index.entries.iter().collect();
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    let (files, bytes) =
        entries.iter().filter_map(|e| e.file_size()).fold((0u64, 0u64), |(n, b), size| (n + 1, b + size));
    let mut out = String::new();
    let mut size = String::new();
    for e in entries.iter().take(MAX_ENTRIES) {
        match e.file_size() {
            None if e.is_folder() => {
                let _ = writeln!(out, "{}/", e.path);
            }
            // A link has no content of its own.
            None => {
                let _ = writeln!(out, "{}", e.path);
            }
            Some(bytes) => {
                format::size_human(bytes, &mut size);
                let _ = writeln!(out, "{}  ·  {size}", e.path);
            }
        }
    }
    format::size_human(bytes, &mut size);
    let caption = filemar_i18n::tf!("preview.archive_files_unpacked", files, size);
    text(out, Syntax::Listing, entries.len() > MAX_ENTRIES, caption)
}

/// CSV / TSV as a table with aligned columns (the first row is the header).
pub(super) fn table(content: &str, separator: Separator, truncated: bool) -> Loaded {
    let rows: Vec<Vec<String>> = content.lines().take(MAX_ROWS).map(|line| split_row(line, separator.char())).collect();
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
    let caption = filemar_i18n::tf!("preview.rows_columns", total.saturating_sub(1), columns);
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
pub(super) fn hex(path: &Path) -> Loaded {
    let mut bytes = Vec::with_capacity(HEX_BYTES);
    let len = match std::fs::File::open(path).and_then(|f| {
        let len = f.metadata()?.len();
        f.take(HEX_BYTES as u64).read_to_end(&mut bytes)?;
        Ok(len)
    }) {
        Ok(len) => len,
        Err(e) => return Loaded::Nothing(NoPreview::Unreadable(e)),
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
    let caption = filemar_i18n::tf!("preview.binary_file", size);
    text(out, Syntax::Hex, len > HEX_BYTES as u64, caption)
}
