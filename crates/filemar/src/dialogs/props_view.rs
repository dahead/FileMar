//! Drawing of the properties dialog: the title, the grid of facts (summary or one item), the details
//! (`props_details`), the hash row and the footer with the pager (several items) and Close. Esc and Enter close it,
//! PgUp / PgDn page.

use super::DialogEvent;
use super::properties::{Hash, Properties};
use crate::commands::key::Key;
use crate::list::format;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use crate::widgets::controls::{self, error_color, good_color};
use crate::widgets::dropdown::{choice_entries, dropdown};
use crate::widgets::selectable;
use crate::widgets::{Tooltip, button, modal, text_field};
use filemar_core::folder_sizes::FolderSize;
use filemar_core::hash::HashAlgorithm;
use filemar_core::i18n::t;
use filemar_core::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_READONLY, ATTR_REPARSE, ItemMeta};
use filemar_core::tr_mark;
use gpui::{
    AnyElement, ClipboardItem, Context, Div, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

/// One row of a properties grid: secondary label in a fixed column, the value beside it.
pub(super) fn row(label: &str, value: impl IntoElement, p: &Palette) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(12.0))
        .min_h(px(m::PROPERTIES_ROW))
        .child(div().flex_none().w(px(m::PROPERTIES_LABEL_WIDTH)).text_color(p.text_secondary).child(label.to_owned()))
        .child(div().flex_1().min_w_0().overflow_hidden().child(value))
}

impl Render for Properties {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::palette(Shared::get(cx).settings.theme, window);
        let title = match &self.page {
            Some(page) => {
                let path = &self.paths[page.index];
                path.file_name().map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy()).into_owned()
            }
            None => filemar_core::tf!("common.x_items", self.paths.len()),
        };
        let mut body = div().flex().flex_col().gap(px(m::PROPERTIES_GAP));
        body = match &self.page {
            Some(page) => body.child(self.item_facts(page.index, p, cx)),
            None => body.child(self.summary_facts(p, cx)),
        };
        if let Some(page) = &self.page
            && let Some(details) = &page.details
        {
            let entity = cx.entity();
            let on_mode = move |mask, cx: &mut gpui::App| entity.update(cx, |d, cx| d.toggle_mode(mask, cx));
            body = body.child(super::props_details::view(
                details,
                page.mode_error.as_deref(),
                (&self.selection, cx),
                p,
                on_mode,
            ));
        }
        if self.page_is_file() {
            body = body.child(self.hash_row(p, window, cx));
        }
        modal::dialog_frame(m::PROPERTIES_WIDTH, p)
            .id("properties")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if selectable::handle_key(&this.selection, e, cx) {
                    cx.stop_propagation();
                    return;
                }
                match Key::of(&e.keystroke) {
                    Some(Key::Escape) => cx.emit(DialogEvent::Close),
                    Some(Key::Enter) if !crate::widgets::focus::on_button(window) => cx.emit(DialogEvent::Close),
                    Some(Key::PageUp) => this.step(-1, cx),
                    Some(Key::PageDown) => this.step(1, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(controls::heading(title, m::FONT_HEADING).mb(px(8.0)).pr(px(m::DIALOG_CLOSE_BUTTON)))
            .child(body)
            .child(self.footer(p, cx))
    }
}

