//! What the file operations draw in the window: the status bar entry (summary and overall progress, a click shows
//! the cards; short messages) and the modal dialogs above the content (permanent delete, extract to, copy / move to). The cards
//! themselves are `op_cards.rs`.

use super::Root;
use super::file_ops::OpsDialog;
use crate::ops::{Operations, look, progress};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::{Tooltip, button, primary_button, text_field};
use filemar_core::file_ops::OpKind;
use filemar_core::i18n::t;
use filemar_core::settings::ReduceMotion;
use filemar_core::tf;
use gpui::{
    AnyElement, BorrowAppContext as _, Context, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use std::path::Path;

impl Root {
    /// The UI font family (popups drawn outside the window's element tree, like the drag badge, set it themselves).
    pub fn ui_font(&self) -> Option<gpui::SharedString> {
        self.font.clone()
    }

    pub(super) fn reduced_motion(cx: &gpui::App) -> bool {
        Shared::get(cx).settings.reduce_motion == ReduceMotion::On
    }

    /// Shows the card of every operation in this window, folded out (status bar, Edit → Show file operations).
    pub(super) fn show_op_cards(&mut self, cx: &mut Context<Self>) {
        let id = self.id.clone();
        cx.update_global::<Operations, _>(|ops, _| ops.show_all(&id));
        self.fops.stack_open = true;
        cx.notify();
    }

    /// The file operations' message in the status bar (left, after the list's text).
    pub(super) fn ops_message(&self, p: &Palette) -> Option<AnyElement> {
        let (text, error) = self.fops.message.as_ref()?;
        let color = if *error { look::warn(p) } else { p.text_secondary };
        Some(div().min_w_0().truncate().text_color(color).child(text.clone()).into_any_element())
    }

    /// While operations run (or finished with errors): their summary (`2 operations · 28 %`) and overall progress
    /// for the right end of the status bar; a click shows the cards again.
    pub(super) fn ops_status(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ops = Operations::get(cx);
        let active = ops.active_count();
        if active == 0 && ops.error_count() == 0 {
            return None;
        }
        let color = if ops.any_conflict() || active == 0 { look::warn(p) } else { p.text_secondary };
        let summary = div()
            .id("ops-status")
            .flex()
            .items_center()
            .gap(px(8.0))
            .max_w(px(m::OPS_STATUS_MAX_WIDTH + m::OPS_STATUS_BAR_WIDTH))
            .cursor_pointer()
            .tooltip(Tooltip::text(t("ops.show_file_operations")))
            .on_click(cx.listener(|root, _, _, cx| root.show_op_cards(cx)))
            .child(div().min_w_0().truncate().text_color(color).child(ops.summary()));
        let summary = if active > 0 {
            let bar = progress::bar(&ops.total_glide, ops.is_indeterminate(), 4.0, p, Self::reduced_motion(cx));
            summary.child(div().flex_none().w(px(m::OPS_STATUS_BAR_WIDTH)).child(bar))
        } else {
            summary
        };
        Some(summary.into_any_element())
    }

    /// The modal dialog of the file operations, drawn above the window's content.
    pub(super) fn ops_layers(
        &self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.fops.dialog.as_ref().map(|dialog| self.ops_dialog(dialog, p, window, cx))
    }

    fn ops_dialog(&self, dialog: &OpsDialog, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (title, body, primary, cancel_label) = match dialog {
            OpsDialog::ConfirmDelete(paths) => {
                let question = match &paths[..] {
                    [one] => {
                        let name = one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        tf!("ops.permanently_delete", name)
                    }
                    _ => tf!("ops.permanently_delete_items", paths.len()),
                };
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(question)
                    .child(div().text_color(p.text_secondary).child(t("ops.cannot_undone")));
                (t("common.delete_permanently"), body.into_any_element(), t("common.delete"), t("common.cancel"))
            }
            OpsDialog::ExtractTo(_, input, _) => {
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(t("ops.target_folder_created_if"))
                    .child(text_field(input, p, window, cx));
                (t("ops.extract_to"), body.into_any_element(), t("ops.extract"), t("common.cancel"))
            }
            OpsDialog::TransferTo(kind, input, _) => {
                let browse = {
                    let input = input.clone();
                    button("ops-dialog-browse", t("ops.browse"), p)
                        .on_click(cx.listener(move |_, _, window, cx| Root::browse_folder(input.clone(), window, cx)))
                };
                let field = div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().flex_1().min_w_0().child(text_field(input, p, window, cx)))
                    .child(browse);
                let body = div().flex().flex_col().gap(px(8.0)).child(t("ops.target_folder")).child(field);
                let (title, action) = match kind {
                    OpKind::Move => (t("ops.move_to"), t("ops.move")),
                    _ => (t("ops.copy_to"), t("common.copy")),
                };
                (title, body.into_any_element(), action, t("common.cancel"))
            }
        };
        let primary = primary_button("ops-dialog-ok", primary, p)
            .on_click(cx.listener(|root, _, window, cx| root.ops_dialog_accept(window, cx)));
        let cancel = button("ops-dialog-cancel", cancel_label, p)
            .on_click(cx.listener(|root, _, window, cx| root.close_ops_dialog(window, cx)));
        let card = div()
            .id("ops-dialog")
            .occlude()
            .w(px(match dialog {
                OpsDialog::ExtractTo(..) | OpsDialog::TransferTo(..) => m::DIALOG_WIDTH + 120.0,
                OpsDialog::ConfirmDelete(_) => m::DIALOG_WIDTH,
            }))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .p(px(m::DIALOG_PADDING as f32))
            .rounded(px(m::RADIUS_OVERLAY as f32))
            .bg(p.popup)
            .border_1()
            .border_color(mix(p.divider, p.text, 0.2))
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().text_size(px(m::FONT_HEADING)).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(body)
            .child(div().flex().justify_end().gap(px(8.0)).child(primary).child(cancel));
        div()
            .id("ops-dialog-backdrop")
            .track_focus(&self.fops.dialog_focus)
            .key_context(crate::widgets::focus::DIALOG)
            .on_key_down(cx.listener(Self::ops_dialog_key))
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::Rgba { a: 0.3, ..gpui::black().into() })
            .on_mouse_down(MouseButton::Left, cx.listener(|root, _, window, cx| root.close_ops_dialog(window, cx)))
            .child(card)
            .into_any_element()
    }

    /// Keys of the modal dialog: Enter runs the default button, Esc cancels; no shortcut reaches anything behind it.
    /// Plain keys in the target field stay unhandled, so they become text.
    fn ops_dialog_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = e.keystroke.modifiers;
        let plain = !m.control && !m.alt && !m.platform;
        match e.keystroke.key.as_str() {
            // Enter on a focused button clicks that button.
            "enter" if !crate::widgets::focus::on_button(window) => self.ops_dialog_accept(window, cx),
            "escape" => self.close_ops_dialog(window, cx),
            "tab" if plain => crate::widgets::focus::cycle(m.shift, window, cx),
            _ if plain && super::keyboard::typing(window) => return,
            _ => {}
        }
        cx.stop_propagation();
    }

    pub(super) fn ops_dialog_accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.fops.dialog {
            Some(OpsDialog::ConfirmDelete(_)) => self.confirm_delete(window, cx),
            Some(OpsDialog::ExtractTo(archives, input, _)) => {
                let target = input.read(cx).text().trim().to_owned();
                if target.is_empty() {
                    return;
                }
                let archives = archives.clone();
                // Typed like an address: `~` is the home folder, a relative path starts at the archive's folder.
                let base = archives.first().and_then(|a| a.parent()).map(Path::to_path_buf).unwrap_or_default();
                let target = crate::nav::expand(&target, &base);
                self.close_ops_dialog(window, cx);
                self.extract_to(archives, target, cx);
            }
            Some(OpsDialog::TransferTo(kind, input, _)) => {
                let (kind, input) = (*kind, input.clone());
                self.accept_transfer_to(kind, &input, window, cx);
            }
            None => {}
        }
    }
}
