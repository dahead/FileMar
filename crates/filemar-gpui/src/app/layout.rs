//! The window's layout, like the egui app: title bar with the tabs, [menu bar], navigation bar, [command bar], the
//! content row (navigation pane, the active tab's list, [preview pane]) and the status bar; popup menus, the
//! dragged tab, dialogs and the frame's resize handles on top. Full screen with the current tab only (Shift+F11)
//! shows the content row alone. The parts in brackets are slots other port stages fill.

use super::Root;
use crate::shared::Shared;
use crate::theme::{self, Palette, metrics as m};
use crate::widgets::menu;
use filemar_core::i18n::t;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Render,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_chrome(window, cx);
        let settings = &Shared::get(cx).settings;
        let p = theme::palette(settings.theme, window);
        let (show_sidebar, show_status) = (settings.show_sidebar, settings.show_status_bar);
        let bars = !self.chrome.tab_only;
        let content: AnyElement = match self.active_list() {
            Some(list) => list.into_any_element(),
            None => div().into_any_element(),
        };
        let mut root = div()
            .id("root")
            .track_focus(&self.focus)
            .key_context("Window")
            .on_key_down(cx.listener(Self::key_down))
            .capture_key_down(cx.listener(|root, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" && root.cancel_drag(cx) {
                    cx.stop_propagation();
                }
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.window)
            .text_color(p.text)
            .text_size(px(m::FONT_BODY))
            .when_some(self.font.clone(), |d, font| d.font_family(font));
        if bars {
            root = root
                .child(self.title_bar(p, window, cx))
                .children(self.menu_bar_slot(window, cx))
                .child(self.nav_bar(p, window, cx))
                .children(self.command_bar_slot(window, cx));
        }
        let mut row = div().flex().flex_row().flex_1().min_h_0();
        if bars && show_sidebar {
            row = row.child(self.sidebar_pane(p, window, cx));
        }
        row = row.child(div().flex_1().min_w_0().h_full().bg(p.content).child(content));
        if bars {
            row = row.children(self.preview_slot(window, cx));
        }
        root = root.child(row);
        if bars && show_status {
            root = root.child(self.status_bar(p, window, cx));
        }
        root.children(self.menu.as_ref().map(|(menu, at, _)| menu::overlay(menu, *at)))
            .children(self.drag_ghost(p, cx))
            .children(self.overlay(p, cx))
            .children(self.window_border(p, window, cx))
            .children(self.resize_edges(window))
            .children(self.pointer_tracker(cx))
    }
}

impl Root {
    /// The menu bar below the title bar (ported with the menus; shown with `always_show_menu` or Alt).
    pub(super) fn menu_bar_slot(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<AnyElement> {
        None
    }

    /// The command bar below the navigation bar (ported with the toolbar).
    pub(super) fn command_bar_slot(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<AnyElement> {
        None
    }

    /// The preview pane right of the list (ported with the preview; shown with `show_preview`).
    pub(super) fn preview_slot(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<AnyElement> {
        None
    }

    fn status_bar(&self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut status = String::new();
        if let Some(list) = self.active_list() {
            let list = list.read(cx);
            status = filemar_core::tf!("{} items", list.shown_count());
            if list.selected_count() > 0 {
                status.push_str("  |  ");
                status.push_str(&list.selected_count().to_string());
                status.push_str(t(" selected"));
            }
            if list.is_loading() {
                status.push_str("  |  ");
                status.push_str(t("Loading …"));
            }
        }
        let bar = div()
            .id("status_bar")
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(px(m::STATUS_BAR_HEIGHT))
            .px(px(12.0))
            .bg(p.layer)
            .border_t_1()
            .border_color(p.divider)
            .text_size(px(m::FONT_SMALL))
            .text_color(p.text_secondary)
            .on_mouse_down(MouseButton::Right, cx.listener(|_, _, _, _| {}))
            .child(status);
        self.move_handle(bar, window, cx).children(self.resize_grip(p, window))
    }
}
