//! "Name this group": asked when a tab group is created and from "Rename group …" – the name (with the field
//! focused, Enter confirms) and the group color in one step.

use super::GroupName;
use crate::app_state::settings_store::SettingsStore;
use crate::dialogs::DialogMode;
use crate::widgets::{self, InputEvent, TextInput};
use filemar_core::folder_colors::{PaletteColor, Rgb};
use filemar_core::session::GroupId;
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FontWeight, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

pub(crate) enum GroupNameEvent {
    Cancel,
    Done { group: GroupId, name: Option<GroupName>, color: Rgb },
}

pub(crate) struct GroupNameDialog {
    group: GroupId,
    color: Rgb,
    /// New: the group was just created (the title says so; cancelling keeps it unnamed).
    mode: DialogMode,
    input: Entity<TextInput>,
}

impl EventEmitter<GroupNameEvent> for GroupNameDialog {}

impl GroupNameDialog {
    pub(crate) fn new(
        group: GroupId,
        name: Option<&GroupName>,
        color: Rgb,
        mode: DialogMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder(t("tabs.e_g_work"));
            input.set_text(GroupName::text(name).to_owned(), cx);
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
        Self { group, color, mode, input }
    }

    fn done(&mut self, cx: &mut Context<Self>) {
        let name = GroupName::new(self.input.read(cx).text());
        cx.emit(GroupNameEvent::Done { group: self.group, name, color: self.color });
    }

    fn swatches(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().flex().flex_wrap().gap(px(4.0));
        for (i, color) in PaletteColor::ALL.into_iter().enumerate() {
            let (name, color) = (color.message_id(), color.rgb());
            let selected = self.color == color;
            row = row.child(
                widgets::controls::swatch(("swatch", i), color.to_rgba(), 20.0, selected, p)
                    .tooltip(widgets::Tooltip::text(t(name)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.color = color;
                        cx.notify();
                    })),
            );
        }
        row
    }
}

impl Render for GroupNameDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = SettingsStore::try_read(cx).map(|s| s.appearance.theme).unwrap_or_default();
        let p = filemar_ui_base::theme::palette(theme, window, cx);
        let label = |text: &'static str| div().mt(px(12.0)).mb(px(4.0)).child(t(text));
        let (title, save) = match self.mode {
            DialogMode::New => (t("tabs.name_new_group"), t("tabs.create_group")),
            DialogMode::Edit => (t("tabs.rename_group"), t("common.save")),
        };
        dialog_card(p)
            .child(div().text_size(px(m::FONT_HEADING)).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(label(tr_mark!("common.name")))
            .child(widgets::text_field(&self.input, p, window, cx))
            .child(label(tr_mark!("tabs.color")))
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
                        widgets::button("group_cancel", t("common.cancel"), p)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(GroupNameEvent::Cancel))),
                    ),
            )
    }
}

/// The card of a small dialog (Fluent 2: overlay radius, popup color, shadow).
pub(crate) fn dialog_card(p: &Palette) -> gpui::Div {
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
