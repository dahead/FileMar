//! The shelf's footer: the folder its items would go to (the active tab's) and the two actions, copy and move, as
//! one operation each; a link that clears the shelf; and a note with a link when items no longer exist.

use super::view::{FOOTER_GAP, FOOTER_LINE, ShelfView, folder_name};
use crate::commands::{Cmd, Command};
use crate::theme::{Palette, metrics as m};
use crate::widgets::{Tooltip, button, primary_button};
use filemar_core::i18n::t;
use filemar_core::{tf, tn};
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, div, prelude::FluentBuilder as _, px,
};

impl ShelfView {
    /// Where the items go and the two actions, plus the items that no longer exist.
    pub(super) fn footer(&self, count: usize, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let target = self.root.upgrade().and_then(|r| r.read(cx).shelf_target(cx));
        let missing = super::missing_count(cx);
        let usable = count - missing;
        let caption = match &target {
            Some(folder) => tf!("shelf.target", folder_name(folder)),
            None => t("shelf.no_target").to_owned(),
        };
        let enabled = target.is_some() && usable > 0;
        let copy = primary_button("shelf-copy", tf!("shelf.copy_here_n", usable), p)
            .flex_1()
            .tooltip(Tooltip::text(crate::commands::with_shortcut(
                Command::get(Cmd::ShelfCopyHere).text(),
                Cmd::ShelfCopyHere,
                cx,
            )))
            .on_click(cx.listener(move |view, _, window, cx| {
                if enabled {
                    view.command(Cmd::ShelfCopyHere, window, cx);
                }
            }));
        let moving = button("shelf-move", tf!("shelf.move_here_n", usable), p)
            .flex_1()
            .tooltip(Tooltip::text(crate::commands::with_shortcut(
                Command::get(Cmd::ShelfMoveHere).text(),
                Cmd::ShelfMoveHere,
                cx,
            )))
            .on_click(cx.listener(move |view, _, window, cx| {
                if enabled {
                    view.command(Cmd::ShelfMoveHere, window, cx);
                }
            }));
        let clear = div()
            .id("shelf-clear")
            .text_color(p.text_secondary)
            .cursor_pointer()
            .hover(|s| s.underline())
            .on_click(|_, _, cx| super::clear(cx))
            .child(t("shelf.clear"));
        let note = (missing > 0).then(|| {
            let remove = div()
                .id("shelf-remove-missing")
                .text_color(p.accent)
                .cursor_pointer()
                .hover(|s| s.underline())
                .on_click(|_, _, cx| super::remove_missing(cx))
                .child(t("shelf.remove_missing"));
            div()
                .flex()
                .items_center()
                .h(px(FOOTER_LINE))
                .gap(px(6.0))
                .text_color(crate::ops::look::warn(p))
                .child(tn!("shelf.missing_n", missing, missing))
                .child(remove)
        });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(FOOTER_GAP))
            .p(px(m::SHELF_PAD))
            .border_t_1()
            .border_color(p.divider)
            .text_size(px(m::FONT_SMALL))
            .children(note)
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(FOOTER_LINE))
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_nowrap()
                            .text_ellipsis_middle()
                            .text_color(if target.is_some() { p.text_secondary } else { crate::ops::look::warn(p) })
                            .child(caption),
                    )
                    .child(clear),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .text_size(px(m::FONT_BODY))
                    .when(!enabled, |d| d.opacity(0.5))
                    .child(copy)
                    .child(moving),
            )
            .into_any_element()
    }
}
