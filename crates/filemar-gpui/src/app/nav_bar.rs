//! The navigation bar of the window (state and logic in `crate::nav`): back, forward and up (right click: history
//! menu), the address bar with breadcrumbs or the typed address, refresh, and the slot for the search box at its
//! right end.

use super::Root;
use crate::commands::Cmd;
use crate::glyphs::{self, Glyph};
use crate::nav::crumbs::{CRUMB_PAD, OVERFLOW_WIDTH};
use crate::nav::{NavAction, tooltip};
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::{Tooltip, menu::MenuEntry};
use filemar_core::i18n::t;
use gpui::{
    AnyElement, Context, CursorStyle, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Rgba, StatefulInteractiveElement as _, Styled as _, Window, div, point,
    prelude::FluentBuilder as _, px,
};

/// Width of the recent folders drop-down at the right end of the address bar.
const RECENT_WIDTH: f32 = 26.0;

impl Root {
    /// The search box at the right end of the navigation bar: filled by the search port (`find/`); `None` leaves
    /// the address bar the whole width.
    pub(super) fn search_box_slot(
        &mut self,
        _width: f32,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        None
    }

    pub(super) fn nav_bar(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let width = f32::from(window.viewport_size().width);
        let find_width = (width * m::FIND_BOX_SHARE).clamp(m::FIND_BOX_MIN_WIDTH, m::FIND_BOX_MAX_WIDTH);
        let search = if self.active_list().is_some() { self.search_box_slot(find_width, window, cx) } else { None };
        let tab = self.tabs.active_tab();
        let can_back = !tab.history.back.is_empty();
        let can_forward = !tab.history.forward.is_empty();
        let can_up = filemar_core::virtual_folder::parent(&tab.path, true).is_some();
        let buttons = 8.0 + 3.0 * (m::NAV_BUTTON + 2.0) + 6.0;
        let right = 6.0 + m::NAV_BUTTON + 8.0 + search.as_ref().map_or(0.0, |_| find_width + 10.0);
        let address_width = (width - buttons - right).max(0.0);
        let address = self.address_bar(address_width, p, window, cx);
        let nav_button =
            |id: &'static str, g: Glyph, enabled: bool, tip: String, action: NavAction, cx: &mut Context<Self>| {
                let action2 = action.clone();
                icon_button(id, g, enabled, p)
                    .tooltip(Tooltip::text(tip))
                    .when(enabled, |d| {
                        d.on_click(cx.listener(move |root, _, window, cx| root.nav_action(action2.clone(), window, cx)))
                    })
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |root, e: &MouseDownEvent, window, cx| match action {
                            NavAction::Back => root.open_history_menu(true, e.position, window, cx),
                            NavAction::Forward => root.open_history_menu(false, e.position, window, cx),
                            _ => {}
                        }),
                    )
            };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .h(px(m::NAV_BAR_HEIGHT))
            .pl(px(8.0))
            .pr(px(8.0))
            .bg(p.layer)
            .child(nav_button("nav_back", Glyph::Back, can_back, tooltip(t("Back"), Cmd::Back), NavAction::Back, cx))
            .child(nav_button(
                "nav_forward",
                Glyph::Forward,
                can_forward,
                tooltip(t("Forward"), Cmd::Forward),
                NavAction::Forward,
                cx,
            ))
            .child(nav_button(
                "nav_up",
                Glyph::Up,
                can_up,
                tooltip(t("Up to the parent folder"), Cmd::ParentFolder),
                NavAction::Up,
                cx,
            ))
            .child(div().flex_1().min_w_0().mx(px(6.0)).child(address))
            .child(nav_button(
                "nav_refresh",
                Glyph::Refresh,
                true,
                tooltip(t("Refresh"), Cmd::Refresh),
                NavAction::Refresh,
                cx,
            ))
            .children(search.map(|s| div().flex_none().w(px(find_width)).ml(px(8.0)).child(s)))
    }

    fn address_bar(
        &mut self,
        width: f32,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editing = self.chrome.nav.edit.is_some();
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
        let folder = self.tabs.active_tab().path.clone();
        let font = self.font.clone();
        self.chrome
            .nav
            .crumbs
            .rebuild(&folder, &mut |s| super::tab_bar::text_width(window, font.as_ref(), s, m::FONT_BODY));
        let area = width - 4.0 - RECENT_WIDTH - 4.0;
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
            .tooltip(Tooltip::text(tooltip(t("Recent folders"), Cmd::RecentFolders)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|root, e: &gpui::ClickEvent, window, cx| {
                let at = point(e.position().x - px(300.0), px(m::TITLE_BAR_HEIGHT + m::NAV_BAR_HEIGHT - 4.0));
                root.open_recent_menu(at, window, cx);
            }))
            .child(glyphs::glyph(Glyph::Down, 12.0, p.text_secondary));
        frame
            .cursor(CursorStyle::IBeam)
            .on_click(cx.listener(|root, _, window, cx| root.begin_address_edit(window, cx)))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .pl(px(4.0))
                    .overflow_hidden()
                    .children(self.crumbs(area, p, cx)),
            )
            .child(recent)
            .into_any_element()
    }

    /// The breadcrumb buttons and chevrons that fit in `width`; the leading ones go into a "…" menu.
    fn crumbs(&mut self, width: f32, p: &'static Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let crumbs = &self.chrome.nav.crumbs;
        let first = crumbs.first_shown(width);
        let last = crumbs.list.len().saturating_sub(1);
        let open = self.chrome.nav.picker.open.as_ref().map(|(i, _)| *i).filter(|_| self.menu.is_some());
        let mut out = Vec::with_capacity(crumbs.list.len() * 2 + 1);
        let hover = mix(p.content, p.text, 0.09);
        if first > 0 {
            let hidden: Vec<(String, std::path::PathBuf)> =
                crumbs.list[..first].iter().rev().map(|c| (c.label.clone(), c.path.clone())).collect();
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
        for (i, crumb) in crumbs.list.iter().enumerate().skip(first) {
            let w = (crumb.width + 2.0 * CRUMB_PAD).min(width - used - m::CRUMB_CHEVRON).max(0.0);
            used += w + m::CRUMB_CHEVRON;
            let (go, tab) = (crumb.path.clone(), crumb.path.clone());
            let color: Rgba = if i == last { p.text } else { p.text_secondary };
            out.push(
                crumb_box(("crumb", i), hover)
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
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(m::NAV_BUTTON))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .when(enabled, |d| d.hover(|s| s.bg(mix(p.layer, p.text, 0.09))).active(|s| s.bg(mix(p.layer, p.text, 0.05))))
        .child(glyphs::glyph(g, 14.0, if enabled { p.text } else { p.text_tertiary }))
}
