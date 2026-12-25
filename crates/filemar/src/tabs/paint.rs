//! Elements of the tab bar: tabs (Firefox style: the active tab is a lighter rounded fill floating in the bar), group
//! chips with the continuous group line, and the bar's round buttons. Positions come from the layout
//! ([`super::bar_layout`]); the window adds the interaction.

use super::group::Group;
use super::{Half, Tab, TabKind};
use crate::glyphs::{self, Glyph};
use filemar_core::folder_colors::Rgb;
use filemar_core::settings::Settings;
use filemar_ui_base::color::RgbExt;
use filemar_ui_base::color::RgbaExt as _;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::Painter;
use filemar_ui_base::theme::look::{Dress as _, DressControl as _, Part, State, TabForm};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    Div, ElementId, InteractiveElement as _, IntoElement as _, ParentElement as _, Rgba, Stateful, Styled as _, div,
    prelude::FluentBuilder as _, px,
};

pub(crate) struct TabLook {
    /// The active tab: its title and icon stand out (also while another highlight fills it).
    pub(crate) active: bool,
    pub(crate) highlight: TabHighlight,
    /// Color of the tab's group.
    pub(crate) group: Option<Rgba>,
    /// Draw the separator at the right edge (between two inactive, unhovered tabs).
    pub(crate) separator: bool,
    pub(crate) icon: TabIcon,
    /// [`Tab::title`].
    pub(crate) title: gpui::SharedString,
    /// Room at the right end the title keeps clear for the close button.
    pub(crate) end: f32,
}

/// The fill behind a tab, the first that applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabHighlight {
    /// Dragged tabs hover over it and would be dropped onto it.
    DropTarget,
    Active,
    Hovered,
    /// None: the tint of its group or folder, if any.
    None,
}

impl TabHighlight {
    /// The highlight of a tab with these facts, the first that is set.
    pub(crate) fn of(drop_target: bool, active: bool, hovered: bool) -> TabHighlight {
        match () {
            _ if drop_target => TabHighlight::DropTarget,
            _ if active => TabHighlight::Active,
            _ if hovered => TabHighlight::Hovered,
            _ => TabHighlight::None,
        }
    }
}

impl TabHighlight {
    /// The state its tab is drawn in where every tab has an outline.
    fn state(self) -> State {
        match self {
            TabHighlight::DropTarget => State::Focused,
            TabHighlight::Active => State::Chosen,
            TabHighlight::Hovered => State::Hovered,
            TabHighlight::None => State::Rest,
        }
    }
}

/// The outline of a tab like the rider of a file folder.
#[derive(Clone, Copy)]
struct Rider {
    /// How much narrower it is at the top, at each side.
    slant: f32,
    /// Space above it.
    head: f32,
    /// The front one is open to what lies below it.
    front: bool,
}

/// `outline` in the skin of a tab in `state`, tinted by a group's or folder's color.
fn rider(outline: Rider, state: State, tint: Option<Rgba>, p: &Palette) -> impl gpui::IntoElement {
    let skin = p.surface(Part::Tab, state);
    let mut fill: Rgba = skin.solid_or(p.window).into();
    if let Some(tint) = tint {
        fill = mix(fill, Rgba { a: 1.0, ..tint }, tint.a);
    }
    gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            /// How far the upper corners are cut.
            const CORNER: f32 = 3.0;
            let Rider { slant, head, front } = outline;
            let r = Rect::from_bounds(bounds);
            let (left, right, top) = (r.left(), r.right(), r.top() + head);
            // A tab behind stands on the line below the tabs, the front one covers it.
            let foot = if front { r.bottom() } else { r.bottom() - 1.0 };
            let lean = slant * CORNER / (foot - top);
            // The edge from the lower left over the top to the lower right, `d` inside the outline.
            let edge = |d: f32| {
                [
                    v2(left + d, foot),
                    v2(left + slant - lean + d, top + CORNER + d / 2.0),
                    v2(left + slant + CORNER, top + d),
                    v2(right - slant - CORNER, top + d),
                    v2(right - slant + lean - d, top + CORNER + d / 2.0),
                    v2(right - d, foot),
                ]
            };
            let mut painter = Painter::new(window, cx);
            painter.polygon(&edge(0.5), fill);
            if let Some(bevel) = skin.bevel {
                let inner = edge(1.5);
                painter.polyline(&inner[3..], 1.0, bevel.shade);
                painter.polyline(&inner[..4], 1.0, bevel.light);
            }
            painter.polyline(&edge(0.5), 1.0, skin.border);
        },
    )
    .absolute()
    .inset_0()
}

