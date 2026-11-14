//! The look of a file's tab: a slim bar above the content (the plugin's caption, the outcome of the last save, the
//! caret's line and column, the "Allow editing" switch, Save and "Show in folder") and the content itself – the
//! editor, the plugin's document, or a message while loading, without a plugin or after an error.

use super::{Body, FileView, ViewEvent};
use crate::commands::{Cmd, with_shortcut};
use crate::shared::Shared;
use crate::theme::{self, Palette, metrics as m};
use crate::widgets::Tooltip;
use crate::widgets::controls::{error_color, small_button, switch};
use filemar_core::i18n::t;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

impl FileView {
    fn bar(&self, p: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let mut left = div().flex().flex_1().min_w_0().items_center().gap(px(12.0)).text_size(px(m::FONT_SMALL));
        if !self.caption.is_empty() {
            left = left.child(
                div()
                    .min_w_0()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(p.text_secondary)
                    .child(self.caption.clone()),
            );
        }
        if let Some((note, error)) = &self.note {
            let color = if *error { error_color(p) } else { p.text_secondary };
            left =
                left.child(div().min_w_0().whitespace_nowrap().text_ellipsis().text_color(color).child(note.clone()));
        }
        let mut right = div().flex().flex_none().items_center().gap(px(10.0));
        if let Body::Text(editor) = &self.body {
            let (line, column) = editor.read(cx).caret_position();
            right =
                right.child(div().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(filemar_core::tf!(
                    "Line {}, column {}",
                    line,
                    column
                )));
        }
        if self.can_edit() {
            right = right.child(switch("file_tab_edit", self.editing, t("Allow editing"), p).passive().on_click(
                cx.listener(|view, _, window, cx| {
                    let on = !view.editing;
                    view.set_editing(on, window, cx);
                }),
            ));
        }
        if self.editing {
            right = right.child(
                small_button("file_tab_save", t("Save"), self.can_save(), p)
                    .tooltip(Tooltip::text(with_shortcut(t("Save"), Cmd::Save)))
                    .on_click(cx.listener(|view, _, _, cx| view.save(false, cx))),
            );
        }
        right = right.child(
            small_button("file_tab_folder", t("Show in folder"), true, p)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(ViewEvent::ShowInFolder))),
        );
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(m::FILE_TAB_BAR_HEIGHT))
            .px(px(12.0))
            .gap(px(12.0))
            .border_b_1()
            .border_color(p.divider)
            .child(left)
            .child(right)
            .into_any_element()
    }

    fn content(&self, p: &'static Palette, window: &Window) -> AnyElement {
        match &self.body {
            Body::Loading => crate::preview::spinner(p),
            Body::NoPlugin => crate::preview::message(
                t("No running plugin shows this file. Plugins are turned on in Settings → Plugins."),
                p,
            ),
            Body::Failed(reason) => crate::preview::message(reason.clone(), p),
            Body::Text(editor) => editor.clone().into_any_element(),
            Body::Doc(doc) => {
                div().size_full().px(px(16.0)).py(px(10.0)).child(doc.element(p, window)).into_any_element()
            }
        }
    }
}

impl Render for FileView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(Shared::get(cx).settings.theme, window);
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
        let bar = self.bar(p, cx);
        let content = self.content(p, window);
        div()
            .id("file_tab")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(p.content)
            .text_color(p.text)
            .child(bar)
            .child(div().flex_1().min_h_0().child(content))
    }
}
