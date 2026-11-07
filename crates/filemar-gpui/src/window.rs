//! The root view of one window: the file list and the status bar. Tabs, navigation bar, sidebar and the
//! command bar follow in later stages of the port.

use crate::list::FileList;
use crate::theme::{self, metrics as m};
use filemar_core::i18n::t;
use filemar_core::settings::{Settings, Theme};
use filemar_platform::Platform;
use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Window, div,
    px,
};
use std::path::PathBuf;

pub struct Root {
    list: Entity<FileList>,
    theme: Theme,
    font: Option<SharedString>,
}

impl Root {
    pub fn new(
        platform: &'static dyn Platform,
        settings: &Settings,
        font: Option<String>,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let list = cx.new(|cx| {
            let mut list = FileList::new(platform, settings, cx);
            list.navigate(folder, cx);
            list
        });
        // The status bar shows the list's counts: re-render when it changes.
        cx.observe(&list, |_, _, cx| cx.notify()).detach();
        let focus = list.read(cx).focus_handle().clone();
        window.focus(&focus, cx);
        Root { list, theme: settings.theme, font: font.map(SharedString::from) }
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(self.theme, window);
        let list = self.list.read(cx);
        let mut status = filemar_core::tf!("{} items", list.shown_count());
        if list.selected_count() > 0 {
            status.push_str("  |  ");
            status.push_str(&list.selected_count().to_string());
            status.push_str(t(" selected"));
        }
        if list.is_loading() {
            status.push_str("  |  ");
            status.push_str(t("Loading …"));
        }
        window.set_window_title(&format!("{} – filemar", list.folder().display()));
        let mut root = div().size_full().flex().flex_col().bg(p.window).text_color(p.text);
        if let Some(font) = &self.font {
            root = root.font_family(font.clone());
        }
        root.child(div().flex_1().min_h_0().child(self.list.clone())).child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(m::STATUS_BAR_HEIGHT))
                .px(px(m::CELL_PAD * 1.5))
                .bg(p.layer)
                .border_t_1()
                .border_color(p.divider)
                .text_size(px(m::FONT_SMALL))
                .text_color(p.text_secondary)
                .child(status),
        )
    }
}
