//! A conflict inside its operation's card, calm and neutral: one sentence (`“Report.txt” already exists in
//! “Archive”`), the new and the existing file side by side in two small panels (size and date; `newer` / `larger` as
//! small accent tags), for files of the same size a link that compares the contents byte by byte on a worker, and
//! the decision: Replace (the default button), Skip, Keep both, and "For all remaining conflicts".

use super::look;
use super::task_conflicts::{Compare, PendingConflict};
use super::{Operations, Task};
use crate::widgets::{Tooltip, checkbox};
use filemar_fs::compare::ByteVerdict;
use filemar_fs::listing::ItemMeta;
use filemar_fs::transfer::JobId;
use filemar_fs::transfer::Resolution;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::format;
use filemar_ui_base::surface::{Ground, Role, Surfaced as _};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, BorrowAppContext as _, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};
use std::path::Path;

pub(crate) fn view(id: JobId, pending: &PendingConflict, p: &Palette) -> AnyElement {
    let c = pending.conflict();
    let name = c.target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let folder = c.target.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
    let sentence = match &folder {
        Some(f) => tf!("ops.already_exists", name, f),
        None => tf!("common.x_already_exists", name),
    };
    let (src, dst) = (c.source_meta, c.target_meta);
    let sides = div()
        .flex()
        .gap(px(12.0))
        .text_size(px(m::FONT_SMALL))
        .child(side(("conflict-new", id.get()), t("common.new"), &c.source, src, dst, p))
        .child(side(("conflict-existing", id.get()), t("ops.existing"), &c.target, dst, src, p));
    // A decision is for the conflict these buttons show. The next one appears at the same place at once: the
    // second click of a double click, or a click arriving after it, must not answer it unseen.
    let shown = std::sync::Arc::new(c.target.clone());
    let decide = move |resolution: Resolution| {
        let shown = shown.clone();
        move |e: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut gpui::App| {
            if e.click_count() > 1 {
                return;
            }
            super::with_task(id, cx, |task: &mut Task| {
                if task.conflicts().pending().is_some_and(|c| c.conflict().target == *shown) {
                    task.decide(resolution);
                }
            })
        }
    };
    let both = t("ops.keep_existing_file_save");
    let all = checkbox(("conflict-all", id.get()), pending.for_all(), t("ops.all_remaining_conflicts"), p)
        .passive()
        .on_click(move |_, _, cx| {
            super::with_task(id, cx, |task| {
                if let Some(c) = task.conflicts_mut().pending_mut() {
                    c.toggle_for_all();
                }
            })
        });
    let actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.0))
        .child(
            look::button(("conflict-replace", id.get()), t("ops.replace"), true, p)
                .tooltip(Tooltip::text(t("ops.overwrite_existing_file")))
                .on_click(decide(Resolution::Replace)),
        )
        .child(
            look::button(("conflict-skip", id.get()), t("ops.skip"), false, p)
                .tooltip(Tooltip::text(t("ops.keep_existing_file_do")))
                .on_click(decide(Resolution::Skip)),
        )
        .child(
            look::button(("conflict-both", id.get()), t("ops.keep_both"), false, p)
                .tooltip(Tooltip::text(both))
                .on_click(decide(Resolution::KeepBoth)),
        )
        .child(div().ml(px(10.0)).text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(all));
    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(div().truncate().child(sentence))
        .child(sides)
        // Comparing contents reads both files byte by byte: only on this computer.
        .when(c.same_size() && c.contents_comparable(), |d| d.child(same_size(id, pending, p)))
        .child(actions)
        .into_any_element()
}

/// One side of a conflict in its small panel: label, size and date; the full path in the tooltip.
fn side(
    id: (&'static str, u64),
    label: &str,
    path: &Path,
    meta: ItemMeta,
    other: ItemMeta,
    p: &Palette,
) -> impl IntoElement {
    let (mut size, mut bytes, mut date) = (String::new(), String::new(), String::new());
    format::size_human(meta.size, &mut size);
    format::thousands(meta.size, &mut bytes);
    format::date(meta.modified, &mut date);
    let tip = format!("{}\n{}", path.display(), tf!("ops.bytes", bytes));
    div()
        .id(id)
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .px(px(10.0))
        .py(px(8.0))
        .rounded(px(6.0))
        .surface(Role::Tile(Ground::Popup), p)
        .tooltip(Tooltip::text(tip))
        .child(div().text_color(p.text_secondary).child(label.to_owned()))
        .child(
            div()
                .flex()
                .items_center()
                .child(size)
                .when(meta.size > other.size, |d| d.child(look::tag(t("ops.larger"), p))),
        )
        .child(
            div()
                .flex()
                .items_center()
                .child(date)
                .when(meta.modified > other.modified, |d| d.child(look::tag(t("ops.newer"), p))),
        )
}

/// "Both 38.2 MB · Compare contents", then the result in plain words.
fn same_size(id: JobId, pending: &PendingConflict, p: &Palette) -> impl IntoElement {
    let mut size = String::new();
    format::size_human(pending.conflict().source_meta.size, &mut size);
    let row = look::sub(p).child(tf!("ops.both", size)).child("·");
    match pending.compare() {
        Compare::None => row.child(
            look::link(("conflict-compare", id.get()), t("ops.compare_contents"), p)
                .tooltip(Tooltip::text(t("ops.compare_both_files_byte")))
                .on_click(move |_, _, cx| {
                    cx.update_global::<Operations, _>(|ops, _| {
                        let wake = ops.wake().clone();
                        let task = ops.tasks_mut().iter_mut().find(|t| t.id() == id);
                        if let Some(c) = task.and_then(|t| t.conflicts_mut().pending_mut()) {
                            c.start_compare(&wake);
                        }
                        // The poll task runs while the comparison does.
                        let _ = wake.unbounded_send(());
                    })
                }),
        ),
        // Stopped only when the conflict was answered: no longer shown.
        Compare::Running(..) | Compare::Done(ByteVerdict::Stopped) => row.child(t("ops.comparing")),
        Compare::Done(ByteVerdict::Same) => row.child(div().text_color(p.text).child(t("ops.identical_content"))),
        Compare::Done(ByteVerdict::Differs) => row.child(div().text_color(p.text).child(t("ops.different_content"))),
        Compare::Done(ByteVerdict::Unreadable(e)) => row.child(tf!("ops.cannot_compare", e)),
        Compare::Lost => row.child(t("ops.comparison_failed")),
    }
}
