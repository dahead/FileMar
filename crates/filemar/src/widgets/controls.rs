//! Small shared controls in the Fluent 2 look: toggle switch, radio button and radio group, group box (card),
//! page list entry, link, small icon button, icon toggles and rows of them, color swatch and the palette's row of
//! them, progress bar, busy indicator, label column and help text. Stateless functions: the caller adds `on_click`
//! and keeps the value.

use super::CheckState;
use super::focus::{Control, Kind, control};
use filemar_core::folder_colors::{PaletteColor, Rgb};
use filemar_i18n::{Choice, t};
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::theme::look::{Dress as _, DressControl as _, Part, State, SwitchForm};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Rgba, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px, relative,
};
use std::rc::Rc;
use std::sync::Arc;

/// How strong a check box that cannot be used now is drawn.
const DIMMED: f32 = 0.45;

/// A radio button with its label; the caller adds `on_click`. A Tab stop that Space chooses.
pub(crate) fn radio(id: impl Into<ElementId>, selected: bool, label: impl Into<SharedString>, p: &Palette) -> Control {
    let skin = p.surface(Part::RadioRing, State::toggle(selected, true));
    let dot = skin.mark_or(p.text);
    let (side, point) = (p.look.sizes().check, p.look.sizes().radio_dot);
    let ring = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(side))
        .border_1()
        .dress(&skin)
        .rounded(px(side / 2.0))
        .when(selected, |d| d.child(div().size(px(point)).rounded(px(point / 2.0)).bg(dot)));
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

/// The element id of value `v` in the group `group`: from the value's message id, the same in every language.
fn choice_id<T: Choice>(group: &ElementId, v: T) -> ElementId {
    ElementId::NamedChild(Arc::new(group.clone()), SharedString::new_static(v.label()))
}

/// A row of radio buttons, one for every value of `T`, with `value` chosen; `on_pick` gets the chosen value.
pub(crate) fn radio_group<T: Choice>(
    id: impl Into<ElementId>,
    value: T,
    p: &Palette,
    on_pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Div {
    let (group, on_pick) = (id.into(), Rc::new(on_pick));
    let mut row = div().flex().flex_wrap().items_center().gap_x(px(16.0));
    for &v in T::ALL {
        let on_pick = on_pick.clone();
        let radio = radio(choice_id(&group, v), v == value, t(v.label()), p);
        row = row.child(radio.on_click(move |_, window, cx| on_pick(v, window, cx)));
    }
    row
}

/// A square toggle showing an icon drawn by `face` in the color it gets (accent while on); the caller adds a
/// tooltip that names it and `on_click`. A Tab stop that Space toggles.
pub(crate) fn icon_toggle(
    id: impl Into<ElementId>,
    on: bool,
    face: impl FnOnce(Rgba) -> AnyElement,
    p: &Palette,
) -> Control {
    let id = id.into();
    let state = State::toggle(on, true);
    let inner = div()
        .id(id.clone())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(m::CONTROL_HEIGHT - 4.0))
        .rounded(px(p.control_radius()))
        .border_1()
        .dress_as(Part::IconButton, state, p)
        .child(face(p.surface(Part::IconButton, state).mark_or(p.text_secondary)));
    control(id, inner, Kind::Toggle, p)
}

/// A button showing only an icon, as large as an [`icon_toggle`] and framed like one that is off; the caller adds a
/// tooltip naming what it does and `on_click`.
pub(crate) fn icon_button(id: impl Into<ElementId>, face: impl FnOnce(Rgba) -> AnyElement, p: &Palette) -> Control {
    let id = id.into();
    let inner = div()
        .id(id.clone())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(m::CONTROL_HEIGHT - 4.0))
        .rounded(px(p.control_radius()))
        .border_1()
        .dress_as(Part::IconButton, State::Rest, p)
        .child(face(p.surface(Part::IconButton, State::Rest).mark_or(p.text_secondary)));
    control(id, inner, Kind::Button, p)
}

/// One [`icon_toggle`] for every value of `T` side by side, the chosen one on; each names its value in a tooltip.
pub(crate) fn icon_choices<T: Choice>(
    id: impl Into<ElementId>,
    value: T,
    p: &Palette,
    face: impl Fn(T, Rgba) -> AnyElement,
    on_pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Div {
    let (group, on_pick) = (id.into(), Rc::new(on_pick));
    let mut row = div().flex().flex_none().items_center().gap(px(2.0));
    for &v in T::ALL {
        let on_pick = on_pick.clone();
        let toggle = icon_toggle(choice_id(&group, v), v == value, |color| face(v, color), p)
            .tooltip(super::Tooltip::text(t(v.label())))
            .on_click(move |_, window, cx| on_pick(v, window, cx));
        row = row.child(toggle);
    }
    row
}

/// A group box: a card (Windows 11 settings) around related setting rows; the rows bring their own padding.
pub(crate) fn group_box(p: &Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(p.control_radius()))
        .border(px(p.look.sizes().group.border))
        .dress(&p.surface(Part::Group, State::Rest))
}

