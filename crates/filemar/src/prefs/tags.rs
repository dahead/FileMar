//! The tags on the Navigation pane page: the tag list in its order – name, color, order – plus a new tag and deleting one. Colors and order
//! change only the list; a new name and deleting go into every file the tag index knows to carry the tag, through a
//! [`TagHost`] the window provides, so the lists follow at once. Deleting asks in place first: it
//! cannot be undone.

use super::dialog::{SettingsDialog, SettingsEvent};
use super::hosts::TagHost;
use super::rows::Rows;
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::controls::{help_text, small_button, swatch};
use crate::widgets::{InputEvent, TextInput, Tooltip, button, text_field};
use filemar_core::folder_colors::{PaletteColor, Rgb};
use filemar_core::settings::Settings;
use filemar_core::tags::TagDef;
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
    tag: &str,
    host: Rc<dyn TagHost>,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) -> Entity<TextInput> {
    if let Some(field) = d.parts().tags.name_field(tag) {
        return field;
    }
    let field = cx.new(|cx| {
        let mut input = TextInput::new(window, cx).with_placeholder(t("tags.e_g_project"));
        input.set_text(tag, cx);
        input
    });
    let old = tag.to_owned();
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
    d.parts_mut().tags.add_name_field(tag, field.clone(), sub);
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
    r.section(t("common.tags"));
    if r.visible(&[t("common.tags"), t("tags.page_help")]) {
        r.add(help_text(t("tags.page_help"), p));
    }
    let defs = s.list.tags.clone().unwrap_or_default();
    for (k, def) in defs.iter().enumerate() {
        if !r.visible(&[&def.name, t("common.tags")]) {
            continue;
        }
        let name = name_field(d, &def.name, host.clone(), window, cx);
        let mut colors = div().flex().items_center();
        for (ci, color) in PaletteColor::ALL.into_iter().enumerate() {
            let (color_name, color) = (color.message_id(), color.rgb());
            let tag = def.name.clone();
            colors = colors.child(
                swatch(
                    gpui::SharedString::from(format!("tag-{k}-c{ci}")),
                    color.to_rgba(),
                    14.0,
                    def.color == color,
                    p,
                )
                .tooltip(Tooltip::text(t(color_name)))
                .on_click(move |_, _, cx| recolor(&tag, color, cx)),
            );
        }
        let (first, last) = (k == 0, k + 1 == defs.len());
        let up = small_button(gpui::SharedString::from(format!("tag-{k}-up")), "↑", !first, p)
            .tooltip(Tooltip::text(t("common.move_up")));
        let down = small_button(gpui::SharedString::from(format!("tag-{k}-down")), "↓", !last, p)
            .tooltip(Tooltip::text(t("common.move_down")));
        let up = if first { up } else { up.on_click(move |_, _, cx| reorder(k, k - 1, cx)) };
        let down = if last { down } else { down.on_click(move |_, _, cx| reorder(k, k + 1, cx)) };
        let tag = def.name.clone();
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
        if let Some(problem) = page.problem(&def.name) {
            r.add(
                div()
                    .pl(px(m::SETTINGS_SPACE_L + m::SETTINGS_SPACE_S))
                    .text_size(px(m::FONT_SMALL))
                    .text_color(Tone::Error.color(p))
                    .child(problem.message()),
            );
        }
        if page.deleting() == Some(def.name.as_str()) {
            r.add(confirm_delete(&def.name, host.clone(), p, cx));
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
    let known: Vec<&String> = defs.iter().map(|d| &d.name).collect();
    d.parts_mut().tags.keep_only(&known);
}

/// "Delete the tag?" in place under its row: what it does and the two buttons.
fn confirm_delete(
    name: &str,
    host: Rc<dyn TagHost>,
    p: &filemar_ui_base::theme::Palette,
    cx: &mut Context<SettingsDialog>,
) -> gpui::Div {
    let tag = name.to_owned();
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

fn recolor(tag: &str, color: Rgb, cx: &mut App) {
    SettingsStore::update(cx, |s| {
        if let Some(d) = s.list.tags.as_mut().and_then(|defs| defs.iter_mut().find(|d| d.name == tag)) {
            d.color = color;
        }
    });
}

fn reorder(from: usize, to: usize, cx: &mut App) {
    SettingsStore::update(cx, |s| {
        if let Some(defs) = s.list.tags.as_mut()
            && from < defs.len()
            && to < defs.len()
        {
            defs.swap(from, to);
        }
    });
}

/// A new tag at the end of the list ("New tag", "New tag 2", …) in a color no tag has yet; renamed in place.
fn add_tag(cx: &mut App) {
    SettingsStore::update(cx, |s| {
        let defs = s.list.tags.get_or_insert_with(Vec::new);
        let base = t("tags.new_tag");
        let name = std::iter::once(base.to_owned())
            .chain((2..).map(|n| format!("{base} {n}")))
            .find(|n| defs.iter().all(|d| &d.name != n))
            .unwrap_or_default();
        let color = filemar_core::tags::unused_color(defs);
        defs.push(TagDef { name, color });
    });
}
