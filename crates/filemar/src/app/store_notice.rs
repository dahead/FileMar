//! The cards that tell at the start that a stored file (settings, session, tag index) could not be read in full and
//! defaults are in use: at the bottom of the file list like the cards of the file operations, in every window, each
//! until the user closes it.

use crate::app_state::notices::StoreNotices;
use crate::ops::look::{self, Icon};
use crate::widgets::Tooltip;
use filemar_i18n::t;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{AnyElement, App, IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px};

/// One card per open store notice, oldest first.
pub(super) fn cards(p: &'static Palette, cx: &App) -> Vec<AnyElement> {
    let notices = StoreNotices::get(cx);
    notices
        .iter()
        .enumerate()
        .map(|(i, notice)| {
            let store = notice.file;
            let close = look::icon_button(("store-notice-close", i), Icon::Close, p)
                .tooltip(Tooltip::text(t("common.close")))
                .on_click(move |_, _, cx| StoreNotices::close(store, cx));
            let title = div().flex_1().min_w_0().truncate().child(notice.title.clone());
            let header = div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(look::icon_cell(Icon::Warning, Tone::Warning.color(p)))
                .child(title)
                .child(close);
            let text = div().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(notice.text.clone());
            look::card(p).child(header).child(look::indented().child(text)).into_any_element()
        })
        .collect()
}
