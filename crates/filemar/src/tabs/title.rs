//! Full paths as tab titles (setting "Show the full path in tab titles"): a path that does not fit its tab is
//! shortened in the middle, so its start and the folder name stay visible (`/home/me/Pro…/filemar`).

use filemar_ui_base::theme::metrics as m;
use gpui::{FontWeight, SharedString, Window, px};

const ELLIPSIS: char = '…';

/// `path` fitted into `max` points of the tab title's font (`font`: the UI font family, else the window's; at `weight`), or
/// `None` if it fits as it is.
pub(crate) fn fit_path(
    window: &Window,
    font: Option<&SharedString>,
    weight: FontWeight,
    path: &str,
    max: f32,
) -> Option<String> {
    let mut f = window.text_style().font();
    if let Some(family) = font {
        f.family = family.clone();
    }
    f.weight = weight;
    let ts = window.text_system();
    let id = ts.resolve_font(&f);
    let size = px(m::FONT_BODY);
    elide_path(path, max, |c| ts.advance(id, size, c).map_or(0.0, |s| f32::from(s.width)))
}

/// Shortens `path` to `max_width` with an ellipsis in the middle that keeps the last component (`/a/b…/name`).
/// Returns `None` if the path fits. When not even the last component fits with the ellipsis, it is returned alone
/// (the tab cuts its end). `width` measures one character.
pub(crate) fn elide_path(path: &str, max_width: f32, mut width: impl FnMut(char) -> f32) -> Option<String> {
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
