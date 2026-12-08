//! The facts of the properties dialog's pages: the summary of several items and one item's type, path, size,
//! times, attributes and tags.

use super::dialog::Properties;
use super::items::Subject;
use super::page::Page;
use super::rows::{PropertyField, dates, row, size_text, space_rows, tag_line};
use crate::widgets::selectable::{self, Selectable};
use filemar_fs::listing::Attr;
use filemar_fs::path::ItemLocation;
use filemar_fs::usage::FolderSize;
use filemar_i18n::{t, tr_mark};
use filemar_ui_base::format;
use filemar_ui_base::theme::Palette;
use filemar_ui_base::theme::metrics as m;
use gpui::{App, Div, Entity, ParentElement as _, Styled as _, div, px};

/// Several items: their location, total size and contents.
pub(super) fn summary(dialog: &Properties, p: &Palette, cx: &App) -> Div {
    let (items, selection) = (dialog.items(), dialog.selection());
    let sel = |id: PropertyField, text: String| selectable::label(selection, id, text, p, cx);
    let location = items.item(0).folder_path().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut grid = div().flex().flex_col().gap(px(m::PROPERTIES_GAP));
    grid = grid.child(row(t("props.location"), sel(PropertyField::Location, location), p));
    if items.subject() == Subject::Volumes {
        return space_rows(grid, items.total_space(), selection, p, cx);
    }
    let Some(metas) = items.metas() else {
        return grid.child(row(t("common.size"), "…", p));
    };
    let mut counted = FolderSize::default();
    for meta in metas.iter().flatten() {
        if meta.kind.is_folder() {
            counted.folders += 1;
        } else {
            counted.files += 1;
            counted.add_bytes(meta);
        }
    }
    let nfolders = counted.folders;
    // A server's folders are not walked for their totals: no size that would stay "counting" for good.
    if nfolders > 0 && items.all().iter().any(ItemLocation::is_remote) {
        return grid;
    }
    let total = items.total().or((nfolders == 0).then_some((FolderSize::default(), true)));
    size_rows(selection, grid, counted, total, true, p, cx)
}

/// One item: type, full path, link target, size, contents, the four times and attributes.
pub(super) fn item(dialog: &Properties, index: usize, p: &Palette, cx: &App) -> Div {
    let (items, selection) = (dialog.items(), dialog.selection());
    let sel = |id: PropertyField, text: String| selectable::label(selection, id, text, p, cx);
    let page = dialog.page().map(Page::facts);
    let mut grid = div().flex().flex_col().gap(px(m::PROPERTIES_GAP));
    if let Some(name) = page.and_then(|p| p.type_name.clone()) {
        grid = grid.child(row(t("common.type"), sel(PropertyField::Type, name), p));
    }
    let path = items.item(index).to_string();
    grid = grid.child(row(t("props.path"), sel(PropertyField::Path, path), p));
    if let Some(target) = page.and_then(|p| p.link_target.as_ref()) {
        grid = grid.child(row(
            t("props.link_target"),
            sel(PropertyField::LinkTarget, target.to_string_lossy().into_owned()),
            p,
        ));
    }
    let Some(meta) = items.meta(index) else {
        return grid.child(row(t("common.size"), "…", p));
    };
    let dir = meta.kind.is_folder();
    if items.subject() == Subject::Volumes {
        grid = space_rows(grid, page.and_then(|p| p.space), selection, p, cx);
        return dates(grid, &meta, selection, p, cx);
    }
    let mut counted = FolderSize::default();
    if !dir {
        counted.add_bytes(&meta);
    }
    let contents = if dir { page.and_then(|p| p.contents) } else { Some((FolderSize::default(), true)) };
    // A folder on a server is not walked for its total (see the summary).
    if !(dir && items.item(index).is_remote()) {
        grid = size_rows(selection, grid, counted, contents, dir, p, cx);
    }
    grid = dates(grid, &meta, selection, p, cx);
    let shown = |attr| match attr {
        Attr::ReadOnly => Some(tr_mark!("props.read_only")),
        Attr::Hidden => Some(tr_mark!("props.hidden")),
        Attr::Reparse => Some(tr_mark!("props.link")),
        Attr::System | Attr::Archive => None,
    };
    let attrs: Vec<_> = Attr::ALL.into_iter().filter(|&a| meta.attrs.has(a)).filter_map(shown).map(t).collect();
    if !attrs.is_empty() {
        grid = grid.child(row(t("common.attributes"), attrs.join(", "), p));
    }
    if let Some(tags) = page.and_then(|p| p.tags.as_ref()) {
        grid = grid.child(row(t("common.tags"), tag_line(tags, cx), p));
    }
    grid
}

/// Size (counting while `contents` is not final, a minimum while folders could not be read) and, with `contains`,
/// the number of files and folders and of those that could not be read.
fn size_rows(
    selection: &Entity<Selectable<PropertyField>>,
    grid: Div,
    counted: FolderSize,
    contents: Option<(FolderSize, bool)>,
    contains: bool,
    p: &Palette,
    cx: &App,
) -> Div {
    let sel = |id: PropertyField, text: String| selectable::label(selection, id, text, p, cx);
    let (size, done) = contents.unwrap_or_default();
    let total = counted + size;
    let size_line = |bytes: u64| {
        let mut buf = String::new();
        size_text(bytes, &mut buf);
        if total.unreadable > 0 {
            buf = filemar_i18n::tf!("props.size_at_least", buf);
        }
        if !done {
            buf.push_str(t("props.counting_suffix"));
        }
        buf
    };
    let mut grid = grid.child(row(t("common.size"), sel(PropertyField::Size, size_line(total.bytes)), p));
    // Only where the drive told it for every file.
    if let Some(allocated) = total.allocated {
        grid = grid.child(row(t("props.size_disk"), sel(PropertyField::SizeOnDisk, size_line(allocated)), p));
    }
    if contains {
        let (mut files, mut folders) = (String::new(), String::new());
        format::thousands(total.files, &mut files);
        format::thousands(total.folders, &mut folders);
        let mut contains = filemar_i18n::tn!("props.files", total.files, files);
        contains.push_str(", ");
        contains.push_str(&filemar_i18n::tn!("props.folders", total.folders, folders));
        grid = grid.child(row(t("props.contains"), sel(PropertyField::Contains, contains), p));
    }
    if total.unreadable > 0 {
        let mut count = String::new();
        format::thousands(total.unreadable, &mut count);
        let text = filemar_i18n::tn!("props.unreadable_folders", total.unreadable, count);
        grid = grid.child(row("", sel(PropertyField::Unreadable, text), p));
    }
    grid
}
