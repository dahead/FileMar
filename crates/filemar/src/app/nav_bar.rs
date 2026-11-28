//! The navigation bar of the window (state and logic in `crate::nav`): back, forward and up (right click or holding
//! back / forward: history menu), the address bar with breadcrumbs or the typed address and, inside it at its right end, recent folders and
//! refresh (like Explorer and the browsers), and the slot for the search box at the bar's right end.

use super::Root;
use crate::commands::Cmd;
use crate::glyphs::{self, Glyph};
use crate::nav::crumbs::{CRUMB_PAD, OVERFLOW_WIDTH};
use crate::nav::{NavAction, tooltip};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::{Tooltip, menu::MenuEntry};
use filemar_core::settings::AddressBar;
use filemar_i18n::t;
use gpui::{
    AnyElement, Context, CursorStyle, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Rgba, StatefulInteractiveElement as _, Styled as _, Window, div, point,
    prelude::FluentBuilder as _, px,
};

/// Width of the recent folders drop-down at the right end of the address bar.
const RECENT_WIDTH: f32 = 26.0;
/// Width of the refresh button at the very right of the address bar.
const REFRESH_WIDTH: f32 = 28.0;
/// The folder icon at the start of the address bar (with its left padding).
const ADDRESS_ICON: f32 = 22.0;

impl Root {
    /// The navigation bar row: one bar for the active tab (the focused half of a split view).
    pub(super) fn nav_bar(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let width = f32::from(window.viewport_size().width);
        let row = div().flex().flex_none().h(px(m::NAV_BAR_HEIGHT)).bg(p.layer);
        row.child(self.nav_part(width, p, window, cx))
    }

