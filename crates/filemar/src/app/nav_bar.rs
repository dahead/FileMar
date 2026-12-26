//! The navigation bar of the window (state and logic in `crate::nav`): back, forward and up (right click or holding
//! back / forward: history menu), the address bar with breadcrumbs or the typed address and, inside it at its right end, recent folders and
//! refresh (like Explorer and the browsers), and the slot for the search box at the bar's right end.

use super::Root;
use super::navigator;
use super::navigator::{MenuOpened, Navigator};
use super::part::{MenuRequest, WinCx, WindowRequest};
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::glyphs::{self, Glyph, Way};
use crate::nav::NavAction;
use crate::nav::crumbs::{CRUMB_PAD, Crumb, OVERFLOW_WIDTH};
use crate::toolbar;
use crate::widgets::Tooltip;
use filemar_core::navigation::HistoryDirection;
use filemar_core::settings::AddressBar;
use filemar_fs::path::Place;
use filemar_i18n::t;
use filemar_ui_base::color::RgbExt;
use filemar_ui_base::page_turn::PageFade;
use filemar_ui_base::place_label::PlaceLabel as _;
use filemar_ui_base::theme::look::{Dress as _, DressControl as _, Part, Seat, State};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, Context, CursorStyle, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Rgba, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, point,
    prelude::FluentBuilder as _, px,
};
use gpui_popup_menu::MenuItem;

/// Space between the buttons, the address and the search box.
const NAV_GAP: f32 = 8.0;
/// Width of the recent folders drop-down at the right end of the address bar.
const RECENT_WIDTH: f32 = 26.0;
/// Width of the refresh button at the very right of the address bar.
const REFRESH_WIDTH: f32 = 28.0;
/// The folder icon at the start of the address bar (with its left padding).
const ADDRESS_ICON: f32 = 22.0;

impl Navigator {
    /// The navigation bar row: one bar for the active tab (the focused half of a split view), with the search box
    /// (`search`, drawn by the search part) at its right end.
    pub(super) fn render(
        &mut self,
        search: Option<AnyElement>,
        font: Option<SharedString>,
        p: &'static Palette,
        wcx: &mut WinCx<'_, '_>,
    ) -> AnyElement {
        let width = f32::from(wcx.window.viewport_size().width) - 2.0 * super::frame::margin(p, wcx.window);
        let row = div().flex().flex_none().h(px(m::NAV_BAR_HEIGHT)).dress(&p.surface(Part::Bar, State::Rest));
        row.child(self.bar(width, search, font, p, wcx)).into_any_element()
    }

