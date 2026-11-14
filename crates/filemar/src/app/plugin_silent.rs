//! The bars for plugins that do not answer the heartbeat (and for the plugin host as a whole): each says who does
//! not respond and lets the user wait on or give up. Nothing is ended without the user's word; the bar goes by
//! itself when the plugin answers again. Every window shows them, below the bars at its top; filemar stays usable.

use super::Root;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::button;
use filemar_core::i18n::t;
use filemar_core::tf;
use gpui::{
    AnyElement, BorrowAppContext as _, Context, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, div, px,
};

impl Root {
    /// One bar per plugin that does not respond.
    pub(super) fn plugin_silent_bars(&self, p: &'static Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let plugins = &Shared::get(cx).plugins;
        let silent: Vec<(Option<String>, String)> = plugins
            .silent
            .iter()
            .map(|who| match who {
                Some(id) => (who.clone(), tf!("The plugin “{}” is not responding.", plugins.name(id))),
                None => (None, t("The plugins are not responding.").to_owned()),
            })
            .collect();
        let bars = silent.into_iter().enumerate().map(|(index, (who, text))| {
            let give_up = if who.is_some() { t("Turn off") } else { t("Restart plugins") };
            let answer = |wait: bool, who: Option<String>| {
                cx.listener(move |_, _, _, cx| {
                    cx.update_global::<Shared, _>(|s, _| s.plugins.answer_silent(who.as_deref(), wait));
                    cx.refresh_windows();
                })
            };
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(6.0))
                .bg(mix(p.layer, crate::list::ERROR, 0.14))
                .border_b_1()
                .border_color(p.divider)
                .text_size(px(m::FONT_BODY))
                .child(div().flex_1().min_w_0().truncate().child(text))
                .child(button(("plugin-silent-wait", index), t("Wait"), p).on_click(answer(true, who.clone())))
                .child(button(("plugin-silent-off", index), give_up, p).on_click(answer(false, who)))
                .into_any_element()
        });
        bars.collect()
    }
}
