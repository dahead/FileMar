//! Drawing of a [`PopupMenu`]: rows with check mark, dot, label and shortcut, separators, the open submenu beside its
//! entry. A menu never grows taller than the window: beyond that (or its own limit) it scrolls.

use super::{MenuEntry, MenuEvent, PopupMenu};
use crate::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Pixels, Point, Render, Rgba, SharedString, StatefulInteractiveElement as _, Styled as _, Window, anchored,
    deferred, div, prelude::FluentBuilder as _, px,
};
use std::rc::Rc;

/// Room kept free between a menu and the window's edges.
const WINDOW_MARGIN: f32 = 8.0;

impl Render for PopupMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.try_global::<crate::shared::Shared>().map(|s| s.settings.theme).unwrap_or_default();
        let p = crate::theme::palette(theme, window);
        // Check mark and dot columns are reserved for every row once one row uses them, so all labels start flush.
        let checks = self
            .entries
            .iter()
            .any(|e| matches!(e, MenuEntry::Item { checked: Some(_), .. } | MenuEntry::Submenu { checked: true, .. }));
        let dots = self.entries.iter().any(|e| matches!(e, MenuEntry::Item { dot: Some(_), .. }));
        let limit = window.viewport_size().height - px(2.0 * WINDOW_MARGIN);
        let mut list = div()
            .id("menu")
            .track_focus(&self.focus)
            .key_context("Menu")
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.sub.is_none() {
                    cx.emit(MenuEvent::Dismissed)
                }
            }))
            .occlude()
            .flex()
            .flex_col()
            .min_w(self.min_width)
            .p(px(4.0))
            .rounded(px(m::RADIUS_OVERLAY as f32))
            .bg(p.popup)
            .border_1()
            .border_color(mix(p.divider, p.text, 0.2))
            .shadow_lg()
            .text_color(p.text)
            .text_size(px(m::FONT_BODY))
            .on_hover(cx.listener(|this, over: &bool, _, _| this.pointer_inside = *over))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.release_chooses = false))
            .max_h(self.max_height.map_or(limit, |h| h.min(limit)))
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        let entries = Rc::clone(&self.entries);
        for (i, entry) in entries.iter().enumerate() {
            list = list.child(self.entry(i, entry, (checks, dots), p, cx));
        }
        list
    }
}

