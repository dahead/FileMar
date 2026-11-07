//! The window's layout: title bar (tabs), navigation bar, content (the active tab's list) and status bar, with the
//! open popup menu on top. Each bar is ported in its own stage; the simple versions here keep the app usable.

use super::Root;
use crate::shared::Shared;
use crate::theme::{self, Palette, metrics as m, mix};
use crate::widgets::menu;
use filemar_core::i18n::t;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(Shared::get(cx).settings.theme, window);
        let title = self.tabs.active_tab().path.display().to_string();
        window.set_window_title(&format!("{title} – filemar"));
        crate::drop::begin_frame();
        let content: AnyElement = match self.active_list() {
            Some(list) => list.into_any_element(),
            None => div().into_any_element(),
        };
        self.sync_previews(window, cx);
        let content = self.tab_area(content, p, window, cx);
        div()
            .id("root")
            .track_focus(&self.focus)
            .key_context("Window")
            .on_key_down(cx.listener(Self::key_down))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .on_drag_move(cx.listener(Self::file_drag_moved))
            .capture_key_down(cx.listener(Self::quick_look_key))
            .size_full()
            .flex()
            .flex_col()
            .bg(p.window)
            .text_color(p.text)
            .text_size(px(m::FONT_BODY))
            .when_some(self.font.clone(), |d, font| d.font_family(font))
            .child(self.tab_strip(p, cx))
            .children(super::menu_bar::slot(self, p, window, cx))
            .child(self.nav_strip(&title, p))
            .child(self.command_bar(p, window, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(div().flex_1().min_w_0().bg(p.content).child(content))
                    .children(self.preview_pane_element()),
            )
            .child(self.status_bar(p, window, cx))
            .children(self.ops_layers(p, window, cx))
            .child(self.quick_look_element())
            .children(self.palette.as_ref().map(|(palette, _)| super::palette::overlay(palette, window)))
            .children(self.menu.as_ref().map(|(menu, at, _)| menu::overlay(menu, *at)))
            .children(self.dialog_overlay(p, cx))
    }
}

impl Root {
    fn tab_strip(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut strip = div().flex().flex_none().items_end().h(px(m::TITLE_BAR_HEIGHT)).px(px(8.0)).gap(px(2.0));
        for (i, tab) in self.tabs.tabs.iter().enumerate() {
            let active = i == self.tabs.active;
            strip = strip.child(
                div()
                    .id(("tab", tab.id))
                    .flex()
                    .items_center()
                    .h(px(m::TITLE_BAR_HEIGHT - 6.0))
                    .px(px(12.0))
                    .max_w(px(220.0))
                    .rounded_t(px(m::RADIUS_OVERLAY as f32))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .when(active, |d| d.bg(p.layer))
                    .when(!active, |d| d.hover(|s| s.bg(mix(p.window, p.text, 0.06))))
                    .on_click(cx.listener(move |root, _, window, cx| root.activate_tab(i, window, cx)))
                    .child(tab.title().into_owned()),
            );
        }
        strip
    }

    fn nav_strip(&self, title: &str, p: &Palette) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(m::NAV_BAR_HEIGHT))
            .px(px(12.0))
            .bg(p.layer)
            .border_b_1()
            .border_color(p.divider)
            .child(title.to_owned())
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
        div()
            .id("status_bar")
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
            .gap(px(16.0))
            .child(status)
            .children(self.ops_status(p, window, cx))
    }
}
