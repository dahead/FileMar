//! Text formatting for the file list and the rest of the UI: sizes, dates, attributes, names shortened in the middle
//! and the display names of folders. The formatters write into a caller-provided buffer, so formatting the visible
//! rows does not allocate per frame. The locale in effect – UI language and date format – is set here, by
//! [`apply_locale`].

use filemar_core::settings::Settings;
use filemar_fs::listing::{Attr, DateFormat, FileItem};
use filemar_fs::path::Place;
use filemar_fs::search::SavedSearch;
use filemar_fs::time::Timestamp;
use filemar_i18n::{Language, language, t};
use std::borrow::Cow;
use std::fmt::Write;
use std::path::Path;
use std::sync::{Arc, RwLock};

/// The date format in effect, set only by [`apply_locale`]. Process-wide like the UI language: worker threads and
/// views without a context format dates too.
static DATE_FORMAT: RwLock<Option<Arc<DateFormat>>> = RwLock::new(None);

/// Sets the UI language and the date format from `settings` (`system_language` stands in for "same as the
/// system"); at the start and after every change of the settings.
pub fn apply_locale(settings: &Settings, system_language: &str) {
    let language = Language::resolve(&settings.appearance.language, system_language);
    filemar_i18n::set_language(language);
    let format = Arc::new(DateFormat::new(&settings.appearance.dates, language));
    if let Ok(mut current) = DATE_FORMAT.write() {
        *current = Some(format);
    }
}

/// The date format in effect (ISO until [`apply_locale`] runs).
pub fn date_format() -> Arc<DateFormat> {
    DATE_FORMAT.read().ok().and_then(|c| c.clone()).unwrap_or_default()
}

/// Thousands separator and decimal mark of the UI language ("1,234.5" / "1.234,5").
fn separators() -> (&'static str, char) {
    language().number_marks()
}

/// `{v:.decimals$}` with the decimal mark of the UI language ("0.8" / "0,8").
pub fn decimal(v: f64, decimals: usize, out: &mut String) {
    let start = out.len();
    let _ = write!(out, "{v:.decimals$}");
    let mark = separators().1;
    if mark != '.'
        && let Some(i) = out[start..].find('.')
    {
        out.replace_range(start + i..start + i + 1, mark.encode_utf8(&mut [0; 4]));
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
        let _ = write!(out, "{bytes} {}", t("list.bytes"));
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

/// Local date and time in the format chosen in the settings ([`date_format`]); empty for unknown times.
pub fn date(time: Option<Timestamp>, out: &mut String) {
    date_format().write(time, Timestamp::now(), out);
}

/// Attribute letters like Explorer's column: R(ead-only) H(idden) S(ystem) A(rchive) L(ink).
pub fn attributes(item: &FileItem, out: &mut String) {
    out.clear();
    let attrs = item.attrs();
    for attr in Attr::ALL.into_iter().filter(|&a| attrs.has(a)) {
        out.push(match attr {
            Attr::ReadOnly => 'R',
            Attr::Hidden => 'H',
            Attr::System => 'S',
            Attr::Archive => 'A',
            Attr::Reparse => 'L',
        });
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
            out.push_str(sep);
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

/// Display name of a place (tab and window titles, favorites, history): a folder by its last name, a root (`/`,
/// `C:\`) by its whole path, the root of an archive by the archive's file name, a server's root by its host, a
/// share list by its server, a virtual place by its name (a saved search's from `saved`).
pub fn place_title<'a>(place: &'a Place, saved: &[SavedSearch]) -> Cow<'a, str> {
    match place {
        Place::Folder(path) => path_title(path),
        Place::Archive(at) => at.inner.name().map_or_else(|| path_title(&at.file), Cow::Borrowed),
        Place::Remote(at) => Cow::Borrowed(at.name()),
        Place::Shares(server) => Cow::Borrowed(server.as_str()),
        Place::ThisPc => Cow::Borrowed(filemar_i18n::t("common.this_pc")),
        Place::Trash => Cow::Borrowed(filemar_i18n::t(filemar_platform::current().capabilities().trash_name)),
        Place::Jobs => Cow::Borrowed(filemar_i18n::t("jobs.title")),
        Place::Tag(tag) => Cow::Owned(tag.to_string()),
        Place::SavedSearch(id) => Cow::Owned(saved_search_name(*id, saved)),
        Place::Compare(id) => Cow::Owned(filemar_i18n::tf!("compare.tab_title", id)),
    }
}

/// The last name of `path`, the whole path for a root.
pub fn path_title(path: &Path) -> Cow<'_, str> {
    match path.file_name() {
        Some(name) => name.to_string_lossy(),
        None => path.to_string_lossy(),
    }
}

/// The name of the saved search `id` among `saved`; a search that is gone by the default name of a new one.
pub fn saved_search_name(id: filemar_fs::search::SavedSearchId, saved: &[SavedSearch]) -> String {
    match filemar_fs::search::saved_by_id(saved, id) {
        Some(search) => search.name.clone(),
        None => filemar_i18n::t("saved_search.default_name").to_owned(),
    }
}
