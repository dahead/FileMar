//! Text pasted into the address bar, made into paths: invisible characters, blanks and quotes around it go,
//! `file:` URLs become paths, shell escapes (`a\ b`) are undone on Unix and separators are evened out on Windows
//! (`C:/a//b` → `C:\a\b`). Variables (`$HOME`, `${HOME}`, `%USERPROFILE%`) are replaced separately, so the
//! address bar can say so. Pure string work; the platform's path flavor comes in as [`PathStyle`].

use crate::copy_path::PathStyle;
use crate::launch::file_url_to_path;
use std::borrow::Cow;

/// The paths in pasted text: one per line that holds anything, each cleaned up by [`clean_line`].
pub fn clean_pasted(text: &str, style: PathStyle) -> Vec<String> {
    text.split(['\n', '\r']).map(|line| clean_line(line, style)).filter(|line| !line.is_empty()).collect()
}

/// One pasted line as a path (see the module description); variables stay as they are.
pub(crate) fn clean_line(line: &str, style: PathStyle) -> String {
    let visible: String = line.chars().filter(|&c| !invisible(c)).collect();
    let mut text = visible.as_str();
    loop {
        let trimmed = text.trim();
        let inner = unquote(trimmed);
        if inner.len() == trimmed.len() {
            text = trimmed;
            break;
        }
        text = inner;
    }
    if let Some(path) = file_url_to_path(text, style) {
        return match style {
            PathStyle::Windows => even_separators(&path),
            PathStyle::Unix => path,
        };
    }
    // Server addresses (`sftp://host/x`) keep their slashes.
    if text.contains("://") {
        return text.to_owned();
    }
    match style {
        PathStyle::Windows => even_separators(&text.replace('/', "\\")),
        PathStyle::Unix => collapse_slashes(&shell_unescape(text)),
    }
}

/// Characters that never belong in a pasted path but come along with it: zero-width characters, the byte order
/// mark and direction marks (Windows' security tab puts U+202A before a copied path).
fn invisible(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

/// `text` without one pair of quotes or angle brackets around it.
fn unquote(text: &str) -> &str {
    const PAIRS: [(char, char); 8] =
        [('"', '"'), ('\'', '\''), ('`', '`'), ('“', '”'), ('„', '“'), ('‘', '’'), ('«', '»'), ('<', '>')];
    let mut chars = text.chars();
    let (Some(first), Some(last)) = (chars.next(), chars.next_back()) else { return text };
    match PAIRS.iter().find(|&&(open, close)| first == open && last == close) {
        Some(_) => &text[first.len_utf8()..text.len() - last.len_utf8()],
        None => text,
    }
}

/// Runs of backslashes as one, except the two of a network path at the start (`\\server\share`).
fn even_separators(text: &str) -> String {
    let lead = if text.starts_with(r"\\") { 2 } else { 0 };
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..lead]);
    for c in text[lead..].chars() {
        if c == '\\' && out.ends_with('\\') {
            continue;
        }
        out.push(c);
    }
    out
}

/// Runs of slashes as one, except two at the start (`//host/share` stays).
fn collapse_slashes(text: &str) -> String {
    let lead = if text.starts_with("//") && !text.starts_with("///") { 2 } else { 0 };
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..lead]);
    for c in text[lead..].chars() {
        if c == '/' && out.ends_with('/') {
            continue;
        }
        out.push(c);
    }
    out
}

/// A path copied from a shell with its special characters escaped (`My\ Files/a\(1\)`) as the plain path.
fn shell_unescape(text: &str) -> Cow<'_, str> {
    const SPECIAL: &str = " \t'\"()&;$`!*?[]{}|<>#~\\";
    if !text.contains('\\') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(&next) if c == '\\' && SPECIAL.contains(next) => {
                out.push(next);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    Cow::Owned(out)
}

/// A variable replaced in a pasted path: as it was written (`$HOME`, `%TEMP%`) and its value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replaced {
    pub written: String,
    pub value: String,
}

/// `text` with `$NAME`, `${NAME}` and `%NAME%` replaced by the values `env` knows (non-empty ones); unknown
/// variables stay as written, as they may be part of a name. Also returns what was replaced.
pub fn expand_variables(text: &str, env: &dyn Fn(&str) -> Option<String>) -> (String, Vec<Replaced>) {
    let mut out = String::with_capacity(text.len());
    let mut replaced: Vec<Replaced> = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['$', '%']) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let found = variable_at(tail).and_then(|(name, len)| {
            env(name).filter(|value| !value.is_empty()).map(|value| (tail[..len].to_owned(), value, len))
        });
        match found {
            Some((written, value, len)) => {
                out.push_str(&value);
                if !replaced.iter().any(|r| r.written == written) {
                    replaced.push(Replaced { written, value });
                }
                rest = &tail[len..];
            }
            None => {
                out.push_str(&tail[..1]);
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    (out, replaced)
}

/// The variable name at the start of `text` (`$NAME`, `${NAME}`, `%NAME%`) and the length of the whole reference.
fn variable_at(text: &str) -> Option<(&str, usize)> {
    let name_len = |s: &str, extra: &[char]| {
        let len = s.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || extra.contains(&c))).unwrap_or(s.len());
        let starts_well = s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
        (len > 0 && starts_well).then_some(len)
    };
    if let Some(braced) = text.strip_prefix("${") {
        let len = name_len(braced, &[])?;
        return braced[len..].starts_with('}').then(|| (&braced[..len], len + 3));
    }
    if let Some(name) = text.strip_prefix('$') {
        let len = name_len(name, &[])?;
        return Some((&name[..len], len + 1));
    }
    let name = text.strip_prefix('%')?;
    // Windows names such as `ProgramFiles(x86)`.
    let len = name_len(name, &['(', ')'])?;
    name[len..].starts_with('%').then(|| (&name[..len], len + 2))
}

/// The text starts a path of its own rather than continuing the one in the field: it replaces the field's text
/// when pasted (`C:\x`, `\\server`, `/x`, `~`, `sftp://…`, virtual folders such as `::Trash`).
pub fn starts_new_path(text: &str, style: PathStyle) -> bool {
    let b = text.as_bytes();
    let drive = style == PathStyle::Windows && b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
    drive || text.starts_with(['/', '\\', '~']) || text.starts_with("::") || text.contains("://")
}

/// The path without a position after it, as compilers and grep write it: `src/a.rs:42`, `src/a.rs:42:7`,
/// `src/a.rs:42: text`, `a.cpp(42)`, `a.cpp(42,7)`. `None` when there is no such position. The caller tries the
/// shorter path only when the full one does not exist (a name may hold `:12`).
pub fn strip_position(text: &str) -> Option<&str> {
    if let Some(open) = text.strip_suffix(')').and_then(|t| t.rfind('(')) {
        let inner = &text[open + 1..text.len() - 1];
        let numbers =
            !inner.is_empty() && inner.split(',').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        // `a.cpp(42)`, but not `report (2)`: a copy's number has a space before it.
        if numbers && open > 0 && !text[..open].ends_with(char::is_whitespace) {
            return Some(&text[..open]);
        }
    }
    let mut from = 0;
    while let Some(i) = text[from..].find(':') {
        let at = from + i;
        let after = &text[at + 1..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if at > 0 && digits > 0 && (after.len() == digits || after.as_bytes()[digits] == b':') {
            return Some(&text[..at]);
        }
        from = at + 1;
    }
    None
}
