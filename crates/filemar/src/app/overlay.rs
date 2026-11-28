//! The tab bar's small dialogs over the window: naming a group, and "Close 5 tabs?" (asked when closing many tabs
//! at once while `confirm_close_tabs` is on). Both are modal: a dimmed backdrop catches the pointer.

use super::Root;
use super::chrome::Overlay;
use crate::commands::key::Key;
use crate::tabs::group_name::dialog_card;
use crate::theme::{Palette, metrics as m};
use crate::widgets;
use filemar_core::i18n::t;
use filemar_core::tf;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Rgba,
    StatefulInteractiveElement as _, Styled as _, deferred, div, px,
};

impl Root {
    pub(super) fn overlay(&self, p: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let content: AnyElement = match self.chrome.overlay.as_ref()? {
            Overlay::GroupName(dialog, _) => dialog.clone().into_any_element(),
            Overlay::ConfirmClose(ids, _) => self.confirm_close_card(ids.len(), p, cx),
        };
        // Tab moves through the overlay's own fields and buttons only.
        let backdrop = widgets::focus::dialog_keys(div().id("overlay"))
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.3 })
            .child(content);
        Some(deferred(backdrop).with_priority(2).into_any_element())
    }

    fn confirm_close_card(&self, count: usize, p: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let reopen = crate::commands::Command::get(crate::commands::Cmd::ReopenClosedTab).shortcut_label(cx);
        let hint = match reopen {
            Some(keys) => tf!("app.closed_tabs_reopen_hint_key", keys),
            None => t("app.closed_tabs_reopen_hint").to_owned(),
        };
        dialog_card(p)
            .id("confirm_close")
            .track_focus(&self.chrome.overlay_focus)
            .on_key_down(cx.listener(|root, e: &KeyDownEvent, window, cx| match Key::of(&e.keystroke) {
                Some(Key::Enter) if !widgets::focus::on_button(window) => root.confirm_close(true, window, cx),
                Some(Key::Escape) => root.confirm_close(false, window, cx),
                _ => {}
            }))
            .child(
                div()
                    .text_size(px(m::FONT_HEADING))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tf!("app.close_tabs_confirm", count)),
            )
            .child(div().mt(px(6.0)).text_color(p.text_secondary).child(hint))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .mt(px(16.0))
                    .child(
                        widgets::primary_button("confirm_close_yes", tf!("app.close_tabs", count), p)
                            .on_click(cx.listener(|root, _, window, cx| root.confirm_close(true, window, cx))),
                    )
                    .child(
                        widgets::button("confirm_close_no", t("common.cancel"), p)
                            .on_click(cx.listener(|root, _, window, cx| root.confirm_close(false, window, cx))),
                    ),
            )
            .into_any_element()
    }
}
