//! Small shared controls in the Fluent 2 look: toggle switch, radio button and radio group, group box (card),
//! page list entry, link, small icon button, color swatch, progress bar, busy indicator, label column and help
//! text. Stateless functions: the caller adds `on_click` and keeps the value.

use crate::theme::{Palette, metrics as m, mix};
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Rgba, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px, relative,
};
use std::rc::Rc;
use std::time::Duration;

/// A folder/group color of `filemar_core::folder_colors` as a GPUI color.
pub fn rgb(c: filemar_core::folder_colors::Rgb) -> Rgba {
    crate::theme::palettes::c((u32::from(c.0) << 16) | (u32::from(c.1) << 8) | u32::from(c.2))
}

/// Text color on an accent fill.
pub fn on_accent(p: &Palette) -> Rgba {
    if p.dark { gpui::black().into() } else { gpui::white().into() }
}

/// Error text (red that reads on light and dark backgrounds).
pub fn error_color(p: &Palette) -> Rgba {
    if p.dark { crate::theme::palettes::c(0xFF99A4) } else { crate::theme::palettes::c(0xC42B1C) }
}

/// Warning text.
pub fn warn_color(p: &Palette) -> Rgba {
    if p.dark { crate::theme::palettes::c(0xFCE100) } else { crate::theme::palettes::c(0x9D5D00) }
}

/// Success text ("the hashes match", valid signature).
pub fn good_color(_: &Palette) -> Rgba {
    crate::theme::palettes::c(0x3CA05A)
}

/// A Fluent toggle switch with its label on the right; the caller adds `on_click`.
pub fn toggle_switch(id: impl Into<ElementId>, on: bool, label: impl Into<SharedString>, p: &Palette) -> Stateful<Div> {
    let track = div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(40.0))
        .h(px(20.0))
        .px(px(3.0))
        .rounded(px(10.0))
        .border_1()
        .when(on, |d| d.bg(p.accent).border_color(p.accent).justify_end())
        .when(!on, |d| d.border_color(mix(p.divider, p.text, 0.5)))
        .child(div().size(px(12.0)).rounded(px(6.0)).bg(if on { on_accent(p) } else { p.text_secondary }));
    div().id(id).flex().items_center().gap(px(10.0)).min_h(px(m::CONTROL_HEIGHT)).child(track).child(label.into())
}

/// A radio button with its label; the caller adds `on_click`.
pub fn radio(id: impl Into<ElementId>, selected: bool, label: impl Into<SharedString>, p: &Palette) -> Stateful<Div> {
    let ring = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(18.0))
        .rounded(px(9.0))
        .border_1()
        .border_color(if selected { p.accent } else { mix(p.divider, p.text, 0.35) })
        .when(selected, |d| d.bg(p.accent).child(div().size(px(8.0)).rounded(px(4.0)).bg(on_accent(p))));
    div().id(id).flex().items_center().gap(px(8.0)).min_h(px(m::CONTROL_HEIGHT)).child(ring).child(label.into())
}

/// A row of radio buttons for `options`; `on_pick` gets the chosen value.
pub fn radio_group<T: Copy + PartialEq + 'static>(
    id: &str,
    value: T,
    options: &[(T, &str)],
    p: &Palette,
    on_pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Div {
    let on_pick = Rc::new(on_pick);
    let mut row = div().flex().flex_wrap().items_center().gap_x(px(16.0));
    for (i, &(v, label)) in options.iter().enumerate() {
        let on_pick = on_pick.clone();
        let id = SharedString::from(format!("{id}-{i}"));
        row =
            row.child(radio(id, v == value, label.to_owned(), p).on_click(move |_, window, cx| on_pick(v, window, cx)));
    }
    row
}

/// Selectable chips (egui's `selectable_value` row): the chosen one is filled.
pub fn chip_group<T: Copy + PartialEq + 'static>(
    id: &str,
    value: T,
    options: &[(T, &str)],
    p: &Palette,
    on_pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Div {
    let on_pick = Rc::new(on_pick);
    let mut row = div().flex().flex_wrap().items_center().gap(px(4.0));
    for (i, &(v, label)) in options.iter().enumerate() {
        let on_pick = on_pick.clone();
        let selected = v == value;
        row = row.child(
            div()
                .id(SharedString::from(format!("{id}-{i}")))
                .flex()
                .items_center()
                .h(px(m::CONTROL_HEIGHT - 4.0))
                .px(px(10.0))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .border_1()
                .border_color(if selected { p.accent } else { mix(p.divider, p.text, 0.12) })
                .when(selected, |d| d.bg(mix(p.content, p.accent, 0.18)).font_weight(FontWeight::MEDIUM))
                .when(!selected, |d| d.hover(|s| s.bg(mix(p.layer, p.text, 0.06))))
                .child(label.to_owned())
                .on_click(move |_, window, cx| on_pick(v, window, cx)),
        );
    }
    row
}

