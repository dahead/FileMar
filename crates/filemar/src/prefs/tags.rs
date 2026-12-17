//! The tags on the Navigation pane page: the tag list in its order – name, color (one of the palette's or any color
//! from the color dialog), order – plus a new tag and deleting one. Colors and order change only the list; a new name and deleting go into every file the tag index knows to carry the tag, through a
//! [`TagHost`] the window provides, so the lists follow at once. Deleting asks in place first: it
//! cannot be undone.

use super::dialog::{SettingsDialog, SettingsEvent};
use super::hosts::TagHost;
use super::page::SettingsSection;
use super::rows::Rows;
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::color_pick::{ColorPick, custom_swatch};
use crate::widgets::controls::{help_text, palette_swatches, small_button};
use crate::widgets::modal;
use crate::widgets::{InputEvent, TextInput, Tooltip, button, text_field};
use filemar_core::folder_colors::Rgb;
use filemar_core::settings::Settings;
use filemar_core::tags::TagDef;
use filemar_fs::tags::TagId;
use filemar_i18n::t;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::metrics as m;
use gpui::{
    App, AppContext as _, Context, Entity, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};
use std::rc::Rc;

/// The name field of `tag` (kept while the page is open, so typing is not interrupted).
fn name_field(
    d: &mut SettingsDialog,
    tag: &TagId,
    host: Rc<dyn TagHost>,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) -> Entity<TextInput> {
    if let Some(field) = d.parts().tags.name_field(tag) {
        return field;
    }
    let field = cx.new(|cx| {
        let mut input = TextInput::new(window, cx).on_layer(modal::layer()).with_placeholder(t("tags.e_g_project"));
        input.set_text(tag.name().as_str(), cx);
        input
    });
    let old = tag.clone();
    let sub = cx.subscribe_in(&field, window, move |d, field, e: &InputEvent, window, cx| match e {
        InputEvent::Submit | InputEvent::Blur => {
            let typed = field.read(cx).text().trim().to_owned();
            if d.parts_mut().tags.commit(&old, &typed, field, host.as_ref(), window, cx) {
                cx.notify();
            }
        }
        InputEvent::Cancel => cx.emit(SettingsEvent::Close),
        _ => {}
    });
    d.parts_mut().tags.add_name_field(tag.clone(), field.clone(), sub);
    field
}

/// The tag list: name, color, order and delete per tag, then "New tag".
pub(crate) fn rows(
    d: &mut SettingsDialog,
    r: &mut Rows,
    s: &Settings,
    host: Rc<dyn TagHost>,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    let p = r.p();
    r.section_of(SettingsSection::Tags);
    if r.visible(&[t("common.tags"), t("tags.page_help")]) {
        r.add(help_text(t("tags.page_help"), p));
    }
    let defs = s.list.tags.clone().unwrap_or_default();
    for (k, def) in defs.iter().enumerate() {
        if !r.visible(&[def.name.as_str(), t("common.tags")]) {
            continue;
        }
        let id = def.id();
        let name = name_field(d, &id, host.clone(), window, cx);
        let tag = id.clone();
        let current = def.color;
        let custom =
            custom_swatch(&format!("tag-{k}"), def.color, 14.0, p).on_click(cx.listener(move |d, _, window, cx| {
                let tag = tag.clone();
                let pick = ColorPick::open(current, p, window, cx, move |d: &mut SettingsDialog, chosen, _, cx| {
                    if let Some(color) = chosen {
                        recolor(&tag, color, cx);
                    }
                    d.parts_mut().tags.set_picker(None);
                });
                d.parts_mut().tags.set_picker(Some(pick));
                cx.notify();
            }));
        let colors = palette_swatches(&format!("tag-{k}"), def.color, 14.0, p, |color| {
            let tag = id.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| recolor(&tag, color, cx)
        })
        .flex_nowrap()
        .child(custom);
        let (first, last) = (k == 0, k + 1 == defs.len());
        let up = small_button(gpui::SharedString::from(format!("tag-{k}-up")), "↑", !first, p)
            .tooltip(Tooltip::text(t("common.move_up")));
        let down = small_button(gpui::SharedString::from(format!("tag-{k}-down")), "↓", !last, p)
            .tooltip(Tooltip::text(t("common.move_down")));
        let up = if first { up } else { up.on_click(move |_, _, cx| reorder(k, k - 1, cx)) };
        let down = if last { down } else { down.on_click(move |_, _, cx| reorder(k, k + 1, cx)) };
        let tag = id.clone();
        let delete = small_button(gpui::SharedString::from(format!("tag-{k}-delete")), t("tags.delete_tag"), true, p)
            .on_click(cx.listener(move |d, _, _, cx| {
                d.parts_mut().tags.ask_delete(Some(tag.clone()));
                cx.notify();
            }));
        r.add(
            div()
                .flex()
                .items_center()
                .gap(px(m::SETTINGS_SPACE_M))
                .child(div().size(px(12.0)).rounded(px(6.0)).bg(def.color.to_rgba()))
                .child(text_field(&name, p, window, cx).w(px(180.0)))
                .child(colors)
                .child(up)
                .child(down)
                .child(delete),
        );
        let page = &d.parts().tags;
        if let Some(problem) = page.problem(&id) {
            r.add(
                div()
                    .pl(px(m::SETTINGS_SPACE_L + m::SETTINGS_SPACE_S))
                    .text_size(px(m::FONT_SMALL))
                    .text_color(Tone::Error.color(p))
                    .child(problem.message()),
            );
        }
        if page.deleting() == Some(&id) {
            r.add(confirm_delete(&id, host.clone(), p, cx));
        }
    }
    if r.visible(&[t("tags.new_tag"), t("common.tags")]) {
        r.add(
            div()
                .flex()
                .pt(px(m::SETTINGS_SPACE_S))
                .child(button("new-tag", t("tags.new_tag"), p).on_click(move |_, _, cx| add_tag(cx))),
        );
    }
    let known: Vec<TagId> = defs.iter().map(TagDef::id).collect();
    d.parts_mut().tags.keep_only(&known);
}

