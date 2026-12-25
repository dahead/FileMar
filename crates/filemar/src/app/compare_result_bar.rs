//! The bar above a compare view (`::Compare:<id>`): the result as it stands in one line ("Different from byte 1,235",
//! "12 files: 2 duplicate groups (5 files), 7 unique"), then "Select duplicates" (a menu of its keep rules, as in
//! Edit → Select duplicates ▸), Copy and "Export as .txt…" (the result as plain text) and the
//! checksum button, which computes a checksum of every compared file with the algorithm last chosen in Properties
//! (for checking published values; shown in a Checksum column and put out with the result).

use super::compare;
use super::compare::CompareSession;
use super::part::{MenuRequest, WinCx, WindowRequest};
use crate::action_error::Action;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::widgets::Tooltip;
use filemar_fs::compare::{Keep, Progress};
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::notice::Notice;
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, ClickEvent, ClipboardItem, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, point, prelude::FluentBuilder as _, px,
};

impl CompareSession {
    /// The bar while the active tab shows a compare view; `None` otherwise.
    pub(super) fn result_bar(&mut self, p: &'static Palette, wcx: &mut WinCx<'_, '_>) -> Option<AnyElement> {
        let list = wcx.read.active_list()?;
        let cx = &mut *wcx.cx;
        let l = list.read(cx);
        if !l.in_compare_view() {
            return None;
        }
        let summary = l.compare_result().map(crate::compared::summary)?;
        let algorithm = SettingsStore::read(cx).tools.hash_algorithm;
        let checksum_text = match l.checksum_progress() {
            Some(Progress { done, total }) => tf!("compare.checksums_progress", algorithm.name(), done, total),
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
            .on_click(
                cx.listener(|root, _, window, cx| root.with_part(compare::at, window, cx, |_, wcx| copy_result(wcx))),
            )
            .child(t("common.copy"));
        let export = super::chips::chip_frame("compare_result_export", false, p)
            .px(px(10.0))
            .tooltip(Tooltip::text(t("compare.export_tip")))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(
                cx.listener(|root, _, window, cx| root.with_part(compare::at, window, cx, |_, wcx| export_result(wcx))),
            )
            .child(t("compare.export"));
        let checksums = super::chips::chip_frame("compare_result_checksums", computing, p)
            .px(px(10.0))
            .tooltip(Tooltip::text(t("compare.checksums_tip")))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |root, _, window, cx| {
                root.with_part(compare::at, window, cx, |_, wcx| {
                    if let Some(list) = wcx.read.active_list() {
                        list.update(wcx.cx, |l, cx| l.compute_checksums(algorithm, cx));
                    }
                })
            }))
            .child(div().whitespace_nowrap().child(checksum_text));
        let duplicates = l.has_duplicate_groups();
        let select = super::chips::chip_frame("compare_result_select", false, p)
            .pl(px(10.0))
            .when(!duplicates, |d| d.text_color(p.text_tertiary))
            .tooltip(Tooltip::text(t("compare.select_duplicates_tip")))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|root, e: &ClickEvent, window, cx| root.ask(select_duplicates_menu(e), window, cx)))
            .child(div().whitespace_nowrap().child(t("cmd.select_duplicates")))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(22.0))
                    .child(crate::find::chevron(p.text_secondary, p)),
            );
        row = row.child(select).child(checksums).child(copy).child(export);
        let bar = div()
            .id("compare_result_bar")
            .flex_none()
            .border_b_1()
            .dress(&p.surface(Part::Bar, State::Rest))
            .border_color(p.divider)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(row);
        Some(bar.into_any_element())
    }
}

/// "Select duplicates ▾": the keep rules (the chip is grayed and opens nothing while there is no duplicate group).
fn select_duplicates_menu(e: &ClickEvent) -> WindowRequest {
    let cmds = Keep::ALL.iter().map(|&rule| Some(Cmd::SelectDuplicates(rule))).collect();
    WindowRequest::Menu(MenuRequest::Commands(cmds, point(e.position().x - px(16.0), e.position().y + px(16.0))))
}

/// Copy: the result as plain text on the clipboard.
fn copy_result(wcx: &mut WinCx<'_, '_>) {
    let Some(text) = wcx.read.active_list().and_then(|l| l.read(wcx.cx).compare_text()) else { return };
    wcx.cx.write_to_clipboard(ClipboardItem::new_string(text));
    wcx.request(WindowRequest::Message(Notice::info(t("compare.copied"))));
}

/// "Export as .txt…": the result as a text file where the system's save dialog says.
fn export_result(wcx: &mut WinCx<'_, '_>) {
    let Some(text) = wcx.read.active_list().and_then(|l| l.read(wcx.cx).compare_text()) else { return };
    let home = std::env::home_dir().unwrap_or_default();
    let chosen = wcx.cx.prompt_for_new_path(&home, Some(t("compare.export_name")));
    wcx.cx
        .spawn_in(wcx.window, async move |root, cx| {
            let Ok(Ok(Some(path))) = chosen.await else { return };
            let (tx, rx) = futures::channel::oneshot::channel();
            filemar_ui_base::worker::spawn("compare-export", move || {
                let _ = tx.send(std::fs::write(&path, text).map(|()| path));
            });
            let Ok(written) = rx.await else { return };
            let _ = root.update(cx, |root, cx| match written {
                Ok(path) => root.show_message(Notice::info(tf!("compare.exported", path.display())), cx),
                Err(e) => root.show_message(Notice::failure(Action::ExportCompare.failed(e)), cx),
            });
        })
        .detach();
}
