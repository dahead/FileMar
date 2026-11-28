//! The tags on the Navigation pane page: the tag list in its order – name, color, order – plus a new tag and deleting one. Colors and order
//! change only the list; a new name and deleting go into every file the tag index knows to carry the tag, through a
//! [`TagHost`] the window provides (`app/tagging.rs`), so the lists follow at once. Deleting asks in place first: it
//! cannot be undone.

use super::SettingsDialog;
use super::rows::{Rows, update_settings};
use crate::theme::metrics as m;
use crate::theme::rgb;
use crate::widgets::controls::{help_text, small_button, swatch};
use crate::widgets::{InputEvent, TextInput, Tooltip, button, text_field};
use filemar_core::folder_colors::{PALETTE, Rgb};
use filemar_core::settings::Settings;
use filemar_core::tags::{self, TagDef};
use filemar_i18n::t;
use gpui::{
    App, AppContext as _, Context, Entity, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px,
};
use std::collections::HashMap;
use std::rc::Rc;

/// What the tags page needs from the window: changes that reach the files.
pub(crate) trait TagHost {
    /// The tag `old` is called `new` now, in the list and in every file carrying it.
    fn rename(&self, old: &str, new: &str, cx: &mut App);
    /// The tag `name` leaves the list and every file carrying it.
    fn delete(&self, name: &str, cx: &mut App);
}

#[derive(Default)]
pub(crate) struct TagsPage {
    /// Name fields by the tag's name when the field was made.
    names: HashMap<String, (Entity<TextInput>, Subscription)>,
    /// Why a typed name was not taken, by tag.
    problems: HashMap<String, &'static str>,
    /// The tag whose deletion waits for its confirmation.
    deleting: Option<String>,
}