impl PopupMenu {
    fn entry(
        &self,
        i: usize,
        entry: &MenuEntry,
        (checks, dots): (bool, bool),
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hovered = self.hovered == Some(i);
        let row = |label: SharedString,
                   right: Option<SharedString>,
                   check: Option<bool>,
                   enabled: bool,
                   dot: Option<Rgba>,
                   (bold, indent, current, partial): (bool, bool, bool, bool)| {
            div()
                .id(i)
                .relative()
                .flex()
                .items_center()
                .h(px(m::MENU_ITEM_HEIGHT))
                .px(px(8.0))
                .when(indent, |d| d.pl(px(8.0 + m::MENU_INDENT)))
                .gap(px(8.0))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .when(current, |d| {
                    d.bg(mix(p.popup, p.text, 0.05)).child(
                        div().absolute().left_0().top(px(6.0)).bottom(px(6.0)).w(px(3.0)).rounded(px(1.5)).bg(p.accent),
                    )
                })
                .when(hovered && enabled, |d| d.bg(mix(p.popup, p.text, 0.08)))
                .when(!enabled, |d| d.text_color(p.text_tertiary))
                .when(checks, |d| {
                    let mark = match check {
                        Some(true) => "✓",
                        _ if partial => "–",
                        _ => "",
                    };
                    d.child(div().flex_none().w(px(14.0)).child(mark))
                })
                .when(dots, |d| d.child(div().flex_none().size(px(10.0)).rounded_full().when_some(dot, |d, c| d.bg(c))))
                .child(
                    div()
                        .flex_1()
                        .whitespace_nowrap()
                        .when(bold, |d| d.font_weight(FontWeight::BOLD))
                        .when(current, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .child(label),
                )
                .children(right.map(|r| div().pl(px(24.0)).text_color(p.text_secondary).child(r)))
        };
        match entry {
            MenuEntry::Separator => div().h(px(1.0)).my(px(4.0)).mx(px(4.0)).bg(p.divider).into_any_element(),
            MenuEntry::Header { label, color } => header(label.clone(), *color, i > 0, p),
            MenuEntry::Item {
                label,
                shortcut,
                checked,
                partial,
                enabled,
                dot,
                middle,
                bold,
                tooltip,
                indent,
                current,
                ..
            } => {
                let (middle, tooltip) = (middle.clone(), tooltip.clone());
                let flags = (*bold, *indent, *current, *partial);
                row(label.clone(), shortcut.clone(), *checked, *enabled, *dot, flags)
                    .on_hover(cx.listener(move |this, over: &bool, window, cx| {
                        if *over {
                            this.hover(i, window, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| this.choose(i, window, cx)))
                    // The press that opened the menu held down: its release here chooses (it is no click here).
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            if std::mem::take(&mut this.release_chooses) {
                                this.choose(i, window, cx);
                            }
                        }),
                    )
                    .when_some(tooltip, |d, tip| d.tooltip(crate::widgets::Tooltip::text(tip)))
                    .when_some(middle, |d, middle| {
                        d.on_mouse_up(
                            MouseButton::Middle,
                            cx.listener(move |_, _, window, cx| {
                                cx.emit(MenuEvent::Dismissed);
                                middle(window, cx);
                            }),
                        )
                    })
                    .into_any_element()
            }
            MenuEntry::Submenu { label, checked, .. } => {
                let sub = self.sub.as_ref().filter(|(s, _)| *s == i).map(|(_, menu)| menu.clone());
                row(label.clone(), Some("›".into()), Some(*checked), true, None, (false, false, false, false))
                    .relative()
                    .on_hover(cx.listener(move |this, over: &bool, window, cx| {
                        if *over {
                            this.hover(i, window, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| this.open_sub(i, window, cx)),
                    )
                    .children(sub.map(|menu| {
                        // Anchored left of this menu and pushed past its right edge; without room on the right the
                        // anchor switches sides and the submenu opens to the left instead of covering this menu.
                        let width = self.scroll.bounds().size.width;
                        let sub = anchored().offset(gpui::point(width + px(2.0), px(0.0))).child(menu);
                        div().absolute().top(px(-4.0)).left(px(-6.0)).child(deferred(sub).with_priority(2))
                    }))
                    .into_any_element()
            }
        }
    }
}

/// A header row: the label on a chip in `color` (tab groups), else in small secondary text; `gap`: space above it.
fn header(label: SharedString, color: Option<Rgba>, gap: bool, p: &Palette) -> AnyElement {
    let title = match color {
        Some(c) => {
            // Dark text on light colors (yellow), white on the others – like the group chips of the tab bar.
            let luma = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
            let text: Rgba = if luma > 0.65 { gpui::rgb(0x1A1A1A) } else { gpui::white().into() };
            div()
                .flex()
                .items_center()
                .h(px(m::GROUP_CHIP_HEIGHT))
                .px(px(m::GROUP_CHIP_PAD))
                .rounded_full()
                .bg(c)
                .text_color(text)
                .text_size(px(m::FONT_SMALL))
                .whitespace_nowrap()
                .child(label)
        }
        None => div().text_color(p.text_secondary).text_size(px(m::FONT_SMALL)).whitespace_nowrap().child(label),
    };
    div()
        .flex()
        .items_center()
        .h(px(m::MENU_ITEM_HEIGHT))
        .px(px(4.0))
        .when(gap, |d| d.mt(px(4.0)))
        .child(title)
        .into_any_element()
}

/// Shows `menu` at window position `at` above everything else (snapped into the window).
pub fn overlay(menu: &Entity<PopupMenu>, at: Point<Pixels>) -> impl IntoElement {
    deferred(anchored().position(at).snap_to_window_with_margin(px(WINDOW_MARGIN)).child(menu.clone())).with_priority(1)
}
