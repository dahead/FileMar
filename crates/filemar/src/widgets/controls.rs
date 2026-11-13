//! Small shared controls in the Fluent 2 look: toggle switch, radio button and radio group, group box (card),
//! page list entry, link, small icon button, color swatch, progress bar, busy indicator, label column and help
//! text. Stateless functions: the caller adds `on_click` and keeps the value.

use super::focus::{Control, Kind, control};
use crate::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Rgba,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
    relative,
};
use std::rc::Rc;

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

/// A toggle switch with its label in front (Fluent 2: a setting that takes effect at once); the caller adds
/// `on_click`. A Tab stop that Space toggles.
pub fn switch(id: impl Into<ElementId>, on: bool, label: impl Into<SharedString>, p: &Palette) -> Control {
    let track = div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(40.0))
        .h(px(20.0))
        .px(px(3.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(if on { p.accent } else { mix(p.divider, p.text, 0.45) })
        .when(on, |d| d.bg(p.accent).justify_end())
        .child(div().size(px(12.0)).rounded(px(6.0)).bg(if on { on_accent(p) } else { mix(p.layer, p.text, 0.6) }));
    let id = id.into();
    let inner = div()
        .id(id.clone())
        .flex()
        .items_center()
        .gap(px(8.0))
        .min_h(px(m::CONTROL_HEIGHT))
        .child(label.into())
        .child(track);
    control(id, inner, Kind::Toggle, p)
}

/// A radio button with its label; the caller adds `on_click`. A Tab stop that Space chooses.
pub fn radio(id: impl Into<ElementId>, selected: bool, label: impl Into<SharedString>, p: &Palette) -> Control {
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
    let id = id.into();
    let inner = div()
        .id(id.clone())
        .flex()
        .items_center()
        .gap(px(8.0))
        .min_h(px(m::CONTROL_HEIGHT))
        .child(ring)
        .child(label.into());
    control(id, inner, Kind::Toggle, p)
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

/// A row of selectable chips: the chosen one is filled.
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
        let chip_id = ElementId::from(SharedString::from(format!("{id}-{i}")));
        let chip = div()
            .id(chip_id.clone())
            .flex()
            .items_center()
            .h(px(m::CONTROL_HEIGHT - 4.0))
            .px(px(10.0))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .border_1()
            .border_color(if selected { p.accent } else { mix(p.divider, p.text, 0.12) })
            .when(selected, |d| d.bg(mix(p.content, p.accent, 0.18)).font_weight(FontWeight::MEDIUM))
            .when(!selected, |d| d.hover(|s| s.bg(mix(p.layer, p.text, 0.06))))
            .child(label.to_owned());
        row = row.child(control(chip_id, chip, Kind::Toggle, p).on_click(move |_, window, cx| on_pick(v, window, cx)));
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
pub fn nav_item(id: impl Into<ElementId>, label: impl Into<SharedString>, selected: bool, p: &Palette) -> Control {
    let id = id.into();
    let inner = div()
        .id(id.clone())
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
        .child(label.into());
    control(id, inner, Kind::Button, p)
}

/// A text link (Undo, breadcrumb parts).
pub fn link(id: impl Into<ElementId>, label: impl Into<SharedString>, p: &Palette) -> Control {
    let id = id.into();
    let inner = div().id(id.clone()).text_color(p.accent).cursor_pointer().hover(|s| s.underline()).child(label.into());
    control(id, inner, Kind::Button, p)
}

/// A small flat button with a glyph or short text (↑, ↓, ✕, ↺); the caller adds `on_click` and a tooltip.
pub fn small_button(id: impl Into<ElementId>, label: impl Into<SharedString>, enabled: bool, p: &Palette) -> Control {
    let id = id.into();
    let inner = div()
        .id(id.clone())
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
        .child(label.into());
    let button = control(id, inner, Kind::Button, p);
    if enabled { button } else { button.passive() }
}

/// A round color swatch (group colors); `selected` draws a ring around it.
pub fn swatch(id: impl Into<ElementId>, color: Rgba, size: f32, selected: bool, p: &Palette) -> Control {
    let ring = size + 8.0;
    let id = id.into();
    let inner = div()
        .id(id.clone())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(ring))
        .rounded(px(ring / 2.0))
        .border_2()
        .border_color(if selected { p.text } else { gpui::transparent_black().into() })
        .hover(|s| s.border_color(p.text_tertiary))
        .child(div().size(px(size)).rounded(px(size / 2.0)).bg(color));
    control(id, inner, Kind::Toggle, p)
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
pub fn busy_indicator(width: f32, p: &Palette) -> AnyElement {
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
        .child(crate::anim::looping(
            div().absolute().top_0().h_full().w(px(segment)).rounded(px(2.0)).bg(accent),
            m::BUSY_PERIOD,
            move |d, t| d.left(px(-segment + (width + segment) * t)),
        ))
        .into_any_element()
}

/// A left-aligned label in a column of fixed width; a label that does not fit ends in "…" and shows itself in full
/// as a tooltip.
pub fn label_column(text: impl Into<SharedString>, width: f32) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(SharedString::from(format!("label:{text}")))
        .flex_none()
        .w(px(width))
        .pr(px(8.0))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .tooltip(super::Tooltip::if_truncated(text.clone(), width - 8.0, m::FONT_BODY))
        .child(text)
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
pub fn disabled_button(id: impl Into<ElementId>, label: impl Into<SharedString>, p: &Palette) -> Control {
    let id = id.into();
    let inner = super::button_base(id.clone(), label, p).bg(mix(p.layer, p.text, 0.02)).text_color(p.text_tertiary);
    control(id, inner, Kind::Button, p).passive()
}
