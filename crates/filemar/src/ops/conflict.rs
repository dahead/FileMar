//! A conflict inside its operation's card, calm and neutral: one sentence (`“Report.txt” already exists in
//! “Archive”`), the new and the existing file side by side in two small panels (size and date; `newer` / `larger` as
//! small accent tags), for real files of the same size a link that compares the contents byte by byte on a
//! worker, and the decision: Replace (the default button), Skip, Keep both, Resume where the existing one is a
//! shorter copy that can be continued, and "For all remaining conflicts".

use super::card::with_task;
use super::look;
use super::task::{Compare, PendingConflict};
use super::{Operations, Task};
use crate::list::format;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::{Tooltip, checkbox};
use filemar_core::file_ops::Resolution;
use filemar_core::i18n::t;
use filemar_core::listing::ItemMeta;
use filemar_core::tf;
use gpui::{
    AnyElement, BorrowAppContext as _, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};
use std::path::Path;

pub fn view(id: u64, pending: &PendingConflict, p: &Palette) -> AnyElement {
    let c = &pending.conflict;
    let name = super::spec::file_name(&c.target);
    let folder = match crate::plugins::vfs::facts::container(&c.target) {
        Some(container) => Some(super::spec::file_name(&container)),
        None => c.target.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()),
    };
    let sentence = match &folder {
        Some(f) => tf!("“{}” already exists in “{}”", name, f),
        None => tf!("“{}” already exists", name),
    };
    let (src, dst) = (c.source_meta, c.target_meta);
    let sides = div()
        .flex()
        .gap(px(12.0))
        .text_size(px(m::FONT_SMALL))
        .child(side(("conflict-new", id), t("New"), &c.source, src, dst, p))
        .child(side(("conflict-existing", id), t("Existing"), &c.target, dst, src, p));
    let decide = move |resolution: Resolution| {
        move |_: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut gpui::App| {
            with_task(id, cx, |task: &mut Task| task.decide(resolution))
        }
    };
    let both = t("Keep the existing file and save the new one with a number added, like “name (2).ext”");
    let all = checkbox(("conflict-all", id), pending.for_all, t("For all remaining conflicts"), p).passive().on_click(
        move |_, _, cx| {
            with_task(id, cx, |task| {
                if let Some(c) = &mut task.conflict {
                    c.for_all = !c.for_all;
                }
            })
        },
    );
    let actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.0))
        .child(
            look::button(("conflict-replace", id), t("Replace"), true, p)
                .tooltip(Tooltip::text(t("Overwrite the existing file")))
                .on_click(decide(Resolution::Replace)),
        )
        .child(
            look::button(("conflict-skip", id), t("Skip"), false, p)
                .tooltip(Tooltip::text(t("Keep the existing file, do not copy this one")))
                .on_click(decide(Resolution::Skip)),
        )
        .child(
            look::button(("conflict-both", id), t("Keep both"), false, p)
                .tooltip(Tooltip::text(both))
                .on_click(decide(Resolution::KeepBoth)),
        )
        .when(c.can_resume, |d| {
            d.child(
                look::button(("conflict-resume", id), t("Resume"), false, p)
                    .tooltip(Tooltip::text(t("Continue the existing file where it ends")))
                    .on_click(decide(Resolution::Resume)),
            )
        })
        .child(div().ml(px(10.0)).text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(all));
    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(div().truncate().child(sentence))
        .child(sides)
        .when(c.can_compare(), |d| d.child(same_size(id, pending, p)))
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
    let shown = crate::plugins::vfs::address::display(path).unwrap_or_else(|| path.display().to_string());
    let tip = format!("{}\n{}", shown, tf!("{} bytes", bytes));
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
        .bg(mix(p.popup, p.text, 0.06))
        .tooltip(Tooltip::text(tip))
        .child(div().text_color(p.text_secondary).child(label.to_owned()))
        .child(
            div()
                .flex()
                .items_center()
                .child(size)
                .when(meta.size > other.size, |d| d.child(look::tag(t("larger"), p))),
        )
        .child(
            div()
                .flex()
                .items_center()
                .child(date)
                .when(meta.modified > other.modified, |d| d.child(look::tag(t("newer"), p))),
        )
}

/// "Both 38.2 MB · Compare contents", then the result in plain words.
fn same_size(id: u64, pending: &PendingConflict, p: &Palette) -> impl IntoElement {
    let mut size = String::new();
    format::size_human(pending.conflict.source_meta.size, &mut size);
    let row = look::sub(p).child(tf!("Both {}", size)).child("·");
    match &pending.compare {
        Compare::None => row.child(
            look::link(("conflict-compare", id), t("Compare contents"), p)
                .tooltip(Tooltip::text(t("Compare both files byte by byte")))
                .on_click(move |_, _, cx| {
                    cx.update_global::<Operations, _>(|ops, _| {
                        let wake = ops.wake().clone();
                        if let Some(c) = ops.task_mut(id).and_then(|t| t.conflict.as_mut()) {
                            c.start_compare(&wake);
                        }
                        // The poll task runs while the comparison does.
                        let _ = wake.unbounded_send(());
                    })
                }),
        ),
        Compare::Running(..) => row.child(t("Comparing …")),
        Compare::Done(Ok(true)) => row.child(div().text_color(p.text).child(t("Identical content"))),
        Compare::Done(Ok(false)) => row.child(div().text_color(p.text).child(t("Different content"))),
        Compare::Done(Err(e)) => row.child(tf!("Cannot compare: {}", e)),
    }
}