impl TagsPage {
    fn name_field(
        &mut self,
        tag: &str,
        host: Rc<dyn TagHost>,
        window: &mut Window,
        cx: &mut Context<SettingsDialog>,
    ) -> Entity<TextInput> {
        if let Some((field, _)) = self.names.get(tag) {
            return field.clone();
        }
        let field = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder(t("tags.e_g_project"));
            input.set_text(tag, cx);
            input
        });
        let old = tag.to_owned();
        let sub = cx.subscribe(&field, move |d, field, e: &InputEvent, cx| match e {
            InputEvent::Submit | InputEvent::Blur => {
                let typed = field.read(cx).text().trim().to_owned();
                d.tags.commit(&old, &typed, &field, host.as_ref(), cx);
            }
            InputEvent::Cancel => cx.emit(super::SettingsEvent::Close),
            _ => {}
        });
        self.names.insert(tag.to_owned(), (field.clone(), sub));
        field
    }

    /// A name typed for the tag `old`: taken when it fits (the files follow), else the reason shows and the field
    /// gets the old name back.
    fn commit(
        &mut self,
        old: &str,
        typed: &str,
        field: &Entity<TextInput>,
        host: &dyn TagHost,
        cx: &mut Context<SettingsDialog>,
    ) {
        if typed == old {
            self.problems.remove(old);
            return;
        }
        let defs = crate::shared::Shared::get(cx).settings().tags.clone().unwrap_or_default();
        let problem = tags::invalid_name(typed)
            .or_else(|| defs.iter().any(|d| d.name == typed).then_some(filemar_i18n::tr_mark!("tags.name_taken")));
        match problem {
            Some(problem) => {
                self.problems.insert(old.to_owned(), problem);
                field.update(cx, |f, cx| f.set_text(old, cx));
            }
            None => {
                self.problems.remove(old);
                self.names.remove(old);
                host.rename(old, typed, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn rows(
        &mut self,
        r: &mut Rows,
        s: &Settings,
        host: Rc<dyn TagHost>,
        window: &mut Window,
        cx: &mut Context<SettingsDialog>,
    ) {
        let p = r.p;
        r.section(t("common.tags"));
        if r.visible(&[t("common.tags"), t("tags.page_help")]) {
            r.add(help_text(t("tags.page_help"), p));
        }
        let defs = s.tags.clone().unwrap_or_default();
        for (k, def) in defs.iter().enumerate() {
            if !r.visible(&[&def.name, t("common.tags")]) {
                continue;
            }
            let name = self.name_field(&def.name, host.clone(), window, cx);
            let mut colors = div().flex().items_center();
            for (ci, (color_name, color)) in PALETTE.into_iter().enumerate() {
                let tag = def.name.clone();
                colors = colors.child(
                    swatch(gpui::SharedString::from(format!("tag-{k}-c{ci}")), rgb(color), 14.0, def.color == color, p)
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
            let delete =
                small_button(gpui::SharedString::from(format!("tag-{k}-delete")), t("tags.delete_tag"), true, p)
                    .on_click(cx.listener(move |d, _, _, cx| {
                        d.tags.deleting = Some(tag.clone());
                        cx.notify();
                    }));
            r.add(
                div()
                    .flex()
                    .items_center()
                    .gap(px(m::SETTINGS_SPACE_M))
                    .child(div().size(px(12.0)).rounded(px(6.0)).bg(rgb(def.color)))
                    .child(text_field(&name, p, window, cx).w(px(180.0)))
                    .child(colors)
                    .child(up)
                    .child(down)
                    .child(delete),
            );
            if let Some(problem) = self.problems.get(&def.name) {
                r.add(
                    div()
                        .pl(px(m::SETTINGS_SPACE_L + m::SETTINGS_SPACE_S))
                        .text_size(px(m::FONT_SMALL))
                        .text_color(crate::widgets::controls::error_color(p))
                        .child(t(problem)),
                );
            }
            if self.deleting.as_deref() == Some(def.name.as_str()) {
                r.add(self.confirm_delete(&def.name, host.clone(), p, cx));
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
        self.names.retain(|n, _| known.contains(&n));
        self.problems.retain(|n, _| known.contains(&n));
    }

    /// "Delete the tag?" in place under its row: what it does and the two buttons.
    fn confirm_delete(
        &self,
        name: &str,
        host: Rc<dyn TagHost>,
        p: &crate::theme::Palette,
        cx: &mut Context<SettingsDialog>,
    ) -> gpui::Div {
        let tag = name.to_owned();
        let yes =
            small_button("tag-delete-yes", t("tags.delete_tag"), true, p).on_click(cx.listener(move |d, _, _, cx| {
                d.tags.deleting = None;
                host.delete(&tag, cx);
            }));
        let no = small_button("tag-delete-no", t("common.cancel"), true, p).on_click(cx.listener(|d, _, _, cx| {
            d.tags.deleting = None;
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
}

fn recolor(tag: &str, color: Rgb, cx: &mut App) {
    update_settings(cx, |s| {
        if let Some(d) = s.tags.as_mut().and_then(|defs| defs.iter_mut().find(|d| d.name == tag)) {
            d.color = color;
        }
    });
}

fn reorder(from: usize, to: usize, cx: &mut App) {
    update_settings(cx, |s| {
        if let Some(defs) = s.tags.as_mut()
            && from < defs.len()
            && to < defs.len()
        {
            defs.swap(from, to);
        }
    });
}

/// A new tag at the end of the list ("New tag", "New tag 2", …) in a color no tag has yet; renamed in place.
fn add_tag(cx: &mut App) {
    update_settings(cx, |s| {
        let defs = s.tags.get_or_insert_with(Vec::new);
        let base = t("tags.new_tag");
        let name = std::iter::once(base.to_owned())
            .chain((2..).map(|n| format!("{base} {n}")))
            .find(|n| defs.iter().all(|d| &d.name != n))
            .unwrap_or_default();
        let color =
            PALETTE.iter().map(|(_, c)| *c).find(|c| defs.iter().all(|d| d.color != *c)).unwrap_or(PALETTE[0].1);
        defs.push(TagDef { name, color });
    });
}
