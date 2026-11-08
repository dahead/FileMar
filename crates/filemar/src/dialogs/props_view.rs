//! Drawing of the properties dialog: the title, the grid of facts, the details (`props_details`), the hash section
//! and the Close button. Esc and Enter close it.

use super::DialogEvent;
use super::properties::{Hash, Properties};
use crate::list::format;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use crate::widgets::controls::{self, error_color, good_color};
use crate::widgets::selectable;
use crate::widgets::{Tooltip, button, modal, text_field};
use filemar_core::i18n::t;
use filemar_core::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_READONLY, ATTR_REPARSE};
use gpui::{
    AnyElement, ClipboardItem, Context, Div, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

/// One row of a properties grid: secondary label in a fixed column, the value beside it.
pub(super) fn row(label: &str, value: impl IntoElement, p: &Palette) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(16.0))
        .min_h(px(22.0))
        .child(div().flex_none().w(px(m::PROPERTIES_LABEL_WIDTH)).text_color(p.text_secondary).child(label.to_owned()))
        .child(div().flex_1().min_w_0().overflow_hidden().child(value))
}

impl Render for Properties {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::palette(Shared::get(cx).settings.theme, window);
        let title = match &self.paths[..] {
            [one] => one.file_name().map_or_else(|| one.to_string_lossy(), |n| n.to_string_lossy()).into_owned(),
            many => filemar_core::tf!("{} items", many.len()),
        };
        let mut body = div().flex().flex_col().gap(px(6.0)).child(self.facts(p, cx));
        if let Some(details) = &self.details {
            let entity = cx.entity();
            let on_mode = move |mode, cx: &mut gpui::App| entity.update(cx, |d, _| d.set_mode(mode));
            body = body.child(super::props_details::view(
                details,
                self.mode_error.as_deref(),
                (&self.selection, cx),
                p,
                on_mode,
            ));
        }
        if self.is_single_file() {
            body = body.child(self.hash_section(p, window, cx));
        }
        modal::dialog_frame(m::PROPERTIES_WIDTH, p)
            .id("properties")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                if selectable::handle_key(&this.selection, e, cx) {
                    cx.stop_propagation();
                    return;
                }
                if matches!(e.keystroke.key.as_str(), "escape" | "enter") {
                    cx.stop_propagation();
                    cx.emit(DialogEvent::Close);
                }
            }))
            .child(controls::heading(title, m::FONT_HEADING).mb(px(10.0)))
            .child(body)
            .child(modal::button_row([button("close", t("Close"), p)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))
                .into_any_element()]))
    }
}

impl Properties {
    /// Type, location, size, contents, dates and attributes.
    fn facts(&self, p: &Palette, cx: &gpui::App) -> Div {
        let sel = |id: &'static str, text: String| selectable::label(&self.selection, id, text, p, cx);
        let mut grid = div().flex().flex_col().gap(px(6.0));
        if let ([_], Some(name)) = (&self.paths[..], &self.type_name) {
            grid = grid.child(row(t("Type"), sel("type", name.clone()), p));
        }
        let location = self.paths[0].parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        grid = grid.child(row(t("Location"), sel("location", location), p));
        if let Some(target) = &self.link_target {
            grid = grid.child(row(t("Link target"), sel("link_target", target.to_string_lossy().into_owned()), p));
        }
        let Some(metas) = &self.metas else {
            return grid.child(row(t("Size"), "…", p));
        };
        let (mut bytes, mut nfiles, mut nfolders) = (0u64, 0u64, 0u64);
        for meta in metas.iter().flatten() {
            if meta.attrs & ATTR_DIRECTORY != 0 {
                nfolders += 1;
            } else {
                nfiles += 1;
                bytes += meta.size;
            }
        }
        let mut computing = nfolders > 0;
        if let Some((size, done)) = self.contents {
            bytes += size.bytes;
            nfiles += size.files;
            nfolders += size.folders;
            computing = !done;
        }
        let mut buf = String::new();
        size_text(bytes, &mut buf);
        if computing {
            buf.push_str(t("  (counting …)"));
        }
        grid = grid.child(row(t("Size"), sel("size", buf), p));
        if nfolders > 0 || self.paths.len() > 1 {
            let mut contains = String::new();
            format::thousands(nfiles, &mut contains);
            contains.push_str(if nfiles == 1 { t(" file, ") } else { t(" files, ") });
            format::thousands(nfolders, &mut contains);
            contains.push_str(if nfolders == 1 { t(" folder") } else { t(" folders") });
            grid = grid.child(row(t("Contains"), sel("contains", contains), p));
        }
        if let [Some(meta)] = &metas[..] {
            let mut date = String::new();
            format::date(meta.created, &mut date);
            if !date.is_empty() {
                grid = grid.child(row(t("Created"), sel("created", date.clone()), p));
            }
            format::date(meta.modified, &mut date);
            grid = grid.child(row(t("Modified"), sel("modified", date), p));
            let mut attrs = Vec::new();
            if meta.attrs & ATTR_READONLY != 0 {
                attrs.push(t("Read-only"));
            }
            if meta.attrs & ATTR_HIDDEN != 0 {
                attrs.push(t("Hidden"));
            }
            if meta.attrs & ATTR_REPARSE != 0 {
                attrs.push(t("Link"));
            }
            if !attrs.is_empty() {
                grid = grid.child(row(t("Attributes"), attrs.join(", "), p));
            }
        }
        grid
    }

    /// The hash of a single file: a button, then progress with Cancel, then the hash with Copy and a compare field.
    fn hash_section(&mut self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let name = self.hash_algorithm.name();
        let size = self.metas.as_ref().and_then(|m| m[0]).map_or(0, |m| m.size);
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .mt(px(6.0))
            .child(controls::separator(p))
            .child(div().text_color(p.text_secondary).child(name));
        let content: AnyElement = match &self.hash {
            Hash::Idle => button("hash", filemar_core::tf!("Calculate {}", name), p)
                .on_click(cx.listener(|this, _, _, cx| this.start_hash(cx)))
                .into_any_element(),
            Hash::Running(done, _) => {
                let fraction = if size > 0 { *done as f32 / size as f32 } else { 0.0 };
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(controls::progress_bar(fraction, m::PROPERTIES_WIDTH - 170.0, p))
                    .child(button("cancel-hash", t("Cancel"), p).on_click(cx.listener(|this, _, _, cx| {
                        if let Hash::Running(_, control) = &this.hash {
                            control.cancel();
                        }
                        cx.notify();
                    })))
                    .into_any_element()
            }
            Hash::Failed(e) => div().text_color(error_color(p)).child(e.clone()).into_any_element(),
            Hash::Done(hex) => {
                let hex = hex.clone();
                let field = self.compare_field(window, cx);
                let wanted = field.read(cx).text().trim().to_owned();
                let copy = hex.clone();
                let mut done = div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(m::FONT_MONO))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(selectable::label(&self.selection, "hash", hex.clone(), p, cx)),
                            )
                            .child(
                                button("copy-hash", t("Copy"), p).tooltip(Tooltip::text(t("Copy the hash"))).on_click(
                                    move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone())),
                                ),
                            ),
                    )
                    .child(text_field(&field, p, window, cx));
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
        section = section.child(content);
        section
    }
}

/// "1.4 MB (1,468,006 bytes)".
fn size_text(bytes: u64, out: &mut String) {
    out.clear();
    format::size_human(bytes, out);
    let mut exact = String::new();
    format::thousands(bytes, &mut exact);
    out.push_str(" (");
    out.push_str(&exact);
    out.push_str(t(" bytes)"));
}
