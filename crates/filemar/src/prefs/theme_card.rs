//! A small picture of a theme for the Appearance page: title bar, sidebar, list with an accent selection; "System"
//! is half light, half dark. The caller adds `on_click`.

use filemar_core::settings::Theme;
use filemar_ui_base::theme::look::{ItemForm, ItemStanding};
use filemar_ui_base::theme::{self, Palette, metrics as m, mix};
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, Rgba, Stateful, Styled as _, div, prelude::FluentBuilder as _, px,
};

fn faded(c: Rgba, a: f32) -> Rgba {
    Rgba { a, ..c }
}

/// The preview of `pal` in the chosen look, a card wide, shifted `-offset` (so two halves can show one card).
fn preview(pal: &Palette, offset: f32) -> Div {
    /// The corners of the lines of text, at most as round as the look's controls.
    const LINE_RADIUS: f32 = 2.0;
    let (w, h) = (m::THEME_CARD_WIDTH, m::THEME_CARD_HEIGHT);
    let radius = px(LINE_RADIUS.min(pal.control_radius()));
    let chosen = pal.item(ItemForm::Row, ItemStanding { chosen: true, ..ItemStanding::default() });
    let mut list = div().absolute().left(px(34.0)).top(px(14.0)).w(px(w - 34.0)).h(px(h - 14.0)).bg(pal.content);
    for (i, width) in [52.0, 70.0, 44.0].into_iter().enumerate() {
        let y = 10.0 + i as f32 * 14.0;
        if i == 1 {
            list = list.child(
                div()
                    .absolute()
                    .left(px(4.0))
                    .top(px(y - 3.0))
                    .w(px(width + 8.0))
                    .h(px(14.0))
                    .rounded(radius)
                    .bg(chosen.under),
            );
        }
        list = list.child(
            div()
                .absolute()
                .left(px(8.0))
                .top(px(y))
                .w(px(width))
                .h(px(8.0))
                .rounded(radius)
                .bg(faded(if i == 1 { chosen.quiet_ink } else { pal.text_secondary }, 0.7)),
        );
    }
    div()
        .absolute()
        .top_0()
        .left(px(-offset))
        .w(px(w))
        .h(px(h))
        .bg(pal.window)
        .child(div().absolute().left_0().top(px(14.0)).w_full().h(px(h - 14.0)).bg(pal.layer))
        .child(list)
        .child(div().absolute().left(px(7.0)).top(px(4.0)).size(px(6.0)).rounded(px(3.0)).bg(pal.accent))
}

pub(super) fn theme_card(th: Theme, name: &str, selected: bool, p: &Palette, cx: &gpui::App) -> Stateful<Div> {
    let (w, h) = (m::THEME_CARD_WIDTH, m::THEME_CARD_HEIGHT);
    let picture = div().relative().w(px(w)).h(px(h)).rounded(px(p.control_radius())).overflow_hidden();
    let shown = |colors| theme::in_look(colors, theme::Standing::Front, cx);
    let picture = match theme::palettes::of(th, cx) {
        Some(pal) => picture.child(preview(shown(pal), 0.0)),
        None => picture
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(w / 2.0))
                    .h_full()
                    .overflow_hidden()
                    .child(preview(shown(theme::palettes::light(cx)), 0.0)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(w / 2.0))
                    .top_0()
                    .w(px(w / 2.0))
                    .h_full()
                    .overflow_hidden()
                    .child(preview(shown(theme::palettes::dark(cx)), w / 2.0)),
            ),
    };
    let border = if selected { p.accent } else { p.divider };
    div()
        .id(gpui::SharedString::from(format!("theme-{th:?}")))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(m::SETTINGS_SPACE_S))
        .child(
            div()
                .rounded(px(p.control_radius() + 2.0))
                .border_2()
                .border_color(if selected { border } else { gpui::transparent_black().into() })
                .child(
                    div()
                        .rounded(px(p.control_radius()))
                        .border_1()
                        .border_color(border)
                        .when(!selected, |d| d.hover(|s| s.border_color(mix(p.divider, p.text, 0.4))))
                        .child(picture),
                ),
        )
        .child(
            div()
                .w(px(w + 4.0))
                .text_center()
                .text_size(px(m::FONT_SMALL))
                .text_color(if selected { p.text } else { p.text_secondary })
                .child(name.to_owned()),
        )
}
