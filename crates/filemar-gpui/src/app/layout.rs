//! The window's layout, like the egui app: title bar with the tabs, menu bar, navigation bar, command bar, the
//! content row (navigation pane, the active tab's list with its shells, preview pane) and the status bar; popup
//! menus, the palette, dialogs, quick look, file operations, the dragged tab and the frame's resize handles on
//! top. Full screen with the current tab only (Shift+F11) shows the content row alone.

use super::Root;
use crate::shared::Shared;
use crate::theme::{self, Palette, metrics as m};
use crate::widgets::menu;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Render,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bench_frame = crate::bench::frame::begin();
        self.sync_chrome(window, cx);
        crate::drop::begin_frame();
        let settings = &Shared::get(cx).settings;
        let p = theme::palette(settings.theme, window);
        let (show_sidebar, show_status) = (settings.show_sidebar, settings.show_status_bar);
        let bars = !self.chrome.tab_only;
        let content: AnyElement = match self.active_list() {
            Some(list) => list.into_any_element(),
            None => div().into_any_element(),
        };
        self.sync_previews(window, cx);
        let content = self.tab_area(content, p, window, cx);
        let mut root = div()
            .id("root")
            .track_focus(&self.focus)
            .key_context("Window")
            .on_key_down(cx.listener(Self::key_down))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .on_drag_move(cx.listener(Self::file_drag_moved))
            .capture_key_down(cx.listener(|root, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" && root.cancel_drag(cx) {
                    cx.stop_propagation();
                    return;
                }
                root.quick_look_key(e, window, cx);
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
                .children(super::menu_bar::slot(self, p, window, cx))
                .child(self.nav_bar(p, window, cx))
                .child(self.command_bar(p, window, cx));
        }
        let mut row = div().flex().flex_row().flex_1().min_h_0();
        if bars && show_sidebar {
            row = row.child(self.sidebar_pane(p, window, cx));
        }
        row = row.child(div().flex_1().min_w_0().h_full().bg(p.content).child(content));
        if bars {
            row = row.children(self.preview_pane_element());
        }
        root = root.child(row);
        if bars && show_status {
            root = root.child(self.status_bar(p, window, cx));
        }
        let root = root
            .children(self.ops_layers(p, window, cx))
            .child(self.quick_look_element())
            .children(self.palette.as_ref().map(|(palette, _)| super::palette::overlay(palette, window)))
            .children(self.menu.as_ref().map(|(menu, at, _)| menu::overlay(menu, *at)))
            .children(self.dialog_overlay(p, cx))
            .children(self.drag_ghost(p, cx))
            .children(self.overlay(p, cx))
            .children(self.window_border(p, window, cx))
            .children(self.resize_edges(window))
            .children(self.pointer_tracker(cx));
        crate::bench::frame::timed(bench_frame, root, window, || self.bench_list_state(cx))
    }
}

impl Root {
    fn status_bar(&self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut status = String::new();
        let mut message = None;
        if let Some(list) = self.active_list() {
            let text = list.read(cx).status_text();
            status = text.main;
            message = text.message;
        }
        let bar = div()
            .id("status_bar")
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(px(m::STATUS_BAR_HEIGHT))
            .px(px(12.0))
            .gap(px(16.0))
            .bg(p.layer)
            .border_t_1()
            .border_color(p.divider)
            .text_size(px(m::FONT_SMALL))
            .text_color(p.text_secondary)
            .on_mouse_down(MouseButton::Right, cx.listener(|_, _, _, _| {}))
            .child(status)
            .children(self.ops_status(p, window, cx))
            .children(message.map(|(text, error)| div().when(error, |d| d.text_color(crate::list::ERROR)).child(text)));
        self.move_handle(bar, window, cx).children(self.resize_grip(p, window))
    }
}
