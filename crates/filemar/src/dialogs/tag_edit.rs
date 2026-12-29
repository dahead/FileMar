//! "New tag" and "Edit tag": a tag's name and color in one step. The name is checked while typing (not empty, no
//! comma, not taken by another tag); the button stays disabled with the reason below the field until it fits. The
//! color is one of the palette's or any color from the color dialog, which opens over this dialog.

use crate::app_state::settings_store::SettingsStore;
use crate::widgets::color_pick::{self, ColorPick};
use crate::widgets::{self, InputEvent, TextInput, controls, modal};
use filemar_core::folder_colors::Rgb;
use filemar_core::keys::Key;
use filemar_core::tags::{TagList, TagNameProblem};
use filemar_fs::tags::{TagId, TagName, TagNameError};
use filemar_i18n::t;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

pub(crate) enum TagEditEvent {
    Cancel,
    /// The tag `old` (`None`: a new one) is now called `name` and has `color`.
    Done {
        old: Option<TagId>,
        name: TagName,
        color: Rgb,
    },
}

pub(crate) struct TagEdit {
    old: Option<TagId>,
    color: Rgb,
    input: Entity<TextInput>,
    /// The tag list when the dialog opened (a name may not be taken twice).
    list: TagList,
    /// The color dialog, while it is open.
    picker: Option<ColorPick>,
}

impl EventEmitter<TagEditEvent> for TagEdit {}

impl Focusable for TagEdit {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl TagEdit {
    /// Edits the tag `old` of `list` (or makes a new one with `old = None`) starting with `color`.
    pub(crate) fn new(
        old: Option<TagId>,
        list: TagList,
        color: Rgb,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = old.as_ref().map(ToString::to_string).unwrap_or_default();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).on_layer(modal::layer()).with_placeholder(t("tags.e_g_project"));
            input.set_text(&name, cx);
            input.select_all(cx);
            input
        });
        cx.subscribe(&input, |this, _, e: &InputEvent, cx| match e {
            InputEvent::Changed => cx.notify(),
            InputEvent::Submit => this.done(cx),
            InputEvent::Cancel => cx.emit(TagEditEvent::Cancel),
            _ => {}
        })
        .detach();
        Self { old, color, input, list, picker: None }
    }

    /// The typed name, or why it cannot be taken.
    fn name(&self, cx: &App) -> Result<TagName, TagNameProblem> {
        self.list.check_name(self.old.as_ref(), self.input.read(cx).text())
    }

    fn done(&mut self, cx: &mut Context<Self>) {
        if let Ok(name) = self.name(cx) {
            cx.emit(TagEditEvent::Done { old: self.old.clone(), name, color: self.color });
        }
    }

    fn swatches(&self, p: &'static Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let custom = color_pick::custom_swatch("tag_swatch", self.color, 20.0, p).on_click(cx.listener(
            move |this, _, window, cx| {
                let pick = ColorPick::open(this.color, p, window, cx, |this: &mut Self, chosen, _, _| {
                    this.color = chosen.unwrap_or(this.color);
                    this.picker = None;
                });
                this.picker = Some(pick);
                cx.notify();
            },
        ));
        controls::palette_swatches("tag_swatch", self.color, 20.0, p, |color| {
            cx.listener(move |this, _, _, cx| {
                this.color = color;
                cx.notify();
            })
        })
        .gap(px(4.0))
        .child(custom)
    }
}

impl Render for TagEdit {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let (title, action) = match self.old {
            None => (t("tags.new_tag"), t("tags.create_tag")),
            Some(_) => (t("tags.edit_tag"), t("common.save")),
        };
        let problem = self.name(cx).err();
        let ok = if problem.is_none() {
            widgets::primary_button("tag_ok", action, p).on_click(cx.listener(|this, _, _, cx| this.done(cx)))
        } else {
            controls::disabled_button("tag_ok", action, p)
        };
        let cancel = widgets::button("tag_cancel", t("common.cancel"), p)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(TagEditEvent::Cancel)));
        // An empty field says nothing yet: the reason shows once something was typed.
        let shown = problem.filter(|&p| p != TagNameProblem::Invalid(TagNameError::Empty));
        let label = |text: &'static str| div().mt(px(12.0)).mb(px(4.0)).child(t(text));
        modal::dialog_frame(m::CONFIRM_WIDTH, p, cx)
            .id("tag_edit")
            .on_key_down(cx.listener(|_, e: &KeyDownEvent, _, cx| {
                if Key::of(&e.keystroke) == Some(Key::Escape) {
                    cx.stop_propagation();
                    cx.emit(TagEditEvent::Cancel);
                }
            }))
            .child(controls::heading(title, m::FONT_HEADING, p))
            .child(label("common.name"))
            .child(widgets::text_field(&self.input, p, window, cx))
            .children(shown.map(|problem| {
                let text = problem.message();
                div().mt(px(6.0)).text_size(px(m::FONT_SMALL)).text_color(Tone::Error.color(p)).child(text)
            }))
            .child(label("tabs.color"))
            .child(self.swatches(p, cx))
            .child(modal::button_row([ok.into_any_element(), cancel.into_any_element()], p))
            .children(self.picker.as_ref().map(|pick| pick.overlay(p, window, cx)))
    }
}