/// A group box: a card (Windows 11 settings) around related controls.
pub fn group_box(p: &Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .p(px(m::SETTINGS_CARD_PAD))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .bg(p.content)
        .border_1()
        .border_color(p.divider)
}

/// An entry of a page list (Fluent navigation view): a short accent pill marks the selected page.
pub fn nav_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    p: &Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .h(px(m::MENU_ITEM_HEIGHT + 4.0))
        .pl(px(12.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .text_color(if selected { p.text } else { p.text_secondary })
        .when(selected, |d| {
            d.bg(mix(p.layer, p.text, 0.07))
                .child(div().absolute().left(px(0.0)).top(px(8.0)).w(px(3.0)).h(px(16.0)).rounded(px(2.0)).bg(p.accent))
        })
        .when(!selected, |d| d.hover(|s| s.bg(mix(p.layer, p.text, 0.04))))
        .active(|s| s.bg(mix(p.layer, p.text, 0.02)))
        .child(label.into())
}

/// A text link (Undo, breadcrumb parts).
pub fn link(id: impl Into<ElementId>, label: impl Into<SharedString>, p: &Palette) -> Stateful<Div> {
    div().id(id).text_color(p.accent).cursor_pointer().hover(|s| s.underline()).child(label.into())
}

/// A small flat button with a glyph or short text (↑, ↓, ✕, ↺); the caller adds `on_click` and a tooltip.
pub fn small_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    p: &Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(24.0))
        .min_w(px(24.0))
        .px(px(6.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .text_size(px(m::FONT_SMALL))
        .when(enabled, |d| d.hover(|s| s.bg(mix(p.layer, p.text, 0.08))).active(|s| s.bg(mix(p.layer, p.text, 0.04))))
        .when(!enabled, |d| d.text_color(p.text_tertiary))
        .child(label.into())
}

/// A round color swatch (group colors); `selected` draws a ring around it.
pub fn swatch(id: impl Into<ElementId>, color: Rgba, size: f32, selected: bool, p: &Palette) -> Stateful<Div> {
    let ring = size + 8.0;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(ring))
        .rounded(px(ring / 2.0))
        .border_2()
        .border_color(if selected { p.text } else { gpui::transparent_black().into() })
        .hover(|s| s.border_color(p.text_tertiary))
        .child(div().size(px(size)).rounded(px(size / 2.0)).bg(color))
}

/// A determinate progress bar (`fraction` 0…1).
pub fn progress_bar(fraction: f32, width: f32, p: &Palette) -> Div {
    div()
        .flex_none()
        .w(px(width))
        .h(px(4.0))
        .rounded(px(2.0))
        .bg(mix(p.layer, p.text, 0.15))
        .child(div().h_full().rounded(px(2.0)).bg(p.accent).w(relative(fraction.clamp(0.0, 1.0))))
}

/// A calm indeterminate indicator (work of unknown length): a short segment sliding along a track. It only asks
/// for frames while it is shown.
pub fn busy_indicator(id: impl Into<ElementId>, width: f32, p: &Palette) -> AnyElement {
    let accent = p.accent;
    let segment = width * 0.3;
    div()
        .flex_none()
        .relative()
        .w(px(width))
        .h(px(4.0))
        .rounded(px(2.0))
        .overflow_hidden()
        .bg(mix(p.layer, p.text, 0.15))
        .child(div().absolute().top_0().h_full().w(px(segment)).rounded(px(2.0)).bg(accent).with_animation(
            id,
            Animation::new(Duration::from_millis(1200)).repeat(),
            move |d, t| d.left(px(-segment + (width + segment) * t)),
        ))
        .into_any_element()
}

/// A left-aligned label in a column of fixed width; a label that does not fit ends in "…".
pub fn label_column(text: impl Into<SharedString>, width: f32) -> Div {
    div().flex_none().w(px(width)).pr(px(8.0)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(text.into())
}

/// Secondary text below a setting or field (wraps).
pub fn help_text(text: impl Into<SharedString>, p: &Palette) -> Div {
    div().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(text.into())
}

/// A dialog or page heading.
pub fn heading(text: impl Into<SharedString>, size: f32) -> Div {
    div()
        .text_size(px(size))
        .font_weight(FontWeight::SEMIBOLD)
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(text.into())
}

/// A horizontal divider line.
pub fn separator(p: &Palette) -> Div {
    div().h(px(1.0)).w_full().my(px(6.0)).bg(p.divider)
}

/// A push button that cannot be used now: no hover or press feedback, dimmed text. Give it a tooltip with the
/// reason where one helps (Fluent: disable only together with the reason).
pub fn disabled_button(id: impl Into<ElementId>, label: impl Into<SharedString>, p: &Palette) -> Stateful<Div> {
    super::button_base(id, label, p).bg(mix(p.layer, p.text, 0.02)).text_color(p.text_tertiary)
}
