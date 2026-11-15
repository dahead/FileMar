//! A conflict inside its operation's card: what is new and what exists, side by side ("larger" / "newer" mark the
//! side that is), the same-size hint with a byte-by-byte content comparison on a worker, and the decision buttons
//! with "Apply to all remaining conflicts".

use super::card::{error, success, warn, with_task};
use super::task::{Compare, PendingConflict};
use super::{Operations, Task};
use crate::list::format;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::{Tooltip, button, checkbox, primary_button};
use filemar_core::file_ops::Resolution;
use filemar_core::i18n::t;
use filemar_core::listing::ItemMeta;
use filemar_core::tf;
use gpui::{
    AnyElement, BorrowAppContext as _, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};
use std::path::Path;

pub fn view(id: u64, pending: &PendingConflict, p: &Palette) -> AnyElement {
    let c = &pending.conflict;
    let name = c.target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let folder = c.target.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
    let title = match &folder {
        Some(f) => tf!("“{}” already exists in “{}”", name, f),
        None => tf!("“{}” already exists", name),
    };
    let (src, dst) = (c.source_meta, c.target_meta);
    let sides = div().flex().gap(px(12.0)).child(side(t("New (source)"), &c.source, src, dst, p)).child(side(
        t("Existing (target)"),
        &c.target,
        dst,
        src,
        p,
    ));
    let decide = move |resolution: Resolution| {
        move |_: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut gpui::App| {
            with_task(id, cx, |task: &mut Task| task.decide(resolution))
        }
    };
    let both = t("Keep the existing file and save the new one with a number added, like “name (2).ext”");
    let actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .child(
            primary_button(("conflict-replace", id), t("Replace"), p)
                .passive()
                .tooltip(Tooltip::text(t("Overwrite the existing file")))
                .on_click(decide(Resolution::Replace)),
        )
        .child(
            button(("conflict-skip", id), t("Skip"), p)
                .passive()
                .tooltip(Tooltip::text(t("Keep the existing file, do not copy this one")))
                .on_click(decide(Resolution::Skip)),
        )
        .child(
            button(("conflict-both", id), t("Keep both"), p)
                .passive()
                .tooltip(Tooltip::text(both))
                .on_click(decide(Resolution::KeepBoth)),
        )
        .child(
            checkbox(("conflict-all", id), pending.for_all, t("Apply to all remaining conflicts"), p)
                .passive()
                .on_click(move |_, _, cx| {
                    with_task(id, cx, |task| {
                        if let Some(c) = &mut task.conflict {
                            c.for_all = !c.for_all;
                        }
                    })
                }),
        );
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .mt(px(4.0))
        .p(px(12.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .bg(mix(p.content, warn(p), 0.12))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(sides)
        .when(c.same_size(), |d| d.child(same_size(id, pending, p)))
        .child(actions)
        .into_any_element()
}

/// One side of a conflict: label, folder, size and date.
fn side(label: &str, path: &Path, meta: ItemMeta, other: ItemMeta, p: &Palette) -> impl IntoElement {
    let folder = path.parent().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let mut size = String::new();
    format::size_human(meta.size, &mut size);
    let mut bytes = String::new();
    format::thousands(meta.size, &mut bytes);
    let mut date = String::new();
    format::date(meta.modified, &mut date);
    let mark = |text: &'static str| div().font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(text));
    let id = gpui::SharedString::from(format!("conflict-side-{}", path.display()));
    let size_id = gpui::SharedString::from(format!("conflict-size-{}", path.display()));
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(div().text_size(px(m::FONT_SMALL)).font_weight(FontWeight::SEMIBOLD).child(label.to_owned()))
        .child(
            div()
                .id(id)
                .truncate()
                .text_size(px(m::FONT_SMALL))
                .text_color(p.text_tertiary)
                .tooltip(Tooltip::text(path.to_string_lossy().into_owned()))
                .child(folder),
        )
        .child(
            div()
                .flex()
                .gap(px(6.0))
                .text_color(p.text_secondary)
                .child(div().id(size_id).tooltip(Tooltip::text(tf!("{} bytes", bytes))).child(size))
                .when(meta.size > other.size, |d| d.child(mark("larger"))),
        )
        .child(
            div()
                .flex()
                .gap(px(6.0))
                .text_color(p.text_secondary)
                .child(date)
                .when(meta.modified > other.modified, |d| d.child(mark("newer"))),
        )
}

/// "Same size (and date)" and the content comparison.
fn same_size(id: u64, pending: &PendingConflict, p: &Palette) -> impl IntoElement {
    let (src, dst) = (pending.conflict.source_meta, pending.conflict.target_meta);
    let same = if src.modified == dst.modified { t("Same size and date") } else { t("Same size") };
    let row =
        div().flex().flex_wrap().items_center().gap(px(8.0)).child(div().font_weight(FontWeight::SEMIBOLD).child(same));
    let strong = |text: String, color| div().font_weight(FontWeight::SEMIBOLD).text_color(color).child(text);
    match &pending.compare {
        Compare::None => row.child(
            button(("conflict-compare", id), t("Compare contents"), p)
                .passive()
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
        Compare::Running(..) => row.child(div().text_color(p.text_secondary).child(t("Comparing …"))),
        Compare::Done(Ok(true)) => row.child(strong(t("Identical content").to_owned(), success(p))),
        Compare::Done(Ok(false)) => row.child(strong(t("Different content").to_owned(), error(p))),
        Compare::Done(Err(e)) => row.child(div().text_color(p.text_secondary).child(tf!("Cannot compare: {}", e))),
    }
}