/// A toggle switch, with "On" / "Off" left of it where the look words it; the caller adds `on_click`. A Tab stop that Space toggles.
/// `enabled: false` dims it and takes no clicks.
pub(crate) fn switch(id: impl Into<ElementId>, on: bool, enabled: bool, p: &Palette) -> Control {
    let id = id.into();
    let (track, size, worded) = match p.look.sizes().switch {
        SwitchForm::Track { track, knob, worded } => (track, knob, worded),
        SwitchForm::CheckBox => return check_switch(id, on, enabled, p),
    };
    let knob_inset = (track.y - size.y) / 2.0;
    let state = if enabled { State::toggle(on, true) } else { State::Disabled };
    let knob = div()
        .absolute()
        .top(px(knob_inset))
        .w(px(size.x))
        .h(px(size.y))
        .rounded(px(size.y / 2.0))
        .dress(&p.surface(Part::SwitchKnob, state))
        .when(on, |d| d.right(px(knob_inset)))
        .when(!on, |d| d.left(px(knob_inset)));
    // The knob lies beside the track, not in it: a track draws its border over what it holds.
    let switch = div()
        .relative()
        .flex_none()
        .w(px(track.x))
        .h(px(track.y))
        .child(div().size_full().rounded(px(track.y / 2.0)).border_1().dress(&p.surface(Part::Switch, state)))
        .child(knob);
    let state = if on { filemar_i18n::t("common.on") } else { filemar_i18n::t("common.off") };
    let inner = div()
        .id(id.clone())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S))
        .min_h(px(m::CONTROL_HEIGHT))
        .text_color(if enabled { p.text } else { p.text_tertiary })
        .children(worded.then_some(state))
        .child(switch);
    let control = control(id, inner, Kind::Toggle, p);
    if enabled { control } else { control.passive() }
}

/// [`switch`] as a check box, which says its state itself.
fn check_switch(id: ElementId, on: bool, enabled: bool, p: &Palette) -> Control {
    let mark = if on { CheckState::On } else { CheckState::Off };
    let inner = div()
        .id(id.clone())
        .flex()
        .flex_none()
        .items_center()
        .min_h(px(m::CONTROL_HEIGHT))
        .when(!enabled, |d| d.opacity(DIMMED))
        .child(super::check_box(mark, p));
    let control = control(id, inner, Kind::Toggle, p);
    if enabled { control } else { control.passive() }
}

/// An entry of a page list (Fluent navigation view): an icon, the label, a short accent pill on the selected page and
/// `badge` at the right end.
pub(crate) fn nav_item(
    id: impl Into<ElementId>,
    icon: impl IntoElement,
    label: impl Into<SharedString>,
    badge: Option<SharedString>,
    selected: bool,
    p: &Palette,
) -> Control {
    const HEIGHT: f32 = m::MENU_ITEM_HEIGHT + 8.0;
    let id = id.into();
    let inner = div()
        .id(id.clone())
        .relative()
        .flex()
        .items_center()
        .gap(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S))
        .h(px(HEIGHT))
        .pl(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S))
        .rounded(px(p.control_radius()))
        .dress_as(Part::PageEntry, State::toggle(selected, true), p)
        .when(selected, |d| {
            let bar = p.surface(Part::PageEntry, State::Chosen).mark_or(p.accent);
            let form = p.look.sizes().place_mark;
            d.child(
                div()
                    .absolute()
                    .left_0()
                    .top(px((HEIGHT - form.page_height) / 2.0))
                    .w(px(form.width))
                    .h(px(form.page_height))
                    .rounded(px(form.radius))
                    .bg(bar),
            )
        })
        .child(icon)
        .child(div().flex_1().min_w_0().child(label.into()))
        // A count at the right end (the settings' search: matches on the page).
        .children(badge.map(|b| {
            div()
                .pr(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S))
                .text_size(px(m::FONT_SMALL))
                .text_color(p.accent)
                .child(b)
        }));
    control(id, inner, Kind::Button, p)
}

/// A text link (Undo, breadcrumb parts).
pub(crate) fn link(id: impl Into<ElementId>, label: impl Into<SharedString>, p: &Palette) -> Control {
    let id = id.into();
    let inner = div().id(id.clone()).text_color(p.accent).cursor_pointer().hover(|s| s.underline()).child(label.into());
    control(id, inner, Kind::Button, p)
}

