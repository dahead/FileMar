//! Binary content: a hex dump of the beginning of a file (`xxd`-like) and the paths inside a ZIP file with their
//! sizes (only the ZIP file's directory is read).

use crate::doc::Builder;
use filemar_plugin_api::{DocLine, SpanStyle};
use std::fmt::Write;
use std::io::{self, Read};
use std::path::Path;

/// Bytes shown in a hex dump, and entries listed for a ZIP file.
const HEX_BYTES: usize = 4096;
const MAX_ENTRIES: usize = 1000;

/// What was read: the lines, the file's (or the unpacked) size in bytes, a count, and whether something was left out.
pub struct Dump {
    pub lines: Vec<DocLine>,
    pub bytes: u64,
    pub files: u64,
    pub cut: bool,
}

pub fn hex(path: &Path) -> io::Result<Dump> {
    let file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let mut bytes = Vec::with_capacity(HEX_BYTES);
    file.take(HEX_BYTES as u64).read_to_end(&mut bytes)?;
    let mut b = Builder::new();
    let mut hex = String::with_capacity(52);
    for (row, chunk) in bytes.chunks(16).enumerate() {
        hex.clear();
        for i in 0..16 {
            match chunk.get(i) {
                Some(byte) => {
                    let _ = write!(hex, "{byte:02x} ");
                }
                None => hex.push_str("   "),
            }
            if i == 7 {
                hex.push(' ');
            }
        }
        hex.push(' ');
        let chars: String =
            chunk.iter().map(|&c| if c.is_ascii_graphic() || c == b' ' { c as char } else { '.' }).collect();
        b.push(&format!("{:08x}  ", row * 16), SpanStyle::Secondary);
        b.push(&hex, SpanStyle::Text);
        b.push(&chars, SpanStyle::Secondary);
        b.end_line();
    }
    Ok(Dump { lines: b.finish(), bytes: len, files: 0, cut: len > HEX_BYTES as u64 })
}

pub fn zip(path: &Path, size: &dyn Fn(u64) -> String) -> Result<Dump, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(io::BufReader::new(file)).map_err(|e| e.to_string())?;
    let mut entries: Vec<(String, bool, u64)> = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.trim_end_matches('/').to_owned();
        entries.push((name, entry.is_dir(), entry.size()));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let (files, bytes) = entries.iter().filter(|e| !e.1).fold((0u64, 0u64), |(n, b), e| (n + 1, b + e.2));
    let mut b = Builder::new();
    for (name, dir, len) in entries.iter().take(MAX_ENTRIES) {
        if *dir {
            b.push(name, SpanStyle::Text);
            b.push("/", SpanStyle::Text);
        } else {
            b.push(name, SpanStyle::Secondary);
            b.push("  ", SpanStyle::Secondary);
            b.push(&size(*len), SpanStyle::Secondary);
        }
        b.end_line();
    }
    Ok(Dump { lines: b.finish(), bytes, files, cut: entries.len() > MAX_ENTRIES })
}

/// A size as filemar writes it: bytes below 1 KB, else 1024-based units with up to three digits ("1.5 MB").
pub fn size_human(bytes: u64, unit_bytes: &str, decimal_mark: char) -> String {
    const UNITS: [&str; 6] = ["bytes", "KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        return format!("{bytes} {unit_bytes}");
    }
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    let decimals = if v < 10.0 { 2 } else { usize::from(v < 100.0) };
    let mut out = format!("{v:.decimals$}");
    if decimals > 0 {
        // "1.50" -> "1.5", "2.00" -> "2"
        out.truncate(out.trim_end_matches('0').trim_end_matches('.').len());
    }
    if decimal_mark != '.' {
        out = out.replace('.', &decimal_mark.to_string());
    }
    format!("{out} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(size_human(12, "bytes", '.'), "12 bytes");
        assert_eq!(size_human(1536, "bytes", '.'), "1.5 KB");
        assert_eq!(size_human(2048, "bytes", ','), "2 KB");
        assert_eq!(size_human(150 * 1024 * 1024, "bytes", '.'), "150 MB");
    }

    #[test]
    fn hex_rows() {
        let dir = std::env::temp_dir().join(format!("filemar-code-preview-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.bin");
        std::fs::write(&path, b"AB\0\x01CDEFGHIJKLMNOPQ").unwrap();
        let dump = hex(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(dump.lines.len(), 2);
        assert_eq!(dump.lines[0].spans[0].0, "00000000  ");
        assert!(dump.lines[0].spans[1].0.starts_with("41 42 00 01 "));
        assert_eq!(dump.lines[0].spans[2].0, "AB..CDEFGHIJKLMN");
        assert_eq!((dump.bytes, dump.cut), (19, false));
    }
}
