//! Choosing any color: maynard's color dialog (`gpui_color_dialog`) over the dialog that asks for the color. The
//! window holds one dialog at a time, so the asking dialog keeps the color dialog ([`ColorPick`]) and draws it over
//! itself and the dimmed window ([`ColorPick::overlay`]); where no dialog asks (the folder colors), the window shows
//! the color dialog as its dialog ([`dialog`]). The color dialog gets its colors from the theme, its
//! texts from the translations, and the keyboard while it is open; closing it gives the keyboard back to where it
//! was. filemar's [`Rgb`] and the dialog's [`Rgb8`] meet only here; [`custom_swatch`] is the swatch that opens it.

use super::{Control, Tooltip, controls, modal};
use crate::glyphs::{Glyph, glyph};
use filemar_core::folder_colors::{PaletteColor, Rgb};
use filemar_i18n::t;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, Window, anchored, deferred, div,
    point, px,
};
use gpui_color_dialog::{ColorDialog, ColorDialogEvent, ColorDialogTexts, ColorDialogTheme, Rgb8};

/// An open color dialog, held by the dialog that asked for the color.
pub(crate) struct ColorPick {
    dialog: Entity<ColorDialog>,
    _answer: Subscription,
}

impl ColorPick {
    /// Opens the color dialog at `current` and gives it the keyboard. `answer` gets the chosen color (`None`:
    /// cancelled); the owner drops the pick there, and the keyboard goes back to where it was before.
    pub(crate) fn open<V: 'static>(
        current: Rgb,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<V>,
        answer: impl Fn(&mut V, Option<Rgb>, &mut Window, &mut Context<V>) + 'static,
    ) -> Self {
        let dialog = dialog(current, p, cx);
        let back = window.focused(cx);
        let sub = cx.subscribe_in(&dialog, window, move |owner, _, e: &ColorDialogEvent, window, cx| {
            let chosen = match e {
                ColorDialogEvent::Chosen(color) => Some(from_dialog(*color)),
                ColorDialogEvent::Cancelled => None,
            };
            answer(owner, chosen, window, cx);
            if let Some(back) = &back {
                window.focus(back, cx);
            }
            cx.notify();
        });
        window.focus(&dialog.focus_handle(cx), cx);
        Self { dialog, _answer: sub }
    }

    /// The color dialog centered over the whole window, which it dims; it takes every click, so nothing behind it
    /// reacts (also not the asking dialog's own backdrop).
    pub(crate) fn overlay(&self, p: &Palette, window: &Window, cx: &mut gpui::App) -> impl IntoElement + use<> {
        self.dialog.update(cx, |dialog, cx| dialog.set_theme(theme(p), cx));
        deferred(
            anchored().position(point(px(0.0), px(0.0))).child(
                div()
                    .id("color-pick-backdrop")
                    .w(window.viewport_size().width)
                    .h(window.viewport_size().height)
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(modal::backdrop(p))
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(self.dialog.clone()),
            ),
        )
        .with_priority(modal::DIALOG_PRIORITY + 1)
    }
}

/// The swatch after the palette's: the color itself (ringed) when `selected` is none of the palette's colors, else a
/// plus; its tooltip says that it opens the color dialog.
pub(crate) fn custom_swatch(id: &str, selected: Rgb, size: f32, p: &Palette) -> Control {
    let id = gpui::SharedString::from(format!("{id}-custom"));
    let custom = !PaletteColor::ALL.iter().any(|c| c.rgb() == selected);
    let swatch = if custom {
        controls::swatch(id, selected.to_rgba(), size, true, p)
    } else {
        let ring = size + 8.0;
        let inner = div()
            .id(id.clone())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(ring))
            .rounded(px(ring / 2.0))
            .border_2()
            .border_color(gpui::transparent_black())
            .hover(|s| s.border_color(p.text_tertiary))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(size))
                    .rounded(px(size / 2.0))
                    .border_1()
                    .border_color(mix(p.divider, p.text, 0.3))
                    .child(glyph(Glyph::Plus, size * 0.7, p.text_secondary)),
            );
        super::focus::control(id.into(), inner, super::Kind::Toggle, p)
    };
    swatch.tooltip(Tooltip::text(t("color.custom_color")))
}

/// A color dialog starting at `current`, in the theme's colors and with the translated texts; for a host that shows
/// it on its own (the window's dialog for the folder colors).
pub(crate) fn dialog(current: Rgb, p: &Palette, cx: &mut gpui::App) -> Entity<ColorDialog> {
    cx.new(|cx| ColorDialog::new(to_dialog(current), theme(p), texts(), cx))
}

fn to_dialog(color: Rgb) -> Rgb8 {
    Rgb8::new(color.0, color.1, color.2)
}

pub(crate) fn from_dialog(color: Rgb8) -> Rgb {
    Rgb(color.r, color.g, color.b)
}

/// The dialog's colors and sizes from the palette and the metrics.
fn theme(p: &Palette) -> ColorDialogTheme {
    ColorDialogTheme {
        surface: p.popup,
        panel: mix(p.popup, p.content, 0.5),
        field: p.content,
        button: mix(p.popup, p.text, 0.08),
        hover: mix(p.popup, p.text, 0.14),
        text: p.text,
        text_secondary: p.text_secondary,
        border: mix(p.divider, p.text, 0.2),
        accent: p.accent,
        on_accent: p.on_accent(),
        font_size: px(m::FONT_BODY),
        title_size: px(m::FONT_HEADING),
        radius: px(f32::from(m::RADIUS_CONTROL)),
    }
}

fn texts() -> ColorDialogTexts {
    ColorDialogTexts {
        title: t("color.title").into(),
        standard: t("color.standard").into(),
        custom: t("color.custom").into(),
        colors: t("color.colors").into(),
        hue: t("color.hue").into(),
        saturation: t("color.saturation").into(),
        lightness: t("color.lightness").into(),
        red: t("color.red").into(),
        green: t("color.green").into(),
        blue: t("color.blue").into(),
        ok: t("color.ok").into(),
        cancel: t("common.cancel").into(),
        pick: t("color.pick").into(),
        new: t("color.new").into(),
        current: t("color.current").into(),
    }
}
