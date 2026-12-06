//! An operation's errors worded where they are shown: as "name · reason" lines in its card (the first
//! [`MAX_ERROR_LINES`]) and as "path: reason" lines for the clipboard, under the operation's title.

use filemar_fs::transfer::OpError;

/// Error lines shown in a card (Copy takes all of them).
pub(crate) const MAX_ERROR_LINES: usize = 200;

/// The first [`MAX_ERROR_LINES`] of `errors` as "name · reason" lines (an error of the whole operation: its reason).
pub(crate) fn shown(errors: &[OpError]) -> String {
    let mut out = String::new();
    for e in errors.iter().take(MAX_ERROR_LINES) {
        if !out.is_empty() {
            out.push('\n');
        }
        if let Some(path) = &e.path {
            out.push_str(&path.file_name().unwrap_or(path.as_os_str()).to_string_lossy());
            out.push_str(" · ");
        }
        out.push_str(&e.cause.to_string());
    }
    out
}

/// `title`, then every one of `errors` as a "path: reason" line, for the clipboard.
pub(crate) fn copied(title: &str, errors: &[OpError]) -> String {
    let mut out = String::from(title);
    for e in errors {
        out.push('\n');
        out.push_str(&e.to_string());
    }
    out
}
