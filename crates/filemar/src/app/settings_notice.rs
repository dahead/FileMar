//! The card that tells at the start that the settings file could not be read (in full) and the defaults are in use:
//! at the bottom of the file list like the cards of the file operations, in every window, until the user closes it.

use super::Root;
use crate::ops::look::{self, Icon};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use crate::widgets::Tooltip;
use filemar_core::i18n::t;
use gpui::{
    AnyElement, App, BorrowAppContext as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, div, px,
};

impl Root {
    /// The card while the settings notice is open; `None` otherwise.
    pub(super) fn settings_notice_card(p: &'static Palette, cx: &App) -> Option<AnyElement> {
        let notice = Shared::get(cx).settings_notice.as_ref()?;
        let close = look::icon_button("settings-notice-close", Icon::Close, p)
            .tooltip(Tooltip::text(t("common.close")))
            .on_click(|_, _, cx| {
                cx.update_global::<Shared, _>(|s, _| s.settings_notice = None);
                cx.refresh_windows();
            });
        let title = div().flex_1().min_w_0().truncate().child(notice.title.clone());
        let header = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(look::icon_cell(Icon::Warning, look::warn(p)))
            .child(title)
            .child(close);
        let text = div().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(notice.text.clone());
        Some(look::card(p).child(header).child(look::indented().child(text)).into_any_element())
    }
}
