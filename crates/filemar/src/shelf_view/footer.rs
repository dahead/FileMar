//! The shelf's footer: the folder its items would go to (the active tab's) and the two actions, copy and move, as
//! one operation each; a link that clears the shelf; and a note with a link when items no longer exist.

use super::window::ShelfWindow;
use crate::commands::{Cmd, Command};
use crate::widgets::{Tooltip, button, primary_button};
use filemar_fs::path::Place;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_ui_base::place_label::PlaceLabel as _;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, div, prelude::FluentBuilder as _, px,
};
use std::rc::Rc;

/// Height of a line of small text in the footer, and the gap between footer lines.
pub(super) const FOOTER_LINE: f32 = 18.0;
pub(super) const FOOTER_GAP: f32 = 8.0;

/// Where the items go and the two actions, plus the items that no longer exist; the buttons run their commands in
/// `shelf_window`.
pub(super) fn footer<V: 'static>(
    shelf_window: &Rc<dyn ShelfWindow>,
    count: usize,
    p: &Palette,
    cx: &mut Context<V>,
) -> AnyElement {
    let target = shelf_window.target(cx);
    let missing = crate::shelf::missing_count(cx);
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
        .on_click(cx.listener({
            let shelf_window = shelf_window.clone();
            move |_, _, window, cx| {
                if enabled {
                    shelf_window.command(Cmd::ShelfCopyHere, window, cx);
                }
            }
        }));
    let moving = button("shelf-move", tf!("shelf.move_here_n", usable), p)
        .flex_1()
        .tooltip(Tooltip::text(crate::commands::with_shortcut(
            Command::get(Cmd::ShelfMoveHere).text(),
            Cmd::ShelfMoveHere,
            cx,
        )))
        .on_click(cx.listener({
            let shelf_window = shelf_window.clone();
            move |_, _, window, cx| {
                if enabled {
                    shelf_window.command(Cmd::ShelfMoveHere, window, cx);
                }
            }
        }));
    let clear = div()
        .id("shelf-clear")
        .text_color(p.text_secondary)
        .cursor_pointer()
        .hover(|s| s.underline())
        .on_click(|_, _, cx| crate::shelf::clear(cx))
        .child(t("shelf.clear"));
    let note = (missing > 0).then(|| {
        let remove = div()
            .id("shelf-remove-missing")
            .text_color(p.accent)
            .cursor_pointer()
            .hover(|s| s.underline())
            .on_click(|_, _, cx| crate::shelf::remove_missing(cx))
            .child(t("shelf.remove_missing"));
        div()
            .flex()
            .items_center()
            .h(px(FOOTER_LINE))
            .gap(px(6.0))
            .text_color(Tone::Warning.color(p))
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
                        .text_color(if target.is_some() { p.text_secondary } else { Tone::Warning.color(p) })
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

/// The folder's name for a caption: its last part, the whole path for a root, This PC by its name.
pub(super) fn folder_name(folder: &Place) -> String {
    // The shelf's folders lie on this computer or a server: no saved search names one.
    folder.label(&[]).into_owned()
}
