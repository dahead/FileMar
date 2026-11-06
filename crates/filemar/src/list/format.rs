//! Text formatting for the file list: sizes, dates, attributes and names shortened in the middle. Everything
//! writes into a caller-provided buffer, so formatting the visible rows does not allocate per frame.

use chrono::{Local, TimeZone};
use filemar_core::i18n::{Language, language, t};
use filemar_core::listing::{ATTR_ARCHIVE, ATTR_HIDDEN, ATTR_READONLY, ATTR_REPARSE, ATTR_SYSTEM, FileItem};
use std::fmt::Write;

/// Thousands separator and decimal mark of the UI language ("1,234.5" / "1.234,5").
fn separators() -> (char, char) {
    if language() == Language::German { ('.', ',') } else { (',', '.') }
}

/// `{v:.decimals$}` with the decimal mark of the UI language ("0.8" / "0,8").
pub fn decimal(v: f64, decimals: usize, out: &mut String) {
    let start = out.len();
    let _ = write!(out, "{v:.decimals$}");
    let mark = separators().1;
    if mark != '.'
        && let Some(i) = out[start..].find('.')
    {
        out.replace_range(start + i..start + i + 1, ",");
    }
}

/// Explorer's size column: kilobytes rounded up, with thousands separators ("1,234 KB").
pub fn size_kb(bytes: u64, out: &mut String) {
    out.clear();
    let kb = bytes.div_ceil(1024);
    thousands(kb, out);
    out.push_str(" KB");
}

/// Short human-readable size ("512 bytes", "1.25 KB", "12.5 MB", "120 GB").
pub fn size_human(bytes: u64, out: &mut String) {
    out.clear();
    const UNITS: [&str; 6] = ["bytes", "KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        let _ = write!(out, "{bytes} {}", t("bytes"));
        return;
    }
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    let decimals = if v < 10.0 {
        2
    } else if v < 100.0 {
        1
    } else {
        0
    };
    decimal(v, decimals, out);
    if decimals > 0 {
        // "1.50" -> "1.5", "2.00" -> "2"
        let mark = separators().1;
        let trimmed = out.trim_end_matches('0').trim_end_matches(mark).len();
        out.truncate(trimmed);
    }
    out.push(' ');
    out.push_str(UNITS[unit]);
}

/// Local date and time ("2026-11-06 14:33"); empty for unknown times.
pub fn date(unix_secs: i64, out: &mut String) {
    out.clear();
    if unix_secs == 0 {
        return;
    }
    if let Some(t) = Local.timestamp_opt(unix_secs, 0).single() {
        let _ = write!(out, "{}", t.format("%Y-%m-%d %H:%M"));
    }
}

/// Attribute letters like Explorer's column: R(ead-only) H(idden) S(ystem) A(rchive) L(ink).
pub fn attributes(item: &FileItem, out: &mut String) {
    out.clear();
    for (bit, letter) in
        [(ATTR_READONLY, 'R'), (ATTR_HIDDEN, 'H'), (ATTR_SYSTEM, 'S'), (ATTR_ARCHIVE, 'A'), (ATTR_REPARSE, 'L')]
    {
        if item.attrs & bit != 0 {
            out.push(letter);
        }
    }
}

/// "1,234,567" ("1.234.567" in German)
pub fn thousands(n: u64, out: &mut String) {
    let sep = separators().0;
    let mut digits = [0u8; 20];
    let mut len = 0;
    let mut v = n;
    loop {
        digits[len] = b'0' + (v % 10) as u8;
        len += 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    for i in (0..len).rev() {
        out.push(digits[i] as char);
        if i > 0 && i % 3 == 0 {
            out.push(sep);
        }
    }
}

/// Shortens `name` to `max_width` with an ellipsis in the middle that keeps the extension and the last characters
/// before it (`very_long_na…me.txt`). Returns `None` if the name fits as it is. `width` measures one character.
pub fn elide_middle(name: &str, max_width: f32, mut width: impl FnMut(char) -> f32) -> Option<String> {
    let total: f32 = name.chars().map(&mut width).sum();
    if total <= max_width {
        return None;
    }
    const ELLIPSIS: char = '…';
    let budget = max_width - width(ELLIPSIS);
    if budget <= 0.0 {
        return Some(ELLIPSIS.to_string());
    }
    // Tail: the extension plus up to 3 characters before it (or the last 4 characters without extension),
    // limited to half the room.
    let ext_start = name.rfind('.').filter(|&p| p > 0 && name.len() - p <= 12).unwrap_or(name.len());
    let tail_start = name[..ext_start].char_indices().rev().nth(2).map_or(0, |(i, _)| i);
    let tail_start =
        if ext_start == name.len() { name.char_indices().rev().nth(3).map_or(0, |(i, _)| i) } else { tail_start };
    let mut tail = &name[tail_start..];
    let mut tail_width: f32 = tail.chars().map(&mut width).sum();
    while tail_width > budget / 2.0 && !tail.is_empty() {
        let c = tail.chars().next().expect("not empty");
        tail_width -= width(c);
        tail = &tail[c.len_utf8()..];
    }
    let mut out = String::with_capacity(name.len());
    let mut used = tail_width;
    for c in name[..name.len() - tail.len()].chars() {
        let w = width(c);
        if used + w > budget {
            break;
        }
        used += w;
        out.push(c);
    }
    out.push(ELLIPSIS);
    out.push_str(tail);
    Some(out)
}