    /// The bar, `width` wide.
    fn bar(
        &mut self,
        width: f32,
        search: Option<AnyElement>,
        font: Option<SharedString>,
        p: &'static Palette,
        wcx: &mut WinCx<'_, '_>,
    ) -> AnyElement {
        let find_width = (width * m::FIND_BOX_SHARE).clamp(m::FIND_BOX_MIN_WIDTH, m::FIND_BOX_MAX_WIDTH);
        let tabs = wcx.read.tabs();
        let tab = tabs.strip().active_tab();
        let (can_back, can_forward, folder) =
            (tab.history().has_back(), tab.history().has_forward(), tab.place().clone());
        let can_up = folder.parent(true).is_some();
        // In a split view: which half has the focus; a click focuses the other one.
        let cx = &mut *wcx.cx;
        let half = tabs.splits().half_of(tabs.strip().tabs(), tabs.strip().active()).map(|focused| {
            let tip = Command::get(Cmd::FocusOtherHalf).tooltip(cx);
            let icon = crate::tabs::paint::pair_handle(m::NAV_BUTTON, m::NAV_BUTTON, Some(focused), p.text);
            button_frame("nav_half", true, Seat::Alone, p)
                .tooltip(Tooltip::text(tip))
                .on_click(cx.listener(|root, _, window, cx| root.run_command(Cmd::FocusOtherHalf, window, cx)))
                .child(icon)
        });
        let sizes = p.look.sizes();
        let button = m::NAV_BUTTON + sizes.nav_gap + 2.0 * sizes.tool_rim;
        let buttons = 8.0 + (3.0 + half.iter().count() as f32) * button + (NAV_GAP - sizes.nav_gap) + 6.0;
        let right = 6.0 + 8.0 + search.as_ref().map_or(0.0, |_| find_width + 10.0);
        let address_width = (width - buttons - right).max(0.0);
        let address = self.address_bar(&folder, address_width, font, p, wcx);
        let cx = &mut *wcx.cx;
        let nav_button = |id: &'static str,
                          seat: Seat,
                          g: Glyph,
                          enabled: bool,
                          tip: String,
                          action: NavAction,
                          cx: &mut Context<Root>| {
            // Back and forward have a history menu: right click, or hold the button like a browser.
            let history = match action {
                NavAction::History(direction, _) => Some(direction),
                _ => None,
            };
            icon_button(id, g, enabled, seat, p)
                .tooltip(Tooltip::text(tip))
                .when(enabled, |d| {
                    d.on_click(cx.listener(move |root, _, window, cx| {
                        if !root.navigator.hold_consumed() {
                            Navigator::act(root, action.clone(), window, cx);
                        }
                    }))
                })
                .when_some(history.filter(|_| enabled), |d, direction| {
                    d.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                            root.navigator.hold_start(direction, e.position.x, window, cx)
                        }),
                    )
                    .on_mouse_up(MouseButton::Left, cx.listener(|root, _, _, _| root.navigator.hold_end()))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|root, _, _, _| root.navigator.hold_end()))
                })
                .when_some(history, |d, direction| {
                    d.on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                            root.with_part(navigator::at, window, cx, |_, wcx| {
                                Navigator::history_menu(direction, e.position, MenuOpened::ByClick, wcx)
                            })
                        }),
                    )
                })
        };
        let up = nav_button(
            "nav_up",
            Seat::Alone,
            Glyph::Up,
            can_up,
            Command::get(Cmd::ParentFolder).tooltip_as(t("nav.up_parent_folder"), cx),
            NavAction::Up,
            cx,
        );
        div()
            .id("nav_main")
            .line_height(px(m::LINE_LABEL))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(NAV_GAP))
            .w(px(width))
            .h_full()
            .pl(px(8.0))
            .pr(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(sizes.nav_gap))
                    .child(toolbar::row(
                        p,
                        [
                            nav_button(
                                "nav_back",
                                Seat::First,
                                Glyph::Back,
                                can_back,
                                Command::get(Cmd::Back).tooltip_as(t("common.back"), cx),
                                NavAction::History(HistoryDirection::Back, 1),
                                cx,
                            )
                            .into_any_element(),
                            nav_button(
                                "nav_forward",
                                Seat::Last,
                                Glyph::Forward,
                                can_forward,
                                Command::get(Cmd::Forward).tooltip_as(t("common.forward"), cx),
                                NavAction::History(HistoryDirection::Forward, 1),
                                cx,
                            )
                            .into_any_element(),
                        ],
                    ))
                    .child(toolbar::row(p, [up.into_any_element()]))
                    .children(half.map(|half| toolbar::row(p, [half.into_any_element()]))),
            )
            .child(div().flex_1().min_w_0().mx(px(4.0)).child(address))
            .children(search.map(|s| div().flex_none().w(px(find_width)).ml(px(5.0)).child(s)))
            .into_any_element()
    }

    fn address_bar(
        &mut self,
        place: &Place,
        width: f32,
        font: Option<SharedString>,
        p: &'static Palette,
        wcx: &mut WinCx<'_, '_>,
    ) -> AnyElement {
        let fade = wcx.read.tabs().strip().active_tab().page_fade(wcx.cx);
        let (window, cx) = (&mut *wcx.window, &mut *wcx.cx);
        fade.follow(window, cx);
        let folder = place.to_path();
        let editing = self.bar.editing();
        let frame = div()
            .id("address")
            .relative()
            .flex()
            .items_center()
            .h(px(p.look.sizes().bar_field))
            .rounded(px(p.control_radius()))
            .border_1()
            .dress(&p.surface(Part::BarField, if editing { State::Focused } else { State::Rest }));
        if editing {
            return frame.child(self.address_edit(p, cx)).into_any_element();
        }
        let area = width - 6.0 - ADDRESS_ICON - REFRESH_WIDTH - RECENT_WIDTH - 4.0;
        let settings = SettingsStore::read(cx);
        let saved = &settings.search.saved_searches;
        let body = if settings.appearance.address_bar == AddressBar::Path {
            vec![address_path(place, saved, area, font.as_ref(), p, window)]
        } else {
            self.bar
                .crumbs_mut()
                .rebuild(place, saved, &mut |s| super::tab_bar::text_width(window, font.as_ref(), s, m::FONT_BODY));
            self.crumbs(area, wcx.read.popup_open(), fade, p, cx)
        };
        // The folder's icon in its folder color (inherited from a colored parent).
        let color = {
            let colors = &SettingsStore::read(cx).list.folder_colors;
            if colors.is_empty() { None } else { colors.inherited(&folder) }
        };
        let folder_color = color.map_or_else(glyphs::folder_color, RgbExt::to_rgba);
        let icon = if let Some(icon) = crate::ops::look::Icon::of_place(place) {
            icon.element(m::ICON_SMALL, p.text_secondary).into_any_element()
        } else {
            let (place, icon) = super::sidebar::cached_shown_icon(place, color, m::ICON_SMALL, window, cx);
            icon.element(m::ICON_SMALL, || match place {
                Some(place) => crate::icons::place_glyph::glyph(place, m::ICON_SMALL, folder_color, p.text_secondary),
                None => glyphs::folder(m::ICON_SMALL, folder_color).into_any_element(),
            })
        };
        let icon = div().flex_none().flex().items_center().justify_center().w(px(ADDRESS_ICON)).pl(px(6.0)).child(icon);
        let recent = div()
            .id("nav_recent")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(RECENT_WIDTH))
            .h(px(p.look.sizes().bar_field - 6.0))
            .rounded(px(p.control_radius()))
            .dress_as(Part::FieldButton, State::Rest, p)
            .tooltip(Tooltip::text(Command::get(Cmd::RecentFolders).tooltip_as(t("common.recent_folders"), cx)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|root, e: &gpui::ClickEvent, window, cx| {
                let at = point(
                    e.position().x - px(300.0),
                    px(super::title_bar::height_in(window, cx) + m::NAV_BAR_HEIGHT - 4.0),
                );
                root.with_part(navigator::at, window, cx, |_, wcx| super::navigator::Navigator::recent_menu(at, wcx));
            }))
            .child(glyphs::arrow(Way::Down, 12.0, p.text_secondary, p));
        let refresh = div()
            .id("nav_refresh")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(REFRESH_WIDTH))
            .mr(px(2.0))
            .h(px(p.look.sizes().bar_field - 6.0))
            .rounded(px(p.control_radius()))
            .cursor(CursorStyle::Arrow)
            .dress_as(Part::FieldButton, State::Rest, p)
            .tooltip(Tooltip::text(Command::get(Cmd::Refresh).tooltip_as(t("common.refresh"), cx)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |root, _, window, cx| Navigator::act(root, NavAction::Refresh, window, cx)))
            .child(glyphs::glyph(Glyph::Refresh, 14.0, p.text));
        frame
            .cursor(CursorStyle::IBeam)
            .on_click(
                cx.listener(move |root, _, window, cx| {
                    root.with_part(navigator::at, window, cx, Navigator::begin_edit)
                }),
            )
            .child(icon)
            .child(div().flex().flex_1().min_w_0().h_full().items_center().pl(px(4.0)).overflow_hidden().children(body))
            .child(recent)
            .child(refresh)
            .into_any_element()
    }

    /// The breadcrumb buttons and chevrons that fit in `width`; the leading ones go into a "…" menu. While the list's
    /// page turns, the crumbs both paths have stay and the others fade.
    fn crumbs(
        &self,
        width: f32,
        menu_open: bool,
        fade: PageFade,
        p: &'static Palette,
        cx: &mut Context<Root>,
    ) -> Vec<AnyElement> {
        let nav = &self.bar;
        let crumbs = nav.crumbs();
        let first = crumbs.first_shown(width);
        let last = crumbs.list().len().saturating_sub(1);
        let open = nav.picker().open().map(|o| o.crumb).filter(|_| menu_open);
        let mut out = Vec::with_capacity(crumbs.list().len() * 2 + 1);
        if first > 0 {
            let hidden: Vec<(String, Place)> =
                crumbs.list()[..first].iter().rev().map(|c| (c.label.clone(), c.place.clone())).collect();
            out.push(
                crumb_box("crumb_overflow", p)
                    .w(px(OVERFLOW_WIDTH))
                    .justify_center()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |root, e: &gpui::ClickEvent, window, cx| {
                        let weak = cx.weak_entity();
                        let entries = hidden
                            .iter()
                            .map(|(label, place)| {
                                let (weak, place) = (weak.clone(), place.clone());
                                MenuItem::new(label.clone(), move |window, cx| {
                                    let _ = weak.update(cx, |root, cx| {
                                        Navigator::act(root, NavAction::Go(place.clone()), window, cx)
                                    });
                                })
                                .into()
                            })
                            .collect();
                        root.ask(WindowRequest::Menu(MenuRequest::Entries(entries, e.position(), None)), window, cx);
                    }))
                    .child("…")
                    .into_any_element(),
            );
        }
        let mut used = if first > 0 { OVERFLOW_WIDTH } else { 0.0 };
        let mut gone = gone_crumbs(crumbs.gone(), fade, p);
        for (i, crumb) in crumbs.list().iter().enumerate().skip(first) {
            let visible = if crumbs.is_new(i) { fade.coming() } else { 1.0 };
            if crumbs.is_new(i) {
                out.extend(gone.take());
            }
            // A crumb that fits takes the width its label lays out to: a width of its own, measured beforehand,
            // came out a fraction of a pixel short at some scale factors (odd counts of a monospace font's half-pixel
            // advance), and the label got cut. Only the crumb that does not fit gets the room left.
            let natural = crumb.width + 2.0 * CRUMB_PAD;
            let room = (width - used - m::CRUMB_CHEVRON).max(0.0);
            let squeezed = natural > room;
            used += natural.min(room) + m::CRUMB_CHEVRON;
            let (go, tab) = (crumb.place.clone(), crumb.place.clone());
            let color: Rgba = if i == last { p.text } else { p.text_secondary };
            // A file drag over a crumb drops into that folder.
            let drop_folder = crumb.takes_drops().then(|| crumb.place.clone());
            let crumb_el = crumb_box(("crumb", i), p);
            out.push(
                crate::drop::target(crumb_el, drop_folder, mix(p.content, p.accent, 0.25))
                    .when(squeezed, |d| d.w(px(room)))
                    .px(px(CRUMB_PAD))
                    .text_color(color)
                    .opacity(visible)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .when(i != last, |d| {
                        d.on_click(cx.listener(move |root, _, window, cx| {
                            Navigator::act(root, NavAction::Go(go.clone()), window, cx)
                        }))
                    })
                    .on_mouse_up(
                        MouseButton::Middle,
                        cx.listener(move |root, _, window, cx| {
                            Navigator::act(root, NavAction::GoNewTab(tab.clone()), window, cx)
                        }),
                    )
                    .when(squeezed, |d| d.tooltip(Tooltip::text(crumb.label.clone())))
                    .child(div().overflow_hidden().whitespace_nowrap().text_ellipsis().child(crumb.label.clone()))
                    .into_any_element(),
            );
            let folder = crumb.place.clone();
            let way = if open == Some(i) { Way::Down } else { Way::Right };
            out.push(
                crumb_box(("crumb_chevron", i), p)
                    .w(px(m::CRUMB_CHEVRON))
                    .opacity(visible)
                    .justify_center()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |root, e: &gpui::ClickEvent, window, cx| {
                        let at = point(
                            e.position().x - px(8.0),
                            px(super::title_bar::height_in(window, cx) + m::NAV_BAR_HEIGHT - 4.0),
                        );
                        let folder = folder.clone();
                        root.with_part(navigator::at, window, cx, |n, wcx| n.open_picker(i, folder, at, wcx));
                    }))
                    .child(glyphs::arrow(way, 9.0, p.text_tertiary, p))
                    .into_any_element(),
            );
        }
        out.extend(gone);
        out
    }
}

