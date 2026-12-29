//! Drawing of the properties dialog: the title, the grid of facts (summary or one item), the details, the hash row
//! and the footer with the pager (several items) and Close. Esc and Enter close it, PgUp / PgDn page.

use super::dialog::{Properties, PropertiesMenu};
use super::facts;
use super::hash::Hash;
use super::rows::{PropertyField, row};
use crate::app_state::settings_store::SettingsStore;
use crate::dialogs::base::DialogEvent;
use crate::widgets::controls;
use crate::widgets::corner::{Corner, CornerButton};
use crate::widgets::dropdown::{dropdown, value_entries};
use crate::widgets::selectable;
use crate::widgets::{Tooltip, button, modal, text_field};
use filemar_core::keys::Key;
use filemar_fs::usage::{Digest, HashAlgorithm};
use filemar_i18n::{t, tf};
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, ClipboardItem, Context, Div, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

impl Render for Properties {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let items = self.items();
        let title = match self.page() {
            Some(page) => items.item(page.index()).name().into_owned(),
            None => filemar_i18n::tf!("common.x_items", items.len()),
        };
        let mut body = div().flex().flex_col().gap(px(m::PROPERTIES_GAP));
        body = match self.page() {
            Some(page) => body.child(facts::item(self, page.index(), p, cx)),
            None => body.child(facts::summary(self, p, cx)),
        };
        if let Some(page) = self.page()
            && let Some(details) = &page.facts().details
        {
            let entity = cx.entity();
            let on_mode =
                move |who, right, cx: &mut gpui::App| entity.update(cx, |d, cx| d.toggle_mode(who, right, cx));
            body = body.child(super::details::view(
                details,
                page.mode_error(),
                (self.selection(), cx),
                self.access_scroll(),
                p,
                on_mode,
            ));
        }
        if self.page_is_file() {
            body = body.child(hash_row(self, p, window, cx));
        }
        modal::dialog_frame(m::PROPERTIES_WIDTH, p, cx)
            .id("properties")
            .track_focus(self.focus())
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if selectable::handle_key(this.selection(), e, cx) {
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
            .child(
                controls::heading(title, m::FONT_HEADING, p)
                    .mb(px(8.0))
                    .pr(px(Corner::of(p, cx).taken(&[CornerButton::Close]))),
            )
            .child(body)
            .child(footer(self, p, cx))
    }
}

/// Pager (several items) on the left, Close on the right.
fn footer(dialog: &Properties, p: &Palette, cx: &mut Context<Properties>) -> Div {
    let mut footer = div().flex().items_center().justify_between().gap(px(8.0)).mt(px(16.0));
    let items = dialog.items();
    if items.paged() {
        let at = dialog.page().map_or(0, |p| p.index() + 1);
        let position = match at {
            0 => t("props.summary").to_owned(),
            n => filemar_i18n::tf!("common.x_of_y", n, items.len()),
        };
        let (first, last) = (at == 0, at == items.len());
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
    footer.child(button("close", t("common.close"), p).on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close))))
}

/// The hash of the shown file: the algorithm (a drop-down, remembered) with Calculate or Cancel, below it the
/// progress, or the hash with Copy and a compare field.
fn hash_row(dialog: &mut Properties, p: &Palette, window: &mut Window, cx: &mut Context<Properties>) -> Div {
    let current = dialog.hash_algorithm();
    let entity = cx.entity();
    let algorithm = dropdown(
        &dialog.menus().view(),
        PropertiesMenu::HashAlgorithm,
        current.name(),
        m::PROPERTIES_HASH_CHOICE,
        p,
        Properties::menus_mut,
        move |_| {
            let entity = entity.clone();
            value_entries(
                HashAlgorithm::ALL,
                |a| a.name().into(),
                &current,
                move |a, _, cx| {
                    entity.update(cx, |d, cx| d.set_hash_algorithm(a, cx));
                },
            )
        },
        cx,
    );
    let Some(page) = dialog.page() else { return div() };
    let size = dialog.items().meta(page.index()).map_or(0, |m| m.size);
    let action: AnyElement = match page.hash() {
        Hash::Running { .. } => button("cancel-hash", t("common.cancel"), p)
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
    match page.hash() {
        Hash::Idle => {}
        Hash::Running { read, .. } => {
            let fraction = if size > 0 { *read as f32 / size as f32 } else { 0.0 };
            content = content.child(controls::progress_bar(fraction, m::PROPERTIES_HASH_BAR, p));
        }
        Hash::Failed(e) => {
            let text = tf!("common.cannot_read_file", e);
            content = content.child(div().text_color(Tone::Error.color(p)).child(text));
        }
        Hash::Done(digest) => {
            let digest = digest.clone();
            let hex = digest.to_string();
            let Some(field) = dialog.compare_field(window, cx) else { return div() };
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
                        .child(selectable::label(dialog.selection(), PropertyField::Hash, hex.clone(), p, cx)),
                )
                .child(
                    controls::small_button("copy-hash", t("common.copy"), true, p)
                        .tooltip(Tooltip::text(t("props.copy_hash")))
                        .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))),
                );
            content = content.child(line).child(text_field(&field, p, window, cx));
            if !wanted.is_empty() {
                let (text, color) = if Digest::from_hex(digest.algorithm(), &wanted).as_ref() == Some(&digest) {
                    (t("props.hashes_match"), Tone::Success.color(p))
                } else {
                    (t("props.hashes_differ"), Tone::Error.color(p))
                };
                content = content.child(div().text_color(color).child(text));
            }
        }
    }
    div().flex().flex_col().pt(px(4.0)).child(row(t("props.hash"), content, p))
}
