//! Drawing of the properties dialog: the title, the grid of facts (summary or one item), the details
//! (`props_details`), the hash row and the footer with the pager (several items) and Close. Esc and Enter close it,
//! PgUp / PgDn page.

use super::DialogEvent;
use super::properties::{Hash, Page, Properties};
use crate::list::format;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use crate::widgets::controls::{self, error_color, good_color};
use crate::widgets::selectable;
use crate::widgets::{Tooltip, button, modal, text_field};
use filemar_core::folder_sizes::FolderSize;
use filemar_core::i18n::t;
use filemar_core::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_READONLY, ATTR_REPARSE, ItemMeta};
use filemar_core::tr_mark;
use gpui::{
    AnyElement, ClipboardItem, Context, Div, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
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
            // A node is named by its label, once its plugin said it.
            Some(Page { node: Some(Ok(rows)), .. }) if !rows.is_empty() => rows[0].1.clone(),
            Some(page) if super::properties::is_node(&self.paths[page.index]) => String::new(),
            Some(page) => {
                let path = &self.paths[page.index];
                path.file_name().map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy()).into_owned()
            }
            None => filemar_core::tf!("{} items", self.paths.len()),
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
            let on_mode = move |mode, cx: &mut gpui::App| entity.update(cx, |d, _| d.set_mode(mode));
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
        if let Some(page) = &self.page {
            for (title, rows) in &page.plugins {
                let mut section = div()
                    .flex()
                    .flex_col()
                    .child(div().font_weight(FontWeight::SEMIBOLD).mb(px(4.0)).child(title.clone()));
                for (label, value) in rows {
                    section = section.child(row(label, value.clone(), p));
                }
                body = body.child(section);
            }
        }
        modal::dialog_frame(m::PROPERTIES_WIDTH, p)
            .id("properties")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if selectable::handle_key(&this.selection, e, cx) {
                    cx.stop_propagation();
                    return;
                }
                match e.keystroke.key.as_str() {
                    "escape" => cx.emit(DialogEvent::Close),
                    "enter" if !crate::widgets::focus::on_button(window) => cx.emit(DialogEvent::Close),
                    "pageup" => this.step(-1, cx),
                    "pagedown" => this.step(1, cx),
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
        let mut grid = div().flex().flex_col().gap(px(m::PROPERTIES_GAP));
        if super::properties::is_node(&self.paths[0]) {
            // Nodes have no sizes to add up: where they lie, and how many they are.
            let container = crate::plugins::vfs::facts::container(&self.paths[0]);
            let location = container.and_then(|c| crate::plugins::vfs::address::display(&c)).unwrap_or_default();
            grid = grid.child(row(t("Location"), sel("location", location), p));
            let mut count = String::new();
            crate::list::format::thousands(self.paths.len() as u64, &mut count);
            return grid.child(row(t("Items"), sel("items", count), p));
        }
        let location = self.paths[0].parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        grid = grid.child(row(t("Location"), sel("location", location), p));
        if self.volumes {
            return space_rows(grid, self.total_space, &self.selection, p, cx);
        }
        let Some(metas) = &self.metas else {
            return grid.child(row(t("Size"), "…", p));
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
        let total = self.total.or((nfolders == 0).then_some((FolderSize::default(), true)));
        self.size_rows(grid, counted, total, true, p, cx)
    }

    /// One item: type, full path, link target, size, contents, the four times and attributes.
    fn item_facts(&self, index: usize, p: &Palette, cx: &gpui::App) -> Div {
        let sel = |id: &'static str, text: String| selectable::label(&self.selection, id, text, p, cx);
        let page = self.page.as_ref();
        let mut grid = div().flex().flex_col().gap(px(m::PROPERTIES_GAP));
        if super::properties::is_node(&self.paths[index]) {
            // A plugin's node: what it has, each value under the title of its field.
            return match page.and_then(|p| p.node.as_ref()) {
                Some(Ok(rows)) => rows.iter().enumerate().skip(1).fold(grid, |grid, (i, (title, text))| {
                    grid.child(row(
                        title,
                        selectable::label(&self.selection, format!("node-{i}"), text.clone(), p, cx),
                        p,
                    ))
                }),
                Some(Err(reason)) => grid.child(div().text_color(p.text_secondary).child(reason.clone())),
                None => grid.child(row(t("Type"), "…", p)),
            };
        }
        if let Some(name) = page.and_then(|p| p.type_name.clone()) {
            grid = grid.child(row(t("Type"), sel("type", name), p));
        }
        let path = self.paths[index].to_string_lossy().into_owned();
        grid = grid.child(row(t("Path"), sel("path", path), p));
        if let Some(target) = page.and_then(|p| p.link_target.as_ref()) {
            grid = grid.child(row(t("Link target"), sel("link_target", target.to_string_lossy().into_owned()), p));
        }
        let Some(meta) = self.meta(index) else {
            return grid.child(row(t("Size"), "…", p));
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
        grid = self.size_rows(grid, counted, contents, dir, p, cx);
        grid = dates(grid, &meta, &self.selection, p, cx);
        let mut attrs = Vec::new();
        for (bit, name) in [
            (ATTR_READONLY, tr_mark!("Read-only")),
            (ATTR_HIDDEN, tr_mark!("Hidden")),
            (ATTR_REPARSE, tr_mark!("Link")),
        ] {
            if meta.attrs & bit != 0 {
                attrs.push(t(name));
            }
        }
        if !attrs.is_empty() {
            grid = grid.child(row(t("Attributes"), attrs.join(", "), p));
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
            buf.push_str(t("  (counting …)"));
        }
        let mut grid = grid.child(row(t("Size"), sel("size", buf), p));
        // Only where the drive told it (0: unknown, or nothing stored here yet, like a cloud placeholder).
        if total.allocated > 0 {
            let mut buf = String::new();
            size_text(total.allocated, &mut buf);
            if !done {
                buf.push_str(t("  (counting …)"));
            }
            grid = grid.child(row(t("Size on disk"), sel("size_on_disk", buf), p));
        }
        if contains {
            let (mut files, mut folders) = (String::new(), String::new());
            format::thousands(total.files, &mut files);
            format::thousands(total.folders, &mut folders);
            let mut contains = filemar_core::tn!("{} file", "{} files", total.files, files);
            contains.push_str(", ");
            contains.push_str(&filemar_core::tn!("{} folder", "{} folders", total.folders, folders));
            grid = grid.child(row(t("Contains"), sel("contains", contains), p));
        }
        grid
    }

    /// Pager (several items) on the left, Close on the right.
    fn footer(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let mut footer = div().flex().items_center().justify_between().gap(px(8.0)).mt(px(16.0));
        if self.paged() {
            let at = self.page.as_ref().map_or(0, |p| p.index + 1);
            let position = match at {
                0 => t("Summary").to_owned(),
                n => filemar_core::tf!("{} of {}", n, self.paths.len()),
            };
            let (first, last) = (at == 0, at == self.paths.len());
            footer = footer.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        controls::small_button("prev", "‹", !first, p)
                            .tooltip(Tooltip::text(format!("{}  PgUp", t("Previous"))))
                            .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
                    )
                    .child(div().min_w(px(64.0)).flex().justify_center().text_color(p.text_secondary).child(position))
                    .child(
                        controls::small_button("next", "›", !last, p)
                            .tooltip(Tooltip::text(format!("{}  PgDn", t("Next"))))
                            .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
                    ),
            );
        } else {
            footer = footer.child(div());
        }
        footer.child(button("close", t("Close"), p).on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close))))
    }

    /// The hash of the shown file in one row: the algorithm as the label, then a button, progress with Cancel, or
    /// the hash with Copy and a compare field.
    fn hash_row(&mut self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let name = self.hash_algorithm.name();
        let Some(page) = &self.page else { return div() };
        let size = self.meta(page.index).map_or(0, |m| m.size);
        let content: AnyElement = match &page.hash {
            Hash::Idle => button("hash", t("Calculate"), p)
                .on_click(cx.listener(|this, _, _, cx| this.start_hash(cx)))
                .into_any_element(),
            Hash::Running(done, _) => {
                let fraction = if size > 0 { *done as f32 / size as f32 } else { 0.0 };
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(controls::progress_bar(fraction, m::PROPERTIES_WIDTH - 260.0, p))
                    .child(
                        button("cancel-hash", t("Cancel"), p)
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_hash(cx))),
                    )
                    .into_any_element()
            }
            Hash::Failed(e) => div().text_color(error_color(p)).child(e.clone()).into_any_element(),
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
                        controls::small_button("copy-hash", t("Copy"), true, p)
                            .tooltip(Tooltip::text(t("Copy the hash")))
                            .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))),
                    );
                let mut done =
                    div().flex().flex_col().gap(px(4.0)).child(line).child(text_field(&field, p, window, cx));
                if !wanted.is_empty() {
                    let (text, color) = if wanted.eq_ignore_ascii_case(&hex) {
                        (t("✔ The hashes match."), good_color(p))
                    } else {
                        (t("✖ The hashes differ."), error_color(p))
                    };
                    done = done.child(div().text_color(color).child(text));
                }
                done.into_any_element()
            }
        };
        div().flex().flex_col().pt(px(4.0)).child(row(name, content, p))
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
        return grid.child(row(t("Capacity"), "…", p));
    };
    let used = space.total.saturating_sub(space.free);
    let mut text = String::new();
    let mut grid = grid;
    for (id, label, bytes) in [
        ("capacity", tr_mark!("Capacity"), space.total),
        ("used", tr_mark!("Used space"), used),
        ("free", tr_mark!("Free space"), space.free),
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
        ("created", tr_mark!("Created"), meta.created),
        ("modified", tr_mark!("Modified"), meta.modified),
        ("accessed", tr_mark!("Accessed"), meta.accessed),
        ("changed", tr_mark!("Changed"), meta.changed),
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
    out.push_str(&filemar_core::tf!("{} ({} bytes)", human, exact));
}
