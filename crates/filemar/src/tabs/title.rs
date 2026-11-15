//! Full paths as tab titles (setting "Show the full path in tab titles"): a path that does not fit its tab is
//! shortened in the middle, so its start and the folder name stay visible (`/home/me/Pro…/filemar`).

use crate::theme::metrics as m;
use gpui::{SharedString, Window, px};

const ELLIPSIS: char = '…';

/// `path` fitted into `max` points of the tab title's font (`font`: the UI font family, else the window's), or
/// `None` if it fits as it is.
pub fn fit_path(window: &Window, font: Option<&SharedString>, path: &str, max: f32) -> Option<String> {
    let mut f = window.text_style().font();
    if let Some(family) = font {
        f.family = family.clone();
    }
    let ts = window.text_system();
    let id = ts.resolve_font(&f);
    let size = px(m::FONT_BODY);
    elide_path(path, max, |c| ts.advance(id, size, c).map_or(0.0, |s| f32::from(s.width)))
}

/// Shortens `path` to `max_width` with an ellipsis in the middle that keeps the last component (`/a/b…/name`).
/// Returns `None` if the path fits. When not even the last component fits with the ellipsis, it is returned alone
/// (the tab cuts its end). `width` measures one character.
pub fn elide_path(path: &str, max_width: f32, mut width: impl FnMut(char) -> f32) -> Option<String> {
    let total: f32 = path.chars().map(&mut width).sum();
    if total <= max_width {
        return None;
    }
    let sep = path.trim_end_matches(['/', '\\']).rfind(['/', '\\'])?;
    let tail = &path[sep..];
    let budget = max_width - width(ELLIPSIS) - tail.chars().map(&mut width).sum::<f32>();
    if budget < 0.0 {
        return Some(tail[1..].to_owned());
    }
    let mut out = String::with_capacity(path.len());
    let mut used = 0.0;
    for c in path[..sep].chars() {
        used += width(c);
        if used > budget {
            break;
        }
        out.push(c);
    }
    out.push(ELLIPSIS);
    out.push_str(tail);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::elide_path;

    fn fit(path: &str, max: f32) -> Option<String> {
        elide_path(path, max, |_| 1.0)
    }

    #[test]
    fn path_that_fits_is_kept() {
        assert_eq!(fit("/home/me/filemar", 16.0), None);
    }

    #[test]
    fn long_path_is_shortened_in_the_middle() {
        assert_eq!(fit("/home/me/Projects/filemar", 16.0).as_deref(), Some("/home/m…/filemar"));
    }

    #[test]
    fn windows_path_keeps_the_folder_name() {
        assert_eq!(fit(r"C:\Users\me\Documents", 14.0).as_deref(), Some(r"C:\…\Documents"));
    }

    #[test]
    fn folder_name_alone_when_nothing_else_fits() {
        assert_eq!(fit("/home/me/a_very_long_folder_name", 10.0).as_deref(), Some("a_very_long_folder_name"));
    }

    #[test]
    fn path_without_separator_is_left_to_the_tab() {
        assert_eq!(fit("filemar_with_a_long_name", 5.0), None);
    }
}
