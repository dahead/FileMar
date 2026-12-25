//! Small marks on navigation pane icons and the cloud rows' tooltips: an unreachable network location (red cross),
//! an rsync pair that runs (sync arrows in the accent color) or whose last run failed (amber "!").

use crate::sidebar::{PairState, Row, RowKind};
use filemar_core::cloud::SyncOutcome;
use filemar_fs::time::Timestamp;
use filemar_i18n::t;
use filemar_ui_base::theme::Palette;
use filemar_ui_base::theme::Tone;
use gpui::{AnyElement, IntoElement, ParentElement as _, Styled as _, div, px};

/// The red cross of a network location that did not answer.
pub(super) fn unreachable() -> impl IntoElement {
    let red = filemar_ui_base::color::SIGNAL_RED;
    div().absolute().right(px(-2.5)).bottom(px(-2.5)).size(px(9.0)).rounded_full().bg(red).child(
        crate::widgets::pen::icon(9.0, gpui::white(), |p| {
            p.set_width(1.2);
            p.line((-2.0, -2.0), (2.0, 2.0));
            p.line((-2.0, 2.0), (2.0, -2.0));
        }),
    )
}

/// An rsync pair's mark: running, or its last run failed.
pub(super) fn pair_mark(row: &Row, p: &Palette) -> Option<AnyElement> {
    let state = row.pair()?;
    let dot = |color| div().absolute().right(px(-2.5)).bottom(px(-2.5)).size(px(9.0)).rounded_full().bg(color);
    if state.busy {
        let mark = crate::widgets::pen::icon(9.0, gpui::white(), |p| {
            p.set_width(1.1);
            p.polyline(&[(-2.5, 0.5), (-1.5, -2.0), (2.5, -2.0)]);
            p.polyline(&[(2.5, -0.5), (1.5, 2.0), (-2.5, 2.0)]);
        });
        return Some(dot(p.accent).child(mark).into_any_element());
    }
    if state.last.as_ref().is_some_and(|r| matches!(r.outcome, SyncOutcome::Failed(_))) {
        let amber = Tone::Warning.color(p);
        let mark = crate::widgets::pen::icon(9.0, gpui::black(), |p| {
            p.set_width(1.3);
            p.line((0.0, -2.5), (0.0, 0.8));
            p.fill_circle(0.0, 2.4, 0.7);
        });
        return Some(dot(amber).child(mark).into_any_element());
    }
    None
}

/// The tooltip lines of a cloud row: a sync client's provider and account; an rsync pair's two sides, its last run
/// and result. Nothing for any other row.
pub(super) fn cloud_tip(tip: &mut String, row: &Row) {
    match &row.kind {
        RowKind::Cloud { account, .. } => {
            tip.push('\n');
            account_tip(tip, account);
        }
        RowKind::Pair { state, .. } => {
            tip.push('\n');
            pair_tip(tip, state, row.state.dim);
        }
        _ => {}
    }
}

fn account_tip(tip: &mut String, account: &filemar_platform::CloudEntry) {
    tip.push_str(t(account.id.provider().title()));
    if let Some(name) = &account.account {
        tip.push_str(" – ");
        tip.push_str(name);
    }
}

/// `missing`: the pair's folder on this computer is not there.
fn pair_tip(tip: &mut String, state: &PairState, missing: bool) {
    tip.push_str(&state.route.to_string());
    if missing {
        tip.push('\n');
        tip.push_str(t("cloud.local_folder_missing"));
    }
    tip.push('\n');
    if state.busy {
        tip.push_str(t("cloud.sync_running"));
        return;
    }
    match &state.last {
        None => tip.push_str(t("cloud.never_synced")),
        Some(run) => {
            let mut when = String::new();
            filemar_ui_base::format::date_format().write(run.at, Timestamp::now(), &mut when);
            let line = match &run.outcome {
                SyncOutcome::Done => filemar_i18n::tf!("cloud.last_sync_ok", when),
                SyncOutcome::Cancelled => filemar_i18n::tf!("cloud.last_sync_failed", when, t("cloud.sync_cancelled")),
                SyncOutcome::Failed(failure) => filemar_i18n::tf!("cloud.last_sync_failed", when, failure),
            };
            tip.push_str(&line);
        }
    }
}