/// "Delete the tag?" in place under its row: what it does and the two buttons.
fn confirm_delete(
    tag: &TagId,
    host: Rc<dyn TagHost>,
    p: &filemar_ui_base::theme::Palette,
    cx: &mut Context<SettingsDialog>,
) -> gpui::Div {
    let tag = tag.clone();
    let yes =
        small_button("tag-delete-yes", t("tags.delete_tag"), true, p).on_click(cx.listener(move |d, _, window, cx| {
            d.parts_mut().tags.ask_delete(None);
            host.delete(&tag, window, cx);
        }));
    let no = small_button("tag-delete-no", t("common.cancel"), true, p).on_click(cx.listener(|d, _, _, cx| {
        d.parts_mut().tags.ask_delete(None);
        cx.notify();
    }));
    // The question above its two buttons, so the text wraps in the page's width.
    div()
        .flex()
        .flex_col()
        .gap(px(m::SETTINGS_SPACE_S))
        .pl(px(m::SETTINGS_SPACE_L + m::SETTINGS_SPACE_S))
        .pb(px(m::SETTINGS_SPACE_M))
        .child(help_text(t("tags.delete_tag_explained"), p))
        .child(div().flex().gap(px(m::SETTINGS_SPACE_S)).child(yes).child(no))
}

fn recolor(tag: &TagId, color: Rgb, cx: &mut App) {
    SettingsStore::update(cx, |s| {
        if let Some(list) = s.list.tags.as_mut() {
            list.recolor(tag, color);
        }
    });
}

fn reorder(from: usize, to: usize, cx: &mut App) {
    SettingsStore::update(cx, |s| {
        if let Some(list) = s.list.tags.as_mut() {
            list.swap(from, to);
        }
    });
}

/// A new tag at the end of the list ("New tag", "New tag 2", …) in a color no tag has yet; renamed in place.
fn add_tag(cx: &mut App) {
    SettingsStore::update(cx, |s| {
        let list = s.list.tags.get_or_insert_with(Default::default);
        let base = t("tags.new_tag");
        let name = std::iter::once(base.to_owned())
            .chain((2..1000).map(|n| format!("{base} {n}")))
            .find_map(|n| list.check_name(None, &n).ok());
        if let Some(name) = name {
            let color = list.unused_color();
            list.put(None, TagDef { name, color });
        }
    });
}
