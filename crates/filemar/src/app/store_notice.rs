//! The cards that tell at the start that a stored file (settings, session, tag index) could not be read in full and
//! defaults are in use: at the bottom of the file list like the cards of the file operations, in every window, each
//! until the user closes it.

use super::Root;
use crate::ops::look::{self, Icon};
use crate::shared::{Shared, Store};
use crate::theme::{Palette, metrics as m};
use crate::widgets::Tooltip;
use filemar_i18n::t;
use gpui::{AnyElement, App, IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px};

impl Root {
    /// One card per open store notice, oldest first.
    pub(super) fn store_notice_cards(p: &'static Palette, cx: &App) -> Vec<AnyElement> {
        let notices = Shared::get(cx).store_notices();
        notices
            .iter()
            .map(|notice| {
                let store = notice.store;
                let close = look::icon_button(("store-notice-close", close_id(store)), Icon::Close, p)
                    .tooltip(Tooltip::text(t("common.close")))
                    .on_click(move |_, _, cx| Shared::close_store_notice(store, cx));
                let title = div().flex_1().min_w_0().truncate().child(notice.title.clone());
                let header = div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(look::icon_cell(Icon::Warning, look::warn(p)))
                    .child(title)
                    .child(close);
                let text = div().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(notice.text.clone());
                look::card(p).child(header).child(look::indented().child(text)).into_any_element()
            })
            .collect()
    }
}

/// The close button's id within the card stack.
fn close_id(store: Store) -> usize {
    match store {
        Store::Settings => 0,
        Store::Session => 1,
        Store::TagIndex => 2,
    }
}