/// The crumbs of the path before that are fading out, over the place where the new ones begin (they take no room and
/// no clicks); none once they are gone.
fn gone_crumbs(gone: &[Crumb], fade: PageFade, p: &Palette) -> Option<AnyElement> {
    let visible = fade.leaving();
    if gone.is_empty() || visible <= 0.0 {
        return None;
    }
    let crumbs = gone.iter().flat_map(|crumb| {
        let name = div().flex_none().px(px(CRUMB_PAD)).whitespace_nowrap().child(crumb.label.clone());
        let chevron = div().flex().flex_none().justify_center().w(px(m::CRUMB_CHEVRON)).child(glyphs::arrow(
            Way::Right,
            9.0,
            p.text_tertiary,
            p,
        ));
        [name, chevron]
    });
    let row = div().absolute().left_0().top_0().h_full().flex().items_center().text_color(p.text).children(crumbs);
    Some(div().relative().flex_none().w(px(0.0)).h_full().opacity(visible).child(row).into_any_element())
}

/// The folder's path as text (address bar style "Path as text"), shortened in the middle when it does not fit.
fn address_path(
    folder: &Place,
    saved: &[filemar_fs::search::SavedSearch],
    width: f32,
    font: Option<&gpui::SharedString>,
    p: &Palette,
    window: &Window,
) -> AnyElement {
    let text = folder.address(saved);
    let max = (width - 2.0 * CRUMB_PAD).max(0.0);
    let shown = crate::tabs::title::fit_path(window, font, gpui::FontWeight::NORMAL, &text, max)
        .unwrap_or_else(|| text.into_owned());
    div()
        .flex_none()
        .px(px(CRUMB_PAD))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_color(p.text)
        .child(shown)
        .into_any_element()
}

/// One clickable part of the breadcrumbs.
fn crumb_box(id: impl Into<gpui::ElementId>, p: &Palette) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .h(px(p.look.sizes().bar_field - 6.0))
        .rounded(px(p.control_radius()))
        .cursor(CursorStyle::Arrow)
        .dress_as(Part::FieldButton, State::Rest, p)
}

/// An icon-only button of the bar.
fn icon_button(id: &'static str, g: Glyph, enabled: bool, seat: Seat, p: &Palette) -> gpui::Stateful<gpui::Div> {
    let skin = p.surface(Part::ToolButton(seat), State::toggle(false, enabled));
    let icon = toolbar::engraved(&skin, skin.mark_or(p.text), |color| glyphs::glyph(g, 14.0, color));
    button_frame(id, enabled, seat, p).child(icon)
}

/// The frame of an icon-only button of the bar (hover and pressed states).
fn button_frame(id: &'static str, enabled: bool, seat: Seat, p: &Palette) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(m::NAV_BUTTON))
        .h(px(toolbar::button_height(p)))
        .rounded(px(p.control_radius()))
        .dress_as(Part::ToolButton(seat), State::toggle(false, enabled), p)
}