/// A small flat button with a glyph or short text (↑, ↓, ✕, ↺); the caller adds `on_click` and a tooltip.
pub(crate) fn small_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    p: &Palette,
) -> Control {
    let id = id.into();
    let inner = div()
        .id(id.clone())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(p.look.sizes().small_button))
        .min_w(px(p.look.sizes().small_button))
        .px(px(6.0))
        .rounded(px(p.control_radius()))
        .text_size(px(m::FONT_SMALL))
        .when(enabled, |d| d.hover(|s| s.bg(mix(p.layer, p.text, 0.08))).active(|s| s.bg(mix(p.layer, p.text, 0.04))))
        .when(!enabled, |d| d.text_color(p.text_tertiary))
        .child(label.into());
    let button = control(id, inner, Kind::Button, p);
    if enabled { button } else { button.passive() }
}

/// A round color swatch (group colors); `selected` draws a ring around it.
pub(crate) fn swatch(id: impl Into<ElementId>, color: Rgba, size: f32, selected: bool, p: &Palette) -> Control {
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

/// The palette's colors as a row of swatches of `size` with their names as tooltips, `selected` ringed (`id`
/// names the row's elements); a click on a swatch runs what `pick` makes for its color.
pub(crate) fn palette_swatches<L>(id: &str, selected: Rgb, size: f32, p: &Palette, pick: impl Fn(Rgb) -> L) -> Div
where
    L: Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
{
    let mut row = div().flex().flex_wrap().items_center();
    for (i, color) in PaletteColor::ALL.into_iter().enumerate() {
        let rgb = color.rgb();
        row = row.child(
            swatch(SharedString::from(format!("{id}-c{i}")), rgb.to_rgba(), size, selected == rgb, p)
                .tooltip(super::Tooltip::text(filemar_i18n::t(color.message_id())))
                .on_click(pick(rgb)),
        );
    }
    row
}

/// A determinate progress bar (`fraction` 0…1).
pub(crate) fn progress_bar(fraction: f32, width: f32, p: &Palette) -> Div {
    let form = p.look.sizes().progress;
    div()
        .flex_none()
        .w(px(width))
        .h(px(form.height))
        .rounded(px(form.radius))
        .dress(&p.surface(Part::ProgressTrack, State::Rest))
        .child(
            div()
                .h_full()
                .rounded(px(form.radius))
                .dress(&p.surface(Part::ProgressDone, State::Rest))
                .w(relative(fraction.clamp(0.0, 1.0))),
        )
}

/// A calm indeterminate indicator (work of unknown length): a short segment sliding along a track. It only asks
/// for frames while it is shown.
pub(crate) fn busy_indicator(width: f32, p: &Palette) -> AnyElement {
    let segment = width * 0.3;
    let form = p.look.sizes().progress;
    div()
        .flex_none()
        .relative()
        .w(px(width))
        .h(px(form.height))
        .rounded(px(form.radius))
        .overflow_hidden()
        .dress(&p.surface(Part::ProgressTrack, State::Rest))
        .child(filemar_ui_base::anim::looping(
            div()
                .absolute()
                .top_0()
                .h_full()
                .w(px(segment))
                .rounded(px(form.radius))
                .dress(&p.surface(Part::ProgressDone, State::Rest)),
            m::BUSY_PERIOD,
            move |d, t| d.left(px(-segment + (width + segment) * t)),
        ))
        .into_any_element()
}

/// A left-aligned label in a column of fixed width; a label that does not fit ends in "…" and shows itself in full
/// as a tooltip.
pub(crate) fn label_column(text: impl Into<SharedString>, width: f32) -> Stateful<Div> {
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
pub(crate) fn help_text(text: impl Into<SharedString>, p: &Palette) -> Div {
    help_styled(text.into(), p)
}

/// [`help_text`] of a text that styles parts of itself (matches of a search marked).
pub(crate) fn help_styled(text: impl IntoElement, p: &Palette) -> Div {
    div().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(text)
}

/// A dialog or page heading.
pub(crate) fn heading(text: impl Into<SharedString>, size: f32, p: &Palette) -> Div {
    let titles = p.look.sizes().titles;
    div()
        .text_size(px(size + titles.growth))
        .font_weight(titles.weight)
        .line_height(relative(titles.line))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(text.into())
}

/// A horizontal divider line.
pub(crate) fn separator(p: &Palette) -> Div {
    div().h(px(1.0)).w_full().my(px(6.0)).dress(&p.surface(Part::Separator, State::Rest))
}

/// A push button that cannot be used now: no hover or press feedback, dimmed text. Give it a tooltip with the
/// reason where one helps (Fluent: disable only together with the reason).
pub(crate) fn disabled_button(id: impl Into<ElementId>, label: impl Into<SharedString>, p: &Palette) -> Control {
    let id = id.into();
    let inner = super::button_base(id.clone(), label, p).dress(&p.surface(Part::Button, State::Disabled));
    control(id, inner, Kind::Button, p).passive()
}
