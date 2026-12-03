//! "New tag" and "Edit tag": a tag's name and color in one step. The name is checked while typing (not empty, no
//! comma, not taken by another tag); the button stays disabled with the reason below the field until it fits.

use crate::app_state::settings_store::SettingsStore;
use crate::widgets::{self, InputEvent, TextInput, controls, modal};
use filemar_core::folder_colors::{PaletteColor, Rgb};
use filemar_i18n::t;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::keys::Key;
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
        old: Option<String>,
        name: String,
        color: Rgb,
    },
}

pub(crate) struct TagEdit {
    old: Option<String>,
    color: Rgb,
    input: Entity<TextInput>,
    /// Names of the other tags (a name may not be taken twice).
    taken: Vec<String>,
}

impl EventEmitter<TagEditEvent> for TagEdit {}

impl Focusable for TagEdit {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl TagEdit {
    /// Edits the tag `old` (or makes a new one with `old = None`) starting with `name` and `color`.
    pub(crate) fn new(
        old: Option<String>,
        name: &str,
        color: Rgb,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder(t("tags.e_g_project"));
            input.set_text(name, cx);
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
        let list = SettingsStore::read(cx).list.tags.as_deref().unwrap_or_default();
        let taken = list.iter().filter(|d| Some(&d.name) != old.as_ref()).map(|d| d.name.clone()).collect();
        Self { old, color, input, taken }
    }

    fn name(&self, cx: &App) -> String {
        self.input.read(cx).text().trim().to_owned()
    }

    /// Why the typed name cannot be taken (a message id).
    fn problem(&self, cx: &App) -> Option<&'static str> {
        let name = self.name(cx);
        filemar_core::tags::invalid_name(&name)
            .or_else(|| self.taken.contains(&name).then_some(filemar_i18n::tr_mark!("tags.name_taken")))
    }

    fn done(&mut self, cx: &mut Context<Self>) {
        if self.problem(cx).is_none() {
            cx.emit(TagEditEvent::Done { old: self.old.clone(), name: self.name(cx), color: self.color });
        }
    }

    fn swatches(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().flex().flex_wrap().gap(px(4.0));
        for (i, color) in PaletteColor::ALL.into_iter().enumerate() {
            let (name, color) = (color.message_id(), color.rgb());
            let selected = self.color == color;
            row = row.child(
                controls::swatch(("tag_swatch", i), color.to_rgba(), 20.0, selected, p)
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

impl Render for TagEdit {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let (title, action) = match self.old {
            None => (t("tags.new_tag"), t("tags.create_tag")),
            Some(_) => (t("tags.edit_tag"), t("common.save")),
        };
        let problem = self.problem(cx);
        let ok = if problem.is_none() {
            widgets::primary_button("tag_ok", action, p).on_click(cx.listener(|this, _, _, cx| this.done(cx)))
        } else {
            controls::disabled_button("tag_ok", action, p)
        };
        let cancel = widgets::button("tag_cancel", t("common.cancel"), p)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(TagEditEvent::Cancel)));
        // An empty field says nothing yet: the reason shows once something was typed.
        let shown = problem.filter(|_| !self.name(cx).is_empty());
        let label = |text: &'static str| div().mt(px(12.0)).mb(px(4.0)).child(t(text));
        modal::dialog_frame(m::CONFIRM_WIDTH, p)
            .id("tag_edit")
            .on_key_down(cx.listener(|_, e: &KeyDownEvent, _, cx| {
                if Key::of(&e.keystroke) == Some(Key::Escape) {
                    cx.stop_propagation();
                    cx.emit(TagEditEvent::Cancel);
                }
            }))
            .child(controls::heading(title, m::FONT_HEADING))
            .child(label("common.name"))
            .child(widgets::text_field(&self.input, p, window, cx))
            .children(
                shown.map(|id| {
                    div().mt(px(6.0)).text_size(px(m::FONT_SMALL)).text_color(Tone::Error.color(p)).child(t(id))
                }),
            )
            .child(label("tabs.color"))
            .child(self.swatches(p, cx))
            .child(modal::button_row([ok.into_any_element(), cancel.into_any_element()]))
    }
}
