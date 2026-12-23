//! The question whether the user still works, in a dialog over whatever the screen shows, also while the computer is off.

use super::LIGHT;
use super::look::Colors;
use crate::clockwork;
use crate::editor::parts::button_over;
use filemar_i18n::{t, tr_mark};
use filemar_ui_base::color::{hex, hex_alpha};
use gpui::{
    AnyElement, App, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement as _, Rgba, Styled as _, div,
    px,
};

/// The dialog, while the timer asks.
pub(super) fn element(colors: &Colors, cx: &App) -> Option<AnyElement> {
    /// What is behind the dialog is darkened.
    const VEIL: Rgba = hex_alpha(0x000000, 0.55);
    const YES: Rgba = hex(0x2F6FB5);
    const YES_HOVER: Rgba = hex(0x3A7FCB);
    if !clockwork::timer(cx).asks() {
        return None;
    }
    let answer = |id: &'static str, text: &'static str, (ground, hover): (Rgba, Rgba), act: fn(&mut App)| {
        button_over(id, hover, move |_, _, cx| {
            // The click is not one that leads closer.
            cx.stop_propagation();
            act(cx);
        })
        .flex_1()
        .h(px(44.0))
        .bg(ground)
        .child(t(text))
    };
    let yes = answer("works-on", tr_mark!("office.still_working_yes"), (YES, YES_HOVER), clockwork::work_on);
    let no = answer(
        "stopped",
        tr_mark!("office.still_working_no"),
        (colors.plain_button, colors.plain_button_hover),
        clockwork::stop_working,
    );
    let dialog = div()
        .w(px(420.0))
        .p(px(24.0))
        .flex()
        .flex_col()
        .gap(px(22.0))
        .rounded(px(8.0))
        .bg(colors.page)
        .text_color(colors.inks.ink)
        .text_size(px(18.0))
        .child(div().text_size(px(26.0)).font_weight(FontWeight::SEMIBOLD).child(t("office.still_working")))
        .child(div().flex().gap(px(12.0)).child(no).child(yes.text_color(LIGHT)));
    let veil = div().absolute().inset_0().occlude().flex().items_center().justify_center().bg(VEIL).child(dialog);
    Some(veil.into_any_element())
}