    /// The bar, `width` wide.
    fn nav_part(&mut self, width: f32, p: &'static Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let find_width = (width * m::FIND_BOX_SHARE).clamp(m::FIND_BOX_MIN_WIDTH, m::FIND_BOX_MAX_WIDTH);
        let search = self.search_box_slot(find_width, window, cx);
        let tab = self.tabs.strip().active_tab();
        let (can_back, can_forward, folder) =
            (tab.history().has_back(), tab.history().has_forward(), tab.place().clone());
        let can_up = folder.parent(true).is_some();
        // In a split view: which half has the focus; a click focuses the other one.
        let half = self.tabs.splits().pair_of(self.tabs.strip().tabs(), self.tabs.strip().active()).map(|_| {
            let tip =
                crate::nav::tooltip(crate::commands::Command::get(Cmd::FocusOtherHalf).text(), Cmd::FocusOtherHalf, cx);
            let icon = crate::tabs::paint::pair_handle(
                m::NAV_BUTTON,
                m::NAV_BUTTON,
                Some(self.tabs.splits().is_right(self.tabs.strip().tabs(), self.tabs.strip().active())),
                true,
                p,
            );
            button_frame("nav_half", true, p)
                .tooltip(Tooltip::text(tip))
                .on_click(cx.listener(|root, _, window, cx| root.run_command(Cmd::FocusOtherHalf, window, cx)))
                .child(icon)
        });
        let buttons = 8.0 + (3.0 + half.iter().count() as f32) * (m::NAV_BUTTON + 2.0) + 6.0;
        let right = 6.0 + 8.0 + search.as_ref().map_or(0.0, |_| find_width + 10.0);
        let address_width = (width - buttons - right).max(0.0);
        let address = self.address_bar(&folder, address_width, p, window, cx);
        let nav_button =
            |id: &'static str, g: Glyph, enabled: bool, tip: String, action: NavAction, cx: &mut Context<Self>| {
                // Back (`Some(true)`) and forward have a history menu: right click, or hold the button like a browser.
                let history = match action {
                    NavAction::Back => Some(true),
                    NavAction::Forward => Some(false),
                    _ => None,
                };
                icon_button(id, g, enabled, p)
                    .tooltip(Tooltip::text(tip))
                    .when(enabled, |d| {
                        d.on_click(cx.listener(move |root, _, window, cx| {
                            if !root.chrome.hold_consumed() {
                                root.nav_action(action.clone(), window, cx);
                            }
                        }))
                    })
                    .when_some(history.filter(|_| enabled), |d, back| {
                        d.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                                root.chrome.hold_start(back, e.position.x, window, cx)
                            }),
                        )
                        .on_mouse_up(MouseButton::Left, cx.listener(|root, _, _, _| root.chrome.hold_end()))
                        .on_mouse_up_out(MouseButton::Left, cx.listener(|root, _, _, _| root.chrome.hold_end()))
                    })
                    .when_some(history, |d, back| {
                        d.on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                                root.open_history_menu(back, e.position, false, window, cx)
                            }),
                        )
                    })
            };
        div()
            .id("nav_main")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .w(px(width))
            .h_full()
            .pl(px(8.0))
            .pr(px(8.0))
            .child(nav_button(
                "nav_back",
                Glyph::Back,
                can_back,
                tooltip(t("common.back"), Cmd::Back, cx),
                NavAction::Back,
                cx,
            ))
            .child(nav_button(
                "nav_forward",
                Glyph::Forward,
                can_forward,
                tooltip(t("common.forward"), Cmd::Forward, cx),
                NavAction::Forward,
                cx,
            ))
            .child(nav_button(
                "nav_up",
                Glyph::Up,
                can_up,
                tooltip(t("nav.up_parent_folder"), Cmd::ParentFolder, cx),
                NavAction::Up,
                cx,
            ))
            .children(half)
            .child(div().flex_1().min_w_0().mx(px(6.0)).child(address))
            .children(search.map(|s| div().flex_none().w(px(find_width)).ml(px(8.0)).child(s)))
            .into_any_element()
    }

    fn address_bar(
        &mut self,
        place: &filemar_fs::path::Place,
        width: f32,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let folder = place.path();
        let editing = self.chrome.nav.editing();
        let frame = div()
            .id("address")
            .relative()
            .flex()
            .items_center()
            .h(px(m::CONTROL_HEIGHT))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .bg(p.content)
            .border_1()
            .border_color(if editing { p.accent } else { p.divider });
        if editing {
            return frame.child(self.address_edit(p, window, cx)).into_any_element();
        }
        let font = self.font.clone();
        let area = width - 4.0 - ADDRESS_ICON - REFRESH_WIDTH - RECENT_WIDTH - 4.0;
        let body = if Shared::get(cx).settings().address_bar == AddressBar::Path {
            vec![address_path(place, area, font.as_ref(), p, window)]
        } else {
            self.chrome
                .nav
                .crumbs_mut()
                .rebuild(place, &mut |s| super::tab_bar::text_width(window, font.as_ref(), s, m::FONT_BODY));
            self.crumbs(area, p, cx)
        };
        // The folder's icon in its folder color (inherited from a colored parent).
        let color = {
            let colors = &Shared::get(cx).settings().folder_colors;
            if colors.is_empty() { None } else { colors.inherited(folder) }
        };
        let folder_color = color.map_or_else(glyphs::folder_color, crate::tabs::menu::rgb);
        let kind = place.kind();
        let icon = if kind.is_jobs() {
            crate::ops::look::Icon::Jobs.element(m::ICON_SMALL, p.text_secondary).into_any_element()
        } else if kind.compare_job().is_some() {
            crate::ops::look::Icon::Compare.element(m::ICON_SMALL, p.text_secondary).into_any_element()
        } else if *kind == filemar_fs::path::PlaceKind::Search {
            crate::ops::look::Icon::Search.element(m::ICON_SMALL, p.text_secondary).into_any_element()
        } else {
            match super::sidebar::cached_path_icon(folder, color, m::ICON_SMALL, window, cx) {
                (_, Some(icon)) => gpui::img(icon.image).size(px(m::ICON_SMALL)).into_any_element(),
                (Some(place), None) => {
                    crate::icons::place_glyph::glyph(place, m::ICON_SMALL, folder_color, p.text_secondary)
                }
                (None, None) => glyphs::folder(m::ICON_SMALL, folder_color).into_any_element(),
            }
        };
        let icon = div().flex_none().flex().items_center().justify_center().w(px(ADDRESS_ICON)).pl(px(6.0)).child(icon);
        let recent = div()
            .id("nav_recent")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(RECENT_WIDTH))
            .h_full()
            .rounded(px(m::RADIUS_CONTROL as f32))
            .hover(|s| s.bg(mix(p.content, p.text, 0.09)))
            .tooltip(Tooltip::text(tooltip(t("common.recent_folders"), Cmd::RecentFolders, cx)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|root, e: &gpui::ClickEvent, window, cx| {
                let at = point(e.position().x - px(300.0), px(m::TITLE_BAR_HEIGHT + m::NAV_BAR_HEIGHT - 4.0));
                root.open_recent_menu(at, window, cx);
            }))
            .child(glyphs::glyph(Glyph::Down, 12.0, p.text_secondary));
        let refresh = div()
            .id("nav_refresh")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(REFRESH_WIDTH))
            .h_full()
            .rounded(px(m::RADIUS_CONTROL as f32))
            .cursor(CursorStyle::Arrow)
            .hover(|s| s.bg(mix(p.content, p.text, 0.09)))
            .active(|s| s.bg(mix(p.content, p.text, 0.05)))
            .tooltip(Tooltip::text(crate::nav::tooltip(t("common.refresh"), Cmd::Refresh, cx)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |root, _, window, cx| root.nav_action(NavAction::Refresh, window, cx)))
            .child(glyphs::glyph(Glyph::Refresh, 14.0, p.text));
        frame
            .cursor(CursorStyle::IBeam)
            .on_click(cx.listener(move |root, _, window, cx| root.begin_address_edit(window, cx)))
            .child(icon)
            .child(div().flex().flex_1().min_w_0().h_full().items_center().pl(px(4.0)).overflow_hidden().children(body))
            .child(recent)
            .child(refresh)
            .into_any_element()
    }

    /// The breadcrumb buttons and chevrons that fit in `width`; the leading ones go into a "…" menu.
    fn crumbs(&mut self, width: f32, p: &'static Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let menu_open = self.menu.is_some();
        let nav = &self.chrome.nav;
        let crumbs = nav.crumbs();
        let first = crumbs.first_shown(width);
        let last = crumbs.list().len().saturating_sub(1);
        let open = nav.picker().open().map(|(i, _)| *i).filter(|_| menu_open);
        let mut out = Vec::with_capacity(crumbs.list().len() * 2 + 1);
        let hover = mix(p.content, p.text, 0.09);
        if first > 0 {
            let hidden: Vec<(String, std::path::PathBuf)> =
                crumbs.list()[..first].iter().rev().map(|c| (c.label.clone(), c.path.clone())).collect();
            out.push(
                crumb_box("crumb_overflow", hover)
                    .w(px(OVERFLOW_WIDTH))
                    .justify_center()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |root, e: &gpui::ClickEvent, window, cx| {
                        let weak = cx.weak_entity();
                        let entries = hidden
                            .iter()
                            .map(|(label, path)| {
                                let (weak, path) = (weak.clone(), path.clone());
                                MenuEntry::item(label.clone(), move |window, cx| {
                                    let _ = weak.update(cx, |root, cx| {
                                        root.nav_action(NavAction::Go(path.clone()), window, cx)
                                    });
                                })
                            })
                            .collect();
                        root.open_menu(entries, e.position(), window, cx);
                    }))
                    .child("…")
                    .into_any_element(),
            );
        }
        let mut used = if first > 0 { OVERFLOW_WIDTH } else { 0.0 };
        for (i, crumb) in crumbs.list().iter().enumerate().skip(first) {
            let w = (crumb.width + 2.0 * CRUMB_PAD).min(width - used - m::CRUMB_CHEVRON).max(0.0);
            used += w + m::CRUMB_CHEVRON;
            let (go, tab) = (crumb.path.clone(), crumb.path.clone());
            let color: Rgba = if i == last { p.text } else { p.text_secondary };
            // A file drag over a crumb drops into that folder.
            let drop_folder = crumb.drop.then(|| crumb.path.clone());
            let crumb_el = crumb_box(("crumb", i), hover);
            out.push(
                crate::drop::target(crumb_el, drop_folder, mix(p.content, p.accent, 0.25))
                    .w(px(w))
                    .px(px(CRUMB_PAD))
                    .text_color(color)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .when(i != last, |d| {
                        d.on_click(cx.listener(move |root, _, window, cx| {
                            root.nav_action(NavAction::Go(go.clone()), window, cx)
                        }))
                    })
                    .on_mouse_up(
                        MouseButton::Middle,
                        cx.listener(move |root, _, window, cx| {
                            root.nav_action(NavAction::GoNewTab(tab.clone()), window, cx)
                        }),
                    )
                    .when(crumb.width + 2.0 * CRUMB_PAD > w, |d| d.tooltip(Tooltip::text(crumb.label.clone())))
                    .child(div().overflow_hidden().whitespace_nowrap().text_ellipsis().child(crumb.label.clone()))
                    .into_any_element(),
            );
            let folder = crumb.path.clone();
            let glyph = if open == Some(i) { Glyph::Down } else { Glyph::Right };
            out.push(
                crumb_box(("crumb_chevron", i), hover)
                    .w(px(m::CRUMB_CHEVRON))
                    .justify_center()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |root, e: &gpui::ClickEvent, window, cx| {
                        let at = point(e.position().x - px(8.0), px(m::TITLE_BAR_HEIGHT + m::NAV_BAR_HEIGHT - 4.0));
                        root.open_picker(i, folder.clone(), at, window, cx);
                    }))
                    .child(glyphs::glyph(glyph, 10.0, p.text_secondary))
                    .into_any_element(),
            );
        }
        out
    }
}

