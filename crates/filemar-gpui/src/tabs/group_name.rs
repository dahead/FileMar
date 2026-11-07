//! "Name this group": asked when a tab group is created and from "Rename group …" – the name (with the field
//! focused, Enter confirms) and the group color in one step.

use super::menu::rgb;
use crate::theme::{Palette, metrics as m};
use crate::widgets::{self, InputEvent, TextInput};
use filemar_core::folder_colors::{PALETTE, Rgb};
use filemar_core::i18n::t;
use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

pub enum GroupNameEvent {
    Cancel,
    Done { group: String, name: String, color: Rgb },
}

pub struct GroupName {
    group: String,
    color: Rgb,
    /// The group was just created (the title says so; cancelling keeps it unnamed).
    new: bool,
    input: Entity<TextInput>,
}

impl EventEmitter<GroupNameEvent> for GroupName {}

impl GroupName {
    pub fn new(
        group: String,
        name: String,
        color: Rgb,
        new: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder(t("e.g. Work"));
            input.set_text(name, cx);
            input.select_all(cx);
            input
        });
        cx.subscribe(&input, |this, _, e: &InputEvent, cx| match e {
            InputEvent::Submit => this.done(cx),
            InputEvent::Cancel => cx.emit(GroupNameEvent::Cancel),
            _ => {}
        })
        .detach();
        let focus = gpui::Focusable::focus_handle(input.read(cx), cx);
        window.focus(&focus, cx);
        Self { group, color, new, input }
    }

    fn done(&mut self, cx: &mut Context<Self>) {
        let name = self.input.read(cx).text().trim().to_owned();
        cx.emit(GroupNameEvent::Done { group: self.group.clone(), name, color: self.color });
    }

    fn swatches(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().flex().flex_wrap().gap(px(4.0));
        for (i, (name, color)) in PALETTE.iter().enumerate() {
            let (color, selected) = (*color, self.color == *color);
            row = row.child(
                div()
                    .id(("swatch", i))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded_full()
                    .border_2()
                    .border_color(if selected { p.text } else { gpui::transparent_black().into() })
                    .hover(|s| s.border_color(p.text_tertiary))
                    .tooltip(widgets::Tooltip::text(t(name)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.color = color;
                        cx.notify();
                    }))
                    .child(div().size(px(20.0)).rounded_full().bg(rgb(color))),
            );
        }
        row
    }
}

impl Render for GroupName {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.try_global::<crate::shared::Shared>().map(|s| s.settings.theme).unwrap_or_default();
        let p = crate::theme::palette(theme, window);
        let label = |text: &'static str| div().mt(px(12.0)).mb(px(4.0)).child(t(text));
        let save = if self.new { t("Create group") } else { t("Save") };
        dialog_card(p)
            .child(div().text_size(px(m::FONT_HEADING)).font_weight(FontWeight::SEMIBOLD).child(if self.new {
                t("Name the new group")
            } else {
                t("Rename group")
            }))
            .child(label("Name"))
            .child(widgets::text_field(&self.input, p, window, cx))
            .child(label("Color"))
            .child(self.swatches(p, cx))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .mt(px(20.0))
                    .child(
                        widgets::primary_button("group_save", save, p)
                            .on_click(cx.listener(|this, _, _, cx| this.done(cx))),
                    )
                    .child(
                        widgets::button("group_cancel", t("Cancel"), p)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(GroupNameEvent::Cancel))),
                    ),
            )
    }
}

/// The card of a small dialog (Fluent 2: overlay radius, popup color, shadow).
pub fn dialog_card(p: &Palette) -> gpui::Div {
    div()
        .w(px(m::CONFIRM_WIDTH))
        .flex()
        .flex_col()
        .p(px(m::DIALOG_PADDING as f32))
        .rounded(px(m::RADIUS_OVERLAY as f32))
        .bg(p.popup)
        .border_1()
        .border_color(p.divider)
        .shadow_lg()
        .text_color(p.text)
        .text_size(px(m::FONT_BODY))
}
