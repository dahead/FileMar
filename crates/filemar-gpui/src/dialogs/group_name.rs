//! "Name this group": asked when a tab group is created and from "Rename group …" – the name (with the field
//! focused, Enter confirms) and the group color in one step.

use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::controls::{self, rgb, swatch};
use crate::widgets::{InputEvent, TextInput, Tooltip, button, modal, primary_button, text_field};
use filemar_core::folder_colors::{PALETTE, Rgb};
use filemar_core::i18n::t;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    px,
};

pub enum GroupNameAnswer {
    Cancel,
    Done { group: String, name: String, color: Rgb },
}

pub struct GroupName {
    pub group: String,
    pub color: Rgb,
    /// The group was just created (the title says so; cancelling keeps it unnamed).
    pub new: bool,
    name: Entity<TextInput>,
    focus: FocusHandle,
    _sub: Subscription,
}

impl EventEmitter<GroupNameAnswer> for GroupName {}

/// Opens with the name field focused.
impl Focusable for GroupName {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.name.read(cx).focus_handle(cx)
    }
}

impl GroupName {
    pub fn new(
        group: String,
        name: String,
        color: Rgb,
        new: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| TextInput::new(window, cx).with_placeholder(t("e.g. Work")));
        input.update(cx, |i, cx| {
            i.set_text(name, cx);
            i.select_all(cx);
        });
        let sub = cx.subscribe(&input, |this, _, e: &InputEvent, cx| match e {
            InputEvent::Submit => this.done(cx),
            InputEvent::Cancel => cx.emit(GroupNameAnswer::Cancel),
            _ => {}
        });
        GroupName { group, color, new, name: input, focus: cx.focus_handle(), _sub: sub }
    }

    fn done(&mut self, cx: &mut Context<Self>) {
        let name = self.name.read(cx).text().trim().to_owned();
        cx.emit(GroupNameAnswer::Done { group: self.group.clone(), name, color: self.color });
    }
}

impl Render for GroupName {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::palette(Shared::get(cx).settings.theme, window);
        let mut colors = div().flex().flex_wrap().gap(px(2.0));
        for (i, (color_name, color)) in PALETTE.into_iter().enumerate() {
            colors = colors.child(
                swatch(("color", i), rgb(color), 20.0, self.color == color, p)
                    .tooltip(Tooltip::text(t(color_name)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.color = color;
                        cx.notify();
                    })),
            );
        }
        let label = if self.new { t("Create group") } else { t("Save") };
        modal::dialog_frame(m::CONFIRM_WIDTH, p)
            .id("group-name")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| match e.keystroke.key.as_str() {
                "escape" => {
                    cx.stop_propagation();
                    cx.emit(GroupNameAnswer::Cancel);
                }
                "enter" => {
                    cx.stop_propagation();
                    this.done(cx);
                }
                _ => {}
            }))
            .child(controls::heading(
                if self.new { t("Name the new group") } else { t("Rename group") },
                m::FONT_HEADING,
            ))
            .child(div().mt(px(12.0)).mb(px(4.0)).child(t("Name")))
            .child(text_field(&self.name, p, window, cx))
            .child(div().mt(px(12.0)).mb(px(4.0)).child(t("Color")))
            .child(colors)
            .child(modal::button_row([
                primary_button("save", label, p)
                    .on_click(cx.listener(|this, _, _, cx| this.done(cx)))
                    .into_any_element(),
                button("cancel", t("Cancel"), p)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(GroupNameAnswer::Cancel)))
                    .into_any_element(),
            ]))
    }
}
