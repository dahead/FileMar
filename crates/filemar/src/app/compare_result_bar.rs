//! The bar above a compare view (`::Compare:<id>`): the result as it stands in one line ("Different from byte 1,235",
//! "12 files: 2 duplicate groups (5 files), 7 unique"), then "Select duplicates" (a menu of its keep rules, as in
//! Edit → Select duplicates ▸), Copy and "Export as .txt…" (the result as plain text) and the
//! checksum button, which computes a checksum of every compared file with the algorithm last chosen in Properties
//! (for checking published values; shown in a Checksum column and put out with the result).

use super::Root;
use crate::commands::Cmd;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use crate::widgets::Tooltip;
use filemar_core::compare_files::Keep;
use filemar_core::i18n::t;
use filemar_core::tf;
use gpui::{
    AnyElement, ClickEvent, ClipboardItem, Context, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, point, prelude::FluentBuilder as _,
    px,
};

/// The keep rules of "Select duplicates", in the menus' order.
const KEEP_RULES: [Keep; 5] = [Keep::FirstInList, Keep::Oldest, Keep::Newest, Keep::ShortestPath, Keep::OriginalName];

impl Root {
    /// The bar while the active tab shows a compare view; `None` otherwise.
    pub(super) fn compare_result_bar(&mut self, p: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let list = self.active_list()?;
        let l = list.read(cx);
        if !l.in_compare_view() {
            return None;
        }
        let summary = l.compare_result().map(crate::compared::summary)?;
        let algorithm = Shared::get(cx).settings.hash_algorithm;
        let checksum_text = match l.checksum_progress() {
            Some((done, total)) => tf!("compare.checksums_progress", algorithm.name(), done, total),
            None => tf!("compare.compute_checksums", algorithm.name()),
        };
        let computing = l.checksum_progress().is_some();
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .h(px(m::CHIPS_BAR_HEIGHT))
            .px(px(12.0))
            .child(div().flex_none().text_color(p.accent).child(summary))
            .child(div().flex_1());
        let copy = super::chips::chip_frame("compare_result_copy", false, p)
            .px(px(10.0))
            .tooltip(Tooltip::text(t("compare.copy_tip")))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|root, _, _, cx| root.copy_compare_result(cx)))
            .child(t("common.copy"));
        let export = super::chips::chip_frame("compare_result_export", false, p)
            .px(px(10.0))
            .tooltip(Tooltip::text(t("compare.export_tip")))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|root, _, window, cx| root.export_compare_result(window, cx)))
            .child(t("compare.export"));
        let checksums = super::chips::chip_frame("compare_result_checksums", computing, p)
            .px(px(10.0))
            .tooltip(Tooltip::text(t("compare.checksums_tip")))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |root, _, _, cx| {
                if let Some(list) = root.active_list() {
                    list.update(cx, |l, cx| l.compute_checksums(algorithm, cx));
                }
            }))
            .child(div().whitespace_nowrap().child(checksum_text));
        let duplicates = l.has_duplicate_groups();
        let select = super::chips::chip_frame("compare_result_select", false, p)
            .pl(px(10.0))
            .when(!duplicates, |d| d.text_color(p.text_tertiary))
            .tooltip(Tooltip::text(t("compare.select_duplicates_tip")))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|root, e: &ClickEvent, window, cx| root.open_select_duplicates_menu(e, window, cx)))
            .child(div().whitespace_nowrap().child(t("cmd.select_duplicates")))
            .child(
                div().flex().items_center().justify_center().w(px(22.0)).child(crate::find::chevron(p.text_secondary)),
            );
        row = row.child(select).child(checksums).child(copy).child(export);
        let bar = div()
            .id("compare_result_bar")
            .flex_none()
            .bg(p.layer)
            .border_b_1()
            .border_color(p.divider)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(row);
        Some(bar.into_any_element())
    }

    /// "Select duplicates ▾": the keep rules (the chip is grayed and opens nothing while there is no duplicate group).
    fn open_select_duplicates_menu(&mut self, e: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let entries =
            KEEP_RULES.iter().map(|&rule| self.command_entry(Cmd::SelectDuplicates(rule), window, cx)).collect();
        let at = point(e.position().x - px(16.0), e.position().y + px(16.0));
        self.open_menu(entries, at, window, cx);
    }

    /// Copy: the result as plain text on the clipboard.
    fn copy_compare_result(&mut self, cx: &mut Context<Self>) {
        let Some(text) = self.active_list().and_then(|l| l.read(cx).compare_text()) else { return };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.show_message(t("compare.copied").to_owned(), false, cx);
    }

    /// "Export as .txt…": the result as a text file where the system's save dialog says.
    fn export_compare_result(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.active_list().and_then(|l| l.read(cx).compare_text()) else { return };
        let home = std::env::home_dir().unwrap_or_default();
        let chosen = cx.prompt_for_new_path(&home, Some(t("compare.export_name")));
        cx.spawn_in(window, async move |root, cx| {
            let Ok(Ok(Some(path))) = chosen.await else { return };
            let (tx, rx) = futures::channel::oneshot::channel();
            crate::dialogs::spawn_worker("compare-export", move || {
                let _ = tx.send(std::fs::write(&path, text).map(|()| path));
            });
            let Ok(written) = rx.await else { return };
            let _ = root.update(cx, |root, cx| match written {
                Ok(path) => root.show_message(tf!("compare.exported", path.display()), false, cx),
                Err(e) => root.show_message(tf!("compare.export_failed", e), true, cx),
            });
        })
        .detach();
    }
}
