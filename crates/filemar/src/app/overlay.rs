//! The tab bar's small dialogs over the window: naming a group, and "Close 5 tabs?" (asked when closing many tabs
//! at once while `confirm_close_tabs` is on). Both are modal: a dimmed backdrop catches the pointer.

use super::Root;
use super::frame;
use super::frame::{Frame, Overlay};
use super::tab_actions::CloseAnswer;
use crate::tabs::group_name::dialog_card;
use crate::widgets;
use filemar_core::keys::Key;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Rgba,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

/// The frame's open dialog over the window, with a backdrop that catches the pointer.
pub(super) fn render(frame: &Frame, p: &'static Palette, cx: &mut Context<Root>) -> Option<AnyElement> {
    let content: AnyElement = match frame.overlay()? {
        Overlay::GroupName(dialog, _) => dialog.clone().into_any_element(),
        Overlay::ConfirmClose(ids, _) => confirm_close_card(frame, ids.len(), p, cx),
    };
    // Tab moves through the overlay's own fields and buttons only.
    let backdrop = widgets::focus::dialog_keys(frame.overlay_trap(), div().id("overlay"))
        .occlude()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.3 })
        .child(content);
    Some(widgets::modal::layer().deferred(backdrop).into_any_element())
}

fn confirm_close_card(frame: &Frame, count: usize, p: &'static Palette, cx: &mut Context<Root>) -> AnyElement {
    let reopen = crate::commands::keymap::shortcut_label(crate::commands::Cmd::ReopenClosedTab, cx);
    let hint = match reopen {
        Some(keys) => tf!("app.closed_tabs_reopen_hint_key", keys),
        None => t("app.closed_tabs_reopen_hint").to_owned(),
    };
    dialog_card(p)
        .id("confirm_close")
        .track_focus(frame.overlay_focus())
        .on_key_down(cx.listener(|root, e: &KeyDownEvent, window, cx| match Key::of(&e.keystroke) {
            Some(Key::Enter) if !widgets::focus::on_button(window) => {
                root.with_part(frame::at, window, cx, |f, wcx| f.confirm_close(CloseAnswer::Close, wcx))
            }
            Some(Key::Escape) => {
                root.with_part(frame::at, window, cx, |f, wcx| f.confirm_close(CloseAnswer::Keep, wcx))
            }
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
                .child(widgets::primary_button("confirm_close_yes", tf!("app.close_tabs", count), p).on_click(
                    cx.listener(|root, _, window, cx| {
                        root.with_part(frame::at, window, cx, |f, wcx| f.confirm_close(CloseAnswer::Close, wcx))
                    }),
                ))
                .child(widgets::button("confirm_close_no", t("common.cancel"), p).on_click(cx.listener(
                    |root, _, window, cx| {
                        root.with_part(frame::at, window, cx, |f, wcx| f.confirm_close(CloseAnswer::Keep, wcx))
                    },
                ))),
        )
        .into_any_element()
}
