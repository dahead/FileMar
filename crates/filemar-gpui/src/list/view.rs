//! Painting of the details view: the column header and the visible rows (GPUI's `uniform_list` asks only for the
//! rows in view, so a 100k folder builds the same few dozen rows as a small one), and pointer selection.

use super::{FileList, format};
use crate::theme::{self, Palette, metrics as m, mix};
use filemar_core::i18n::t;
use filemar_core::listing::sort::{SortKey, SortOrder};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::*,
    px, uniform_list,
};
use std::ops::Range;

/// Fixed columns right of the name: (key, title, width, right-aligned).
const COLUMNS: [(SortKey, &str, f32, bool); 3] = [
    (SortKey::Modified, "Date modified", 150.0, false),
    (SortKey::Type, "Type", 150.0, false),
    (SortKey::Size, "Size", 100.0, true),
];

impl Render for FileList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(crate::shared::Shared::get(cx).settings.theme, window);
        self.palette = p;
        let body: AnyElement = if let Some(message) = &self.error {
            centered(message.clone(), p).into_any_element()
        } else if self.view.is_empty() && !self.is_loading() {
            centered(t("This folder is empty.").to_owned(), p).into_any_element()
        } else {
            uniform_list("rows", self.view.len(), cx.processor(|list, range, window, cx| list.rows(range, window, cx)))
                .track_scroll(&self.scroll)
                .flex_1()
                .px(px(m::LIST_MARGIN))
                .into_any_element()
        };
        let drop_bg = mix(p.content, p.accent, 0.08);
        let list = div()
            .key_context("FileList")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .size_full()
            .flex()
            .flex_col()
            .bg(p.content)
            .text_color(p.text)
            .text_size(px(m::FONT_BODY))
            .child(self.header(p, cx))
            .child(body);
        self.ops_background(list, drop_bg)
    }
}

fn centered(text: String, p: &Palette) -> impl IntoElement {
    div().flex_1().flex().justify_center().pt(px(24.0)).text_color(p.text_secondary).child(text)
}

impl FileList {
    fn header(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let cell = |key: SortKey, title: &'static str, right: bool, cx: &mut Context<Self>| {
            let arrow = match self.sort {
                SortOrder { key: k, descending } if k == key => {
                    if descending {
                        " ▾"
                    } else {
                        " ▴"
                    }
                }
                _ => "",
            };
            div()
                .id(title)
                .h_full()
                .flex()
                .items_center()
                .px(px(m::CELL_PAD))
                .when(right, |d| d.justify_end())
                .hover(|s| s.bg(mix(p.content, p.text, 0.06)))
                .on_click(cx.listener(move |list, _, _, cx| list.set_sort(list.sort.clicked(key), cx)))
                .child(SharedString::new_static(t(title)).to_string() + arrow)
        };
        let mut row = div()
            .flex()
            .flex_none()
            .h(px(m::LIST_HEADER_HEIGHT))
            .px(px(m::LIST_MARGIN + 1.0))
            .border_b_1()
            .border_color(p.divider)
            .text_color(p.text_secondary)
            .child(cell(SortKey::Name, "Name", false, cx).flex_1());
        for (key, title, width, right) in COLUMNS {
            row = row.child(cell(key, title, right, cx).w(px(width)).flex_none());
        }
        row
    }

    fn rows(&mut self, range: Range<usize>, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.palette;
        let selected_bg = mix(p.content, p.accent, 0.20);
        let hover_bg = mix(p.content, p.text, 0.06);
        let drop_bg = mix(p.content, p.accent, 0.30);
        let cut = self.cut_names(cx).cloned();
        let mut out = Vec::with_capacity(range.len());
        for row in range {
            let item = self.view[row];
            let it = *self.listing.item(item as usize);
            let selected = self.sel.is_selected(item);
            let focused = self.sel.cursor == Some(item);
            let faded = it.is_hidden() || cut.as_ref().is_some_and(|c| c.contains(self.listing.name(item as usize)));
            let mut el = div()
                .id(row)
                .flex()
                .items_center()
                .w_full()
                .h(px(m::LIST_ROW_HEIGHT))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .when(selected, |d| d.bg(selected_bg))
                .when(!selected, |d| d.hover(|s| s.bg(hover_bg)))
                .when(faded, |d| d.opacity(m::HIDDEN_OPACITY))
                .border_1()
                .border_color(if focused { p.accent } else { gpui::transparent_black().into() })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |list, e: &MouseDownEvent, window, cx| list.row_pressed(row, e, window, cx)),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |list, e: &MouseDownEvent, window, cx| {
                        window.focus(&list.focus, cx);
                        if let Some(&item) = list.view.get(row)
                            && !list.sel.is_selected(item)
                        {
                            list.sel.select_only(item);
                        }
                        cx.emit(super::ListEvent::ContextMenu(e.position));
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .px(px(m::CELL_PAD))
                        .when(it.is_dir(), |d| d.font_weight(FontWeight::MEDIUM))
                        .child(SharedString::from(self.listing.name(item as usize).to_owned())),
                );
            for (key, _, width, right) in COLUMNS {
                let buf = &mut self.buf;
                buf.clear();
                match key {
                    SortKey::Modified => format::date(it.modified, buf),
                    SortKey::Size if !it.is_dir() => format::size_kb(it.size, buf),
                    SortKey::Type => type_fallback(self.listing.ext(item as usize), it.is_dir(), buf),
                    _ => {}
                }
                el = el.child(
                    div()
                        .w(px(width))
                        .flex_none()
                        .px(px(m::CELL_PAD))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_color(p.text_secondary)
                        .when(right, |d| d.flex().justify_end())
                        .child(SharedString::from(buf.clone())),
                );
            }
            out.push(self.ops_row(el, item, drop_bg, cx).into_any_element());
        }
        out
    }

    /// Explorer's click rules: plain click selects only this row, Ctrl toggles, Shift selects the range from the
    /// anchor (Ctrl+Shift adds it); a double click opens.
    fn row_pressed(&mut self, row: usize, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let Some(&item) = self.view.get(row) else { return };
        if e.click_count == 2 {
            self.open_row(row, cx);
            return;
        }
        let mods = e.modifiers;
        if mods.shift {
            self.sel.select_range(&self.view, row, mods.control);
        } else if mods.control {
            self.sel.toggle(item);
        } else {
            self.sel.select_only(item);
        }
        cx.notify();
    }
}

/// Type text until (or if) the system names it: "Folder", "TXT File", "File".
pub fn type_fallback(ext: &str, dir: bool, out: &mut String) {
    if dir {
        out.push_str(t("Folder"));
    } else if ext.is_empty() {
        out.push_str(t("File"));
    } else {
        out.extend(ext.chars().flat_map(char::to_uppercase));
        out.push_str(t(" File"));
    }
}