/// The icon before a tab's title.
pub(crate) enum TabIcon {
    /// Its folder is being read.
    Loading,
    /// A shell tab (prompt icon).
    Shell,
    /// A line icon instead of a folder icon: the jobs view, a saved search, a compare result.
    Glyph(crate::ops::look::Icon),
    /// The folder's icon from the icon cache (`None`: not ready, the drawn folder glyph stands in).
    Folder(Option<crate::icons::Icon>),
}

impl TabIcon {
    /// The icon `tab` shows: loading, shell and line icon go first; `folder` gives the cached folder icon.
    pub(crate) fn of(tab: &Tab, loading: bool, folder: impl FnOnce() -> Option<crate::icons::Icon>) -> TabIcon {
        if loading {
            return TabIcon::Loading;
        }
        match (tab.kind(), tab.glyph()) {
            (TabKind::Shells, _) => TabIcon::Shell,
            (TabKind::Folder | TabKind::Jobs, Some(glyph)) => TabIcon::Glyph(glyph),
            (TabKind::Folder | TabKind::Jobs, None) => TabIcon::Folder(folder()),
        }
    }
}

/// Folder color of a tab's folder (own or inherited).
pub(crate) fn folder_color(tab: &Tab, settings: &Settings) -> Option<Rgb> {
    if settings.list.folder_colors.is_empty() {
        return None;
    }
    settings.list.folder_colors.inherited(&tab.place().to_path())
}

fn with_alpha(c: Rgba, a: f32) -> Rgba {
    Rgba { a: c.a * a, ..c }
}

/// The tab's background, icon and title in a `w`×`h` box; the close button is added by the caller as the last
/// child (it sits at the right end).
pub(crate) fn tab(tab: &Tab, look: &TabLook, w: f32, h: f32, p: &Palette, settings: &Settings) -> Div {
    let folder = folder_color(tab, settings).map(RgbExt::to_rgba);
    // Inactive tabs are tinted in their group's color, else in their folder's color.
    let tint = match (look.group, folder) {
        (Some(group), _) => Some(with_alpha(group, m::TAB_GROUP_TINT)),
        (None, Some(c)) => Some(with_alpha(c, m::TAB_FOLDER_TINT)),
        (None, None) => None,
    };
    let inner = |fill: Rgba| {
        div().absolute().top(px(3.0)).bottom(px(3.0)).left(px(2.0)).right(px(2.0)).rounded(px(p.tab_radius())).bg(fill)
    };
    let mut body = div().relative().flex_none().w(px(w)).h(px(h)).overflow_hidden();
    let form = p.look.sizes().tab;
    match look.highlight {
        highlight if let TabForm::Rider { slant, head } = form => {
            let state = highlight.state();
            let tint = tint.filter(|_| highlight == TabHighlight::None);
            body = body.child(rider(Rider { slant, head, front: state == State::Chosen }, state, tint, p));
        }
        TabHighlight::DropTarget => {
            body = body.child(inner(mix(p.window, p.accent, 0.25)).border_1().border_color(p.accent));
        }
        // A lighter rounded fill with a thin edge, like Firefox; group membership shows by the chip and the line.
        TabHighlight::Active => {
            let front = inner(p.layer).border_1().dress(&p.surface(Part::Tab, State::Chosen));
            body = body.child(front.bottom(px(p.look.sizes().below_tab)));
        }
        TabHighlight::Hovered => body = body.child(inner(p.window).dress(&p.surface(Part::Tab, State::Hovered))),
        TabHighlight::None => body = body.children(tint.map(inner)),
    }
    let strip = p.surface(Part::TabStrip, State::Rest);
    if look.separator {
        body =
            body.child(div().absolute().right_0().top(px(h * 0.25)).bottom(px(h * 0.25)).w(px(1.0)).bg(strip.border));
    }
    let line_color = if look.active {
        p.surface(Part::Tab, State::Chosen).ink_or(p.text)
    } else {
        p.surface(Part::Tab, State::Rest).ink_or(p.text_secondary)
    };
    let icon = match &look.icon {
        TabIcon::Loading => glyphs::glyph(Glyph::Refresh, m::ICON_SMALL, line_color).into_any_element(),
        TabIcon::Shell => prompt_icon(line_color).into_any_element(),
        TabIcon::Glyph(glyph) => glyph.element(m::ICON_SMALL, line_color).into_any_element(),
        TabIcon::Folder(Some(icon)) => {
            gpui::img(icon.image.clone()).flex_none().size(px(m::ICON_SMALL)).into_any_element()
        }
        TabIcon::Folder(None) => {
            glyphs::folder(m::ICON_SMALL, folder.unwrap_or_else(glyphs::folder_color)).into_any_element()
        }
    };
    let content = div()
        .absolute()
        .inset_0()
        .top(px(2.0 * form.drop()))
        .line_height(px(m::LINE_LABEL))
        .flex()
        .items_center()
        .gap(px(m::ICON_GAP))
        .pl(px(m::TAB_PAD + form.beside()))
        .pr(px(m::TAB_PAD + form.beside() + look.end))
        .child(icon)
        .when(!tab.pinned(), |d| {
            d.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(line_color)
                    .when(look.active, |d| d.font_weight(p.look.sizes().titles.front_tab))
                    .child(look.title.clone()),
            )
        });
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
        .rounded(px(p.control_radius()))
        .child(glyphs::glyph(Glyph::Close, 10.0, p.text_secondary))
}