impl Properties {
    /// Several items: their location, total size and contents.
    fn summary_facts(&self, p: &Palette, cx: &gpui::App) -> Div {
        let sel = |id: &'static str, text: String| selectable::label(&self.selection, id, text, p, cx);
        let location = self.paths[0].parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let mut grid = div().flex().flex_col().gap(px(m::PROPERTIES_GAP));
        grid = grid.child(row(t("props.location"), sel("location", location), p));
        if self.volumes {
            return space_rows(grid, self.total_space, &self.selection, p, cx);
        }
        let Some(metas) = &self.metas else {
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
        if nfolders > 0 && self.paths.iter().any(|p| filemar_core::remote::is_remote(p)) {
            return grid;
        }
        let total = self.total.or((nfolders == 0).then_some((FolderSize::default(), true)));
        self.size_rows(grid, counted, total, true, p, cx)
    }

    /// One item: type, full path, link target, size, contents, the four times and attributes.
    fn item_facts(&self, index: usize, p: &Palette, cx: &gpui::App) -> Div {
        let sel = |id: &'static str, text: String| selectable::label(&self.selection, id, text, p, cx);
        let page = self.page.as_ref();
        let mut grid = div().flex().flex_col().gap(px(m::PROPERTIES_GAP));
        if let Some(name) = page.and_then(|p| p.type_name.clone()) {
            grid = grid.child(row(t("common.type"), sel("type", name), p));
        }
        let path = self.paths[index].to_string_lossy().into_owned();
        grid = grid.child(row(t("props.path"), sel("path", path), p));
        if let Some(target) = page.and_then(|p| p.link_target.as_ref()) {
            grid =
                grid.child(row(t("props.link_target"), sel("link_target", target.to_string_lossy().into_owned()), p));
        }
        let Some(meta) = self.meta(index) else {
            return grid.child(row(t("common.size"), "…", p));
        };
        let dir = meta.attrs & ATTR_DIRECTORY != 0;
        if self.volumes {
            grid = space_rows(grid, page.and_then(|p| p.space), &self.selection, p, cx);
            return dates(grid, &meta, &self.selection, p, cx);
        }
        let counted = if dir {
            FolderSize::default()
        } else {
            FolderSize { bytes: meta.size, allocated: meta.allocated, ..FolderSize::default() }
        };
        let contents = if dir { page.and_then(|p| p.contents) } else { Some((FolderSize::default(), true)) };
        // A folder on a server is not walked for its total (see the summary).
        if !(dir && filemar_core::remote::is_remote(&self.paths[index])) {
            grid = self.size_rows(grid, counted, contents, dir, p, cx);
        }
        grid = dates(grid, &meta, &self.selection, p, cx);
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
        &self,
        grid: Div,
        counted: FolderSize,
        contents: Option<(FolderSize, bool)>,
        contains: bool,
        p: &Palette,
        cx: &gpui::App,
    ) -> Div {
        let sel = |id: &'static str, text: String| selectable::label(&self.selection, id, text, p, cx);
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
            let mut contains = filemar_core::tn!("props.files", total.files, files);
            contains.push_str(", ");
            contains.push_str(&filemar_core::tn!("props.folders", total.folders, folders));
            grid = grid.child(row(t("props.contains"), sel("contains", contains), p));
        }
        grid
    }

    /// Pager (several items) on the left, Close on the right.
    fn footer(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let mut footer = div().flex().items_center().justify_between().gap(px(8.0)).mt(px(16.0));
        if self.paged() {
            let at = self.page.as_ref().map_or(0, |p| p.index + 1);
            let position = match at {
                0 => t("props.summary").to_owned(),
                n => filemar_core::tf!("common.x_of_y", n, self.paths.len()),
            };
            let (first, last) = (at == 0, at == self.paths.len());
            footer = footer.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        controls::small_button("prev", "‹", !first, p)
                            .tooltip(Tooltip::text(format!("{}  PgUp", t("props.previous"))))
                            .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
                    )
                    .child(div().min_w(px(64.0)).flex().justify_center().text_color(p.text_secondary).child(position))
                    .child(
                        controls::small_button("next", "›", !last, p)
                            .tooltip(Tooltip::text(format!("{}  PgDn", t("props.next"))))
                            .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
                    ),
            );
        } else {
            footer = footer.child(div());
        }
        footer.child(
            button("close", t("common.close"), p).on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close))),
        )
    }

    /// The hash of the shown file: the algorithm (a drop-down, remembered) with Calculate or Cancel, below it the
    /// progress, or the hash with Copy and a compare field.
    fn hash_row(&mut self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let options: Vec<(HashAlgorithm, SharedString)> =
            HashAlgorithm::ALL.iter().map(|&a| (a, SharedString::from(a.name()))).collect();
        let current = self.hash_algorithm;
        let entity = cx.entity();
        let algorithm = dropdown(
            &self.menus.view(),
            "hash-algorithm",
            current.name(),
            m::PROPERTIES_HASH_CHOICE,
            p,
            |d: &mut Properties| &mut d.menus,
            move |_| {
                let entity = entity.clone();
                choice_entries(&options, current, move |a, _, cx| {
                    entity.update(cx, |d, cx| d.set_hash_algorithm(a, cx));
                })
            },
            cx,
        );
        let Some(page) = &self.page else { return div() };
        let size = self.meta(page.index).map_or(0, |m| m.size);
        let action: AnyElement = match &page.hash {
            Hash::Running(..) => button("cancel-hash", t("common.cancel"), p)
                .on_click(cx.listener(|this, _, _, cx| this.cancel_hash(cx)))
                .into_any_element(),
            Hash::Done(_) => div().into_any_element(),
            Hash::Idle | Hash::Failed(_) => button("hash", t("props.calculate"), p)
                .on_click(cx.listener(|this, _, _, cx| this.start_hash(cx)))
                .into_any_element(),
        };
        let mut content = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(div().flex().items_center().gap(px(8.0)).child(algorithm).child(action));
        match &page.hash {
            Hash::Idle => {}
            Hash::Running(done, _) => {
                let fraction = if size > 0 { *done as f32 / size as f32 } else { 0.0 };
                content = content.child(controls::progress_bar(fraction, m::PROPERTIES_HASH_BAR, p));
            }
            Hash::Failed(e) => content = content.child(div().text_color(error_color(p)).child(e.clone())),
            Hash::Done(hex) => {
                let hex = hex.clone();
                let Some(field) = self.compare_field(window, cx) else { return div() };
                let wanted = field.read(cx).text().trim().to_owned();
                let copy = hex.clone();
                let line = div()
                    .flex()
                    .items_start()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(m::FONT_MONO))
                            .font_weight(FontWeight::MEDIUM)
                            .child(selectable::label(&self.selection, "hash", hex.clone(), p, cx)),
                    )
                    .child(
                        controls::small_button("copy-hash", t("common.copy"), true, p)
                            .tooltip(Tooltip::text(t("props.copy_hash")))
                            .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))),
                    );
                content = content.child(line).child(text_field(&field, p, window, cx));
                if !wanted.is_empty() {
                    let (text, color) = if wanted.eq_ignore_ascii_case(&hex) {
                        (t("props.hashes_match"), good_color(p))
                    } else {
                        (t("props.hashes_differ"), error_color(p))
                    };
                    content = content.child(div().text_color(color).child(text));
                }
            }
        }
        div().flex().flex_col().pt(px(4.0)).child(row(t("props.hash"), content, p))
    }
}

