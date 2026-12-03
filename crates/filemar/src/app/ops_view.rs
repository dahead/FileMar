//! The file operations' entry at the right end of the status bar: summary and overall progress; a click shows the
//! jobs view. The cards, the dialogs and the message are the transfers part's.

use super::Root;
use super::workspace;
use super::workspace::Workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::ops::{Operations, progress};
use crate::widgets::Tooltip;
use filemar_core::settings::ReduceMotion;
use filemar_i18n::t;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

/// Whether "Reduce motion" is on (progress bars stand still).
pub(super) fn reduced_motion(cx: &App) -> bool {
    SettingsStore::read(cx).appearance.reduce_motion == ReduceMotion::On
}

/// While operations run (or finished with errors): their summary (`2 operations · 28 %`) and overall progress
/// for the right end of the status bar; a click shows the cards again.
pub(super) fn ops_status(p: &Palette, cx: &mut Context<Root>) -> Option<AnyElement> {
    let ops = Operations::get(cx);
    let active = ops.tasks().active_count();
    if active == 0 && ops.tasks().error_count() == 0 {
        return None;
    }
    let color = if ops.tasks().any_conflict() || active == 0 { Tone::Warning.color(p) } else { p.text_secondary };
    let summary = div()
        .id("ops-status")
        .flex()
        .items_center()
        .gap(px(8.0))
        .max_w(px(m::OPS_STATUS_MAX_WIDTH + m::OPS_STATUS_BAR_WIDTH))
        .cursor_pointer()
        .tooltip(Tooltip::text(t("jobs.show_all_tip")))
        .on_click(cx.listener(|root, _, window, cx| root.with_part(workspace::at, window, cx, Workspace::show_jobs)))
        .child(div().min_w_0().truncate().text_color(color).child(ops.tasks().summary()));
    let summary = if active > 0 {
        let bar = progress::bar(ops.tasks().total_glide(), ops.tasks().is_indeterminate(), 4.0, p, reduced_motion(cx));
        summary.child(div().flex_none().w(px(m::OPS_STATUS_BAR_WIDTH)).child(bar))
    } else {
        summary
    };
    Some(summary.into_any_element())
}