/// The folder's path as text (address bar style "Path as text"), shortened in the middle when it does not fit.
fn address_path(
    folder: &filemar_fs::path::Place,
    width: f32,
    font: Option<&gpui::SharedString>,
    p: &Palette,
    window: &Window,
) -> AnyElement {
    let text = crate::nav::address_text(folder, false);
    let max = (width - 2.0 * CRUMB_PAD).max(0.0);
    let shown = crate::tabs::title::fit_path(window, font, &text, max).unwrap_or_else(|| text.into_owned());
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
fn crumb_box(id: impl Into<gpui::ElementId>, hover: Rgba) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .h(px(m::CONTROL_HEIGHT - 6.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .cursor(CursorStyle::Arrow)
        .hover(move |s| s.bg(hover))
}

/// An icon-only button of the bar.
fn icon_button(id: &'static str, g: Glyph, enabled: bool, p: &Palette) -> gpui::Stateful<gpui::Div> {
    button_frame(id, enabled, p).child(glyphs::glyph(g, 14.0, if enabled { p.text } else { p.text_tertiary }))
}

/// The frame of an icon-only button of the bar (hover and pressed states).
fn button_frame(id: &'static str, enabled: bool, p: &Palette) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(m::NAV_BUTTON))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .when(enabled, |d| d.hover(|s| s.bg(mix(p.layer, p.text, 0.09))).active(|s| s.bg(mix(p.layer, p.text, 0.05))))
}