/// A drive: capacity, used and free space with a bar of how full it is ("…" until read).
fn space_rows(
    grid: Div,
    space: Option<filemar_platform::DiskSpace>,
    selection: &gpui::Entity<selectable::Selectable>,
    p: &Palette,
    cx: &gpui::App,
) -> Div {
    let Some(space) = space else {
        return grid.child(row(t("props.capacity"), "…", p));
    };
    let used = space.total.saturating_sub(space.free);
    let mut text = String::new();
    let mut grid = grid;
    for (id, label, bytes) in [
        ("capacity", tr_mark!("props.capacity"), space.total),
        ("used", tr_mark!("props.used_space"), used),
        ("free", tr_mark!("props.free_space"), space.free),
    ] {
        size_text(bytes, &mut text);
        grid = grid.child(row(t(label), selectable::label(selection, id, text.clone(), p, cx), p));
    }
    let fraction = if space.total > 0 { used as f32 / space.total as f32 } else { 0.0 };
    grid.child(
        row("", controls::progress_bar(fraction, m::PROPERTIES_WIDTH - m::PROPERTIES_LABEL_WIDTH - 72.0, p), p)
            .items_center(),
    )
}

/// Created, Modified, Accessed and Changed; unknown times are left out.
fn dates(
    mut grid: Div,
    meta: &ItemMeta,
    selection: &gpui::Entity<selectable::Selectable>,
    p: &Palette,
    cx: &gpui::App,
) -> Div {
    let mut text = String::new();
    for (id, label, time) in [
        ("created", tr_mark!("props.created"), meta.created),
        ("modified", tr_mark!("props.modified"), meta.modified),
        ("accessed", tr_mark!("props.accessed"), meta.accessed),
        ("changed", tr_mark!("props.changed"), meta.changed),
    ] {
        format::date(time, &mut text);
        if !text.is_empty() {
            grid = grid.child(row(t(label), selectable::label(selection, id, text.clone(), p, cx), p));
        }
    }
    grid
}

/// "1.4 MB (1,468,006 bytes)".
fn size_text(bytes: u64, out: &mut String) {
    out.clear();
    let (mut human, mut exact) = (String::new(), String::new());
    format::size_human(bytes, &mut human);
    format::thousands(bytes, &mut exact);
    out.push_str(&filemar_core::tf!("props.size_bytes", human, exact));
}

/// The tags of a stored value, each with its color dot (gray for a tag not in the list), like the Tags column.
fn tag_line(value: &str, cx: &gpui::App) -> Div {
    let defs = crate::shared::Shared::get(cx).settings.tags.as_deref().unwrap_or_default();
    let mut line = div().flex().flex_wrap().items_center().gap(px(10.0));
    for name in filemar_core::tags::names(value) {
        let color = defs.iter().find(|d| d.name == name).map_or_else(filemar_core::tags::gray, |d| d.color);
        line = line.child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .child(div().size(px(m::TAG_DOT)).rounded_full().bg(crate::widgets::controls::rgb(color)))
                .child(name.to_owned()),
        );
    }
    line
}
