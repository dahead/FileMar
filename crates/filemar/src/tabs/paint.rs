//! Elements of the tab bar: tabs (Firefox style: the active tab is a lighter rounded fill floating in the bar), group
//! chips with the continuous group line, and the bar's round buttons. Positions come from the layout
//! ([`super::bar_layout`]); the window adds the interaction.

use super::group::Group;
use super::{Half, Tab};
use crate::glyphs::{self, Glyph};
use filemar_core::folder_colors::Rgb;
use filemar_core::settings::Settings;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    Div, ElementId, InteractiveElement as _, IntoElement as _, ParentElement as _, Rgba, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};

pub(crate) struct TabLook {
    pub(crate) active: bool,
    pub(crate) hovered: bool,
    /// Dragged tabs hover over it and would be dropped onto it.
    pub(crate) drop_target: bool,
    /// Color of the tab's group.
    pub(crate) group: Option<Rgba>,
    /// Draw the separator at the right edge (between two inactive, unhovered tabs).
    pub(crate) separator: bool,
    /// Its folder is being read.
    pub(crate) loading: bool,
    /// The folder icon from the icon cache (`None`: not ready, the drawn folder glyph stands in).
    pub(crate) icon: Option<crate::icons::Icon>,
    /// A shell tab (prompt icon).
    pub(crate) shell: bool,
    /// A line icon instead of a folder icon: the jobs view, a compare result.
    pub(crate) glyph: Option<crate::ops::look::Icon>,
    /// [`Tab::title`].
    pub(crate) title: gpui::SharedString,
}

/// Folder color of a tab's folder (own or inherited).
pub(crate) fn folder_color(tab: &Tab, settings: &Settings) -> Option<Rgb> {
    if settings.list.folder_colors.is_empty() {
        return None;
    }
    settings.list.folder_colors.inherited(tab.path())
}

fn with_alpha(c: Rgba, a: f32) -> Rgba {
    Rgba { a: c.a * a, ..c }
}

/// The tab's background, icon and title in a `w`×`h` box; the close button is added by the caller as the last
/// child (it sits at the right end).
pub(crate) fn tab(tab: &Tab, look: &TabLook, w: f32, h: f32, p: &Palette, settings: &Settings) -> Div {
    let folder = folder_color(tab, settings).map(super::menu::rgb);
    // Inactive tabs are tinted in their group's color, else in their folder's color.
    let tint = match (look.group, folder) {
        (Some(group), _) => Some(with_alpha(group, m::TAB_GROUP_TINT)),
        (None, Some(c)) => Some(with_alpha(c, m::TAB_FOLDER_TINT)),
        (None, None) => None,
    };
    let inner = |fill: Rgba| {
        div()
            .absolute()
            .top(px(3.0))
            .bottom(px(3.0))
            .left(px(2.0))
            .right(px(2.0))
            .rounded(px(m::TAB_RADIUS as f32))
            .bg(fill)
    };
    let mut body = div().relative().flex_none().w(px(w)).h(px(h)).overflow_hidden();
    if look.drop_target {
        body = body.child(inner(mix(p.window, p.accent, 0.25)).border_1().border_color(p.accent));
    } else if look.active {
        // A lighter rounded fill with a thin edge, like Firefox; group membership shows by the chip and the line.
        body = body.child(inner(p.layer).border_1().border_color(p.divider).shadow_sm());
    } else if look.hovered {
        body = body.child(inner(mix(p.window, p.text, 0.07)));
    } else if let Some(tint) = tint {
        body = body.child(inner(tint));
    }
    if look.separator {
        body = body.child(div().absolute().right_0().top(px(h * 0.25)).bottom(px(h * 0.25)).w(px(1.0)).bg(p.divider));
    }
    let icon = if look.loading {
        glyphs::glyph(Glyph::Refresh, m::ICON_SMALL, p.text_secondary).into_any_element()
    } else if look.shell {
        prompt_icon(if look.active { p.text } else { p.text_secondary }).into_any_element()
    } else if let Some(glyph) = look.glyph {
        let color = if look.active { p.text } else { p.text_secondary };
        glyph.element(m::ICON_SMALL, color).into_any_element()
    } else if let Some(icon) = &look.icon {
        gpui::img(icon.image.clone()).flex_none().size(px(m::ICON_SMALL)).into_any_element()
    } else {
        glyphs::folder(m::ICON_SMALL, folder.unwrap_or_else(glyphs::folder_color)).into_any_element()
    };
    let content =
        div().absolute().inset_0().flex().items_center().gap(px(m::ICON_GAP)).px(px(m::TAB_PAD)).child(icon).when(
            !tab.pinned(),
            |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(if look.active { p.text } else { p.text_secondary })
                        .when(look.active, |d| d.font_weight(gpui::FontWeight::SEMIBOLD))
                        .child(look.title.clone()),
                )
            },
        );
    body.child(content)
}

