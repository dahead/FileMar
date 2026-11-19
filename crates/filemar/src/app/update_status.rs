//! The update's entry in the status bar: shown only while an update is available, downloading or ready; a click
//! opens the about page of the settings, which shows the update.

use super::Root;
use crate::prefs::Page;
use crate::shared::Shared;
use crate::theme::Palette;
use crate::update::Phase;
use crate::widgets::Tooltip;
use filemar_core::i18n::t;
use filemar_core::tf;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, div, px,
};

impl Root {
    /// The entry, or `None` while there is nothing to tell.
    pub(super) fn update_status(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let text = match &Shared::get(cx).update.state().phase {
            Phase::Available(release) => tf!("update.update_available", release.version),
            Phase::Downloading { done, total, .. } if *total > 0 => {
                tf!("update.downloading_percent", (*done * 100 / *total).min(100))
            }
            Phase::Downloading { .. } => t("update.downloading").to_owned(),
            Phase::Ready { .. } => t("update.restart_update").to_owned(),
            _ => return None,
        };
        let entry = div()
            .id("update_status")
            .flex_none()
            .px(px(6.0))
            .rounded(px(crate::theme::metrics::RADIUS_CONTROL as f32))
            .text_color(p.accent)
            .cursor_pointer()
            .hover(|s| s.underline())
            .tooltip(Tooltip::text(t("update.show_update_settings")))
            .on_click(cx.listener(|root, _, window, cx| root.open_settings(Page::About, window, cx)))
            .child(text);
        Some(entry.into_any_element())
    }
}
