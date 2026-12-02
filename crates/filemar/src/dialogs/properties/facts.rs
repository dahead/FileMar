//! The facts of the properties dialog's pages: the summary of several items and one item's type, path, size,
//! times, attributes and tags.

use super::dialog::Properties;
use super::page::Page;
use super::rows::{dates, row, size_text, space_rows, tag_line};
use crate::widgets::selectable::{self, Selectable};
use filemar_fs::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_READONLY, ATTR_REPARSE};
use filemar_fs::usage::FolderSize;
use filemar_i18n::{t, tr_mark};
use filemar_ui_base::format;
use filemar_ui_base::theme::Palette;
use filemar_ui_base::theme::metrics as m;
use gpui::{App, Div, Entity, ParentElement as _, Styled as _, div, px};

/// Several items: their location, total size and contents.
pub(super) fn summary(dialog: &Properties, p: &Palette, cx: &App) -> Div {
    let (items, selection) = (dialog.items(), dialog.selection());
    let sel = |id: &'static str, text: String| selectable::label(selection, id, text, p, cx);
    let location = items.path(0).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut grid = div().flex().flex_col().gap(px(m::PROPERTIES_GAP));
    grid = grid.child(row(t("props.location"), sel("location", location), p));
    if items.volumes() {
        return space_rows(grid, items.total_space(), selection, p, cx);
    }
    let Some(metas) = items.metas() else {
        return grid.child(row(t("common.size"), "…", p));
    };
    let mut counted = FolderSize::default();
    for meta in metas.iter().flatten() {
        if meta.attrs & ATTR_DIRECTORY != 0 {
            counted.folders += 1;
        } else {
            counted.files += 1;
            counted.bytes += meta.size;
            counted.allocated += meta.allocated;
        }
    }
    let nfolders = counted.folders;
    // A server's folders are not walked for their totals: no size that would stay "counting" for good.
    if nfolders > 0 && items.paths().iter().any(|p| filemar_fs::server::is_remote(p)) {
        return grid;
    }
    let total = items.total().or((nfolders == 0).then_some((FolderSize::default(), true)));
    size_rows(selection, grid, counted, total, true, p, cx)
}

/// One item: type, full path, link target, size, contents, the four times and attributes.
pub(super) fn item(dialog: &Properties, index: usize, p: &Palette, cx: &App) -> Div {
    let (items, selection) = (dialog.items(), dialog.selection());
    let sel = |id: &'static str, text: String| selectable::label(selection, id, text, p, cx);
    let page = dialog.page().map(Page::facts);
    let mut grid = div().flex().flex_col().gap(px(m::PROPERTIES_GAP));
    if let Some(name) = page.and_then(|p| p.type_name.clone()) {
        grid = grid.child(row(t("common.type"), sel("type", name), p));
    }
    let path = items.path(index).to_string_lossy().into_owned();
    grid = grid.child(row(t("props.path"), sel("path", path), p));
    if let Some(target) = page.and_then(|p| p.link_target.as_ref()) {
        grid = grid.child(row(t("props.link_target"), sel("link_target", target.to_string_lossy().into_owned()), p));
    }
    let Some(meta) = items.meta(index) else {
        return grid.child(row(t("common.size"), "…", p));
    };
    let dir = meta.attrs & ATTR_DIRECTORY != 0;
    if items.volumes() {
        grid = space_rows(grid, page.and_then(|p| p.space), selection, p, cx);
        return dates(grid, &meta, selection, p, cx);
    }
    let counted = if dir {
        FolderSize::default()
    } else {
        FolderSize { bytes: meta.size, allocated: meta.allocated, ..FolderSize::default() }
    };
    let contents = if dir { page.and_then(|p| p.contents) } else { Some((FolderSize::default(), true)) };
    // A folder on a server is not walked for its total (see the summary).
    if !(dir && filemar_fs::server::is_remote(items.path(index))) {
        grid = size_rows(selection, grid, counted, contents, dir, p, cx);
    }
    grid = dates(grid, &meta, selection, p, cx);
    let mut attrs = Vec::new();
    for (bit, name) in [
        (ATTR_READONLY, tr_mark!("props.read_only")),
        (ATTR_HIDDEN, tr_mark!("props.hidden")),
        (ATTR_REPARSE, tr_mark!("props.link")),
    ] {
        if meta.attrs & bit != 0 {
            attrs.push(t(name));
        }
    }
    if !attrs.is_empty() {
        grid = grid.child(row(t("common.attributes"), attrs.join(", "), p));
    }
    if let Some(value) = page.and_then(|p| p.tags.as_deref()) {
        grid = grid.child(row(t("common.tags"), tag_line(value, cx), p));
    }
    grid
}

/// Size (counting while `contents` is not final) and, with `contains`, the number of files and folders.
fn size_rows(
    selection: &Entity<Selectable>,
    grid: Div,
    counted: FolderSize,
    contents: Option<(FolderSize, bool)>,
    contains: bool,
    p: &Palette,
    cx: &App,
) -> Div {
    let sel = |id: &'static str, text: String| selectable::label(selection, id, text, p, cx);
    let (size, done) = contents.unwrap_or_default();
    let total = FolderSize {
        bytes: counted.bytes + size.bytes,
        allocated: counted.allocated + size.allocated,
        files: counted.files + size.files,
        folders: counted.folders + size.folders,
    };
    let mut buf = String::new();
    size_text(total.bytes, &mut buf);
    if !done {
        buf.push_str(t("props.counting_suffix"));
    }
    let mut grid = grid.child(row(t("common.size"), sel("size", buf), p));
    // Only where the drive told it (0: unknown, or nothing stored here yet, like a cloud placeholder).
    if total.allocated > 0 {
        let mut buf = String::new();
        size_text(total.allocated, &mut buf);
        if !done {
            buf.push_str(t("props.counting_suffix"));
        }
        grid = grid.child(row(t("props.size_disk"), sel("size_on_disk", buf), p));
    }
    if contains {
        let (mut files, mut folders) = (String::new(), String::new());
        format::thousands(total.files, &mut files);
        format::thousands(total.folders, &mut folders);
        let mut contains = filemar_i18n::tn!("props.files", total.files, files);
        contains.push_str(", ");
        contains.push_str(&filemar_i18n::tn!("props.folders", total.folders, folders));
        grid = grid.child(row(t("props.contains"), sel("contains", contains), p));
    }
    grid
}