/// The close button of a tab (its hover and pressed states are styled here).
pub(crate) fn close_button(p: &Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(m::TAB_CLOSE_SIZE))
        .mr(px(m::TAB_PAD - 6.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .child(glyphs::glyph(Glyph::Close, 10.0, p.text_secondary))
}

/// The shared rounded container behind a split view's handle and halves, `w` wide and `h` high.
pub(crate) fn pair_container(w: f32, h: f32, p: &Palette) -> Div {
    div()
        .absolute()
        .top(px(2.0))
        .h(px((h - 4.0).max(0.0)))
        .w(px(w))
        .rounded(px(m::TAB_RADIUS as f32 + 1.0))
        .bg(mix(p.window, p.text, 0.045))
        .border_1()
        .border_color(p.divider)
}

/// The handle of a split view in a slot `w` wide and `h` high: two panes side by side, the focused one filled when
/// the pair is shown (`focused`).
pub(crate) fn pair_handle(w: f32, h: f32, focused: Option<Half>, hovered: bool, p: &Palette) -> Div {
    let color = if hovered { p.text } else { p.text_secondary };
    let fill = focused.map(|half| match half {
        Half::Left => -1.0,
        Half::Right => 1.0,
    });
    let icon = crate::widgets::pen::icon(m::ICON_SMALL, color, move |pen| {
        pen.rect(0.0, 0.0, 14.0, 11.0);
        pen.line((0.0, -5.5), (0.0, 5.5));
        if let Some(side) = fill {
            pen.fill_rect(side * 3.5, 0.0, 7.0, 11.0);
        }
    });
    div().flex().flex_none().items_center().justify_center().w(px(w)).h(px(h)).overflow_hidden().child(icon)
}

/// The label of a group chip: the name, the member count while collapsed, nothing for an unnamed open group.
pub(crate) fn chip_label(group: &Group, count: usize) -> String {
    match (group.name.is_empty(), group.collapsed) {
        (true, false) => String::new(),
        (true, true) => count.to_string(),
        (false, false) => group.name.clone(),
        (false, true) => format!("{}  {count}", group.name),
    }
}

/// Width of a chip (with its margins) whose label measures `label_width`.
pub(crate) fn chip_width(label_empty: bool, label_width: f32) -> f32 {
    if label_empty {
        return m::GROUP_CHIP_DOT + 2.0 * m::GROUP_CHIP_MARGIN;
    }
    label_width.max(m::GROUP_CHIP_DOT - 2.0 * m::GROUP_CHIP_PAD) + 2.0 * (m::GROUP_CHIP_PAD + m::GROUP_CHIP_MARGIN)
}

/// A chip in a slot `w` wide (margins included) and `h` high.
pub(crate) fn chip(group: &Group, count: usize, hovered: bool, w: f32, h: f32) -> Div {
    let base = super::menu::rgb(group.color);
    let fill = if hovered { mix(base, gpui::white().into(), 0.15) } else { base };
    // Dark text on light colors (yellow), white on the others.
    let luma = 0.299 * group.color.0 as f32 + 0.587 * group.color.1 as f32 + 0.114 * group.color.2 as f32;
    let text: Rgba = if luma > 165.0 { gpui::rgb(0x1A1A1A) } else { gpui::white().into() };
    let pill_w = (w - 2.0 * m::GROUP_CHIP_MARGIN).max(0.0);
    div().flex().flex_none().items_center().justify_center().w(px(w)).h(px(h)).overflow_hidden().child(
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(pill_w))
            .h(px(m::GROUP_CHIP_HEIGHT))
            .rounded_full()
            .bg(fill)
            .text_size(px(m::FONT_SMALL))
            .text_color(text)
            .whitespace_nowrap()
            .overflow_hidden()
            .child(chip_label(group, count)),
    )
}

/// The group line from `x0` to `x1` along the top of tabs whose slots start at `top` (like Firefox).
pub(crate) fn group_line(x0: f32, x1: f32, top: f32, color: Rgba) -> Option<Div> {
    (x1 - x0 >= 1.0).then(|| {
        let left = x0 + m::GROUP_CHIP_MARGIN;
        div()
            .absolute()
            .left(px(left))
            .top(px(top - m::GROUP_LINE + 1.0))
            .w(px(x1 - left))
            .h(px(m::GROUP_LINE))
            .rounded(px(1.0))
            .bg(color)
    })
}

/// A round button of the bar ("+", "List all tabs").
pub(crate) fn bar_button(id: impl Into<ElementId>, p: &Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(m::NEW_TAB_BUTTON))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .hover(|s| s.bg(mix(p.window, p.text, 0.09)))
        .active(|s| s.bg(mix(p.window, p.text, 0.05)))
}

/// Icon of a shell tab: a prompt (`>_`) in a rounded frame.
fn prompt_icon(color: Rgba) -> impl gpui::IntoElement {
    crate::widgets::pen::icon(m::ICON_SMALL, color, |p| {
        p.rect(0.0, 0.0, 14.0, 12.0);
        p.polyline(&[(-4.0, -3.0), (-1.0, 0.0), (-4.0, 3.0)]);
        p.line((1.0, 3.5), (4.5, 3.5));
    })
}