/// The shared rounded container behind a split view's handle and halves, `w` wide and `h` high.
pub(crate) fn pair_container(w: f32, h: f32, p: &Palette) -> Div {
    let plate = p.look.sizes().pair_plate;
    div()
        .absolute()
        .top(px(plate.head))
        .h(px((h - plate.head - plate.foot).max(0.0)))
        .w(px((w - plate.end).max(0.0)))
        .rounded(px(p.tab_radius() + 1.0))
        .border_1()
        .dress(&p.surface(Part::TabPair, State::Rest))
}

/// The color of a split view's handle in the tab strip.
pub(crate) fn pair_ink(hovered: bool, p: &Palette) -> Rgba {
    if hovered {
        p.surface(Part::StripButton, State::Hovered).ink_or(p.text)
    } else {
        p.surface(Part::StripButton, State::Rest).ink_or(p.text_secondary)
    }
}

/// The handle of a split view in a slot `w` wide and `h` high: two panes side by side, the focused one filled when
/// the pair is shown (`focused`), in `color`.
pub(crate) fn pair_handle(w: f32, h: f32, focused: Option<Half>, color: Rgba) -> Div {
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

/// The label of a group chip: the name, the member count while collapsed; `None` for an unnamed open group (a dot).
pub(crate) fn chip_label(group: &Group, count: usize) -> Option<String> {
    match (&group.name, group.collapsed) {
        (None, false) => None,
        (None, true) => Some(count.to_string()),
        (Some(name), false) => Some(name.to_string()),
        (Some(name), true) => Some(format!("{name}  {count}")),
    }
}

/// Width of a chip (with its margins) whose label measures `label_width` (`None`: a chip without a label).
pub(crate) fn chip_width(label_width: Option<f32>) -> f32 {
    let Some(label_width) = label_width else { return m::GROUP_CHIP_DOT + 2.0 * m::GROUP_CHIP_MARGIN };
    label_width.max(m::GROUP_CHIP_DOT - 2.0 * m::GROUP_CHIP_PAD) + 2.0 * (m::GROUP_CHIP_PAD + m::GROUP_CHIP_MARGIN)
}

/// A chip in a slot `w` wide (margins included) and `h` high.
pub(crate) fn chip(group: &Group, count: usize, hovered: bool, w: f32, h: f32, p: &Palette) -> Div {
    let base = group.color.to_rgba();
    let fill = if hovered { mix(base, gpui::white().into(), 0.15) } else { base };
    let text = base.text_on();
    let pill_w = (w - 2.0 * m::GROUP_CHIP_MARGIN).max(0.0);
    div().flex().flex_none().items_center().justify_center().w(px(w)).h(px(h)).overflow_hidden().child(
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(pill_w))
            .h(px(m::GROUP_CHIP_HEIGHT))
            .rounded(px(p.look.sizes().radii.pill))
            .bg(fill)
            .text_size(px(m::FONT_SMALL))
            .text_color(text)
            .whitespace_nowrap()
            .overflow_hidden()
            .children(chip_label(group, count)),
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
    let side = p.look.sizes().strip_button;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(side))
        .m(px((m::NEW_TAB_BUTTON - side) / 2.0))
        .rounded(px(p.control_radius()))
        .dress_as(Part::StripButton, State::Rest, p)
}

/// Icon of a shell tab: a prompt (`>_`) in a rounded frame.
fn prompt_icon(color: Rgba) -> impl gpui::IntoElement {
    crate::widgets::pen::icon(m::ICON_SMALL, color, |p| {
        p.rect(0.0, 0.0, 14.0, 12.0);
        p.polyline(&[(-4.0, -3.0), (-1.0, 0.0), (-4.0, 3.0)]);
        p.line((1.0, 3.5), (4.5, 3.5));
    })
}
