//! What the file operations draw in the window: the status bar entry (summary and overall progress, a click opens
//! the panel; short messages), and the layers above the content – the "File operations" panel and the modal
//! dialogs (permanent delete, extract to).

use super::Root;
use super::file_ops::OpsDialog;
use crate::ops::{Operations, card, panel, progress};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::{Tooltip, button, primary_button, text_field};
use filemar_core::i18n::t;
use filemar_core::settings::ReduceMotion;
use filemar_core::tf;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use std::path::Path;
use std::rc::Rc;

impl Root {
    /// The UI font family (popups drawn outside the window's element tree, like the drag badge, set it themselves).
    pub fn ui_font(&self) -> Option<gpui::SharedString> {
        self.font.clone()
    }

    /// The pointer moved while the operations panel is being moved or resized.
    pub(super) fn ops_panel_drag(&mut self, e: &gpui::MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.fops.panel_drag else { return };
        if e.pressed_button != Some(gpui::MouseButton::Left) {
            self.fops.panel_drag = None;
            return;
        }
        let place = drag.place(e.position, window.viewport_size());
        if place != self.fops.panel_place {
            self.fops.panel_place = place;
            cx.notify();
        }
    }

    fn reduced_motion(cx: &gpui::App) -> bool {
        Shared::get(cx).settings.reduce_motion == ReduceMotion::On
    }

    /// The file operations' message in the status bar (left, after the list's text).
    pub(super) fn ops_message(&self, p: &Palette) -> Option<AnyElement> {
        let (text, error) = self.fops.message.as_ref()?;
        let color = if *error { card::error(p) } else { p.text_secondary };
        Some(div().min_w_0().truncate().text_color(color).child(text.clone()).into_any_element())
    }

    /// While operations run (or finished with errors): their summary and overall progress for the right end of the
    /// status bar; a click opens the panel.
    pub(super) fn ops_status(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ops = Operations::get(cx);
        let active = ops.active_count();
        if active == 0 && ops.error_count() == 0 {
            return None;
        }
        let color = if ops.any_conflict() {
            card::warn(p)
        } else if active == 0 {
            card::error(p)
        } else {
            p.text_secondary
        };
        let summary = div()
            .id("ops-status")
            .flex()
            .items_center()
            .gap(px(8.0))
            .max_w(px(m::OPS_STATUS_MAX_WIDTH + m::OPS_STATUS_BAR_WIDTH))
            .cursor_pointer()
            .tooltip(Tooltip::text(t("Show file operations")))
            .on_click(cx.listener(|root, _, _, cx| {
                root.fops.panel_open = true;
                cx.notify();
            }))
            .child(div().min_w_0().truncate().text_color(color).child(ops.summary()));
        let summary = if active > 0 {
            let bar = progress::bar(&ops.total_glide, ops.is_indeterminate(), 4.0, p, Self::reduced_motion(cx));
            summary.child(div().flex_none().w(px(m::OPS_STATUS_BAR_WIDTH)).child(bar))
        } else {
            summary
        };
        Some(summary.into_any_element())
    }

    /// The panel and the modal dialog, drawn above the window's content.
    pub(super) fn ops_layers(
        &self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut layers = Vec::new();
        if self.fops.panel_open {
            let (e1, e2, e3, e4, e5) = (cx.entity(), cx.entity(), cx.entity(), cx.entity(), cx.entity());
            let actions = panel::Actions {
                close: Rc::new(move |window, cx| {
                    e1.update(cx, |root, cx| {
                        root.fops.panel_open = false;
                        root.fops.panel_hovered = false;
                        root.focus_list(window, cx);
                        cx.notify();
                    })
                }),
                minimize: Rc::new(move |_, cx| {
                    e4.update(cx, |root, cx| {
                        root.fops.panel_minimized = !root.fops.panel_minimized;
                        cx.notify();
                    })
                }),
                hover: Rc::new(move |hovered, cx| {
                    e5.update(cx, |root, cx| {
                        root.fops.panel_hovered = hovered;
                        if !hovered {
                            root.try_auto_close(cx);
                        }
                    })
                }),
                grab: Rc::new(move |grab, at, cx| {
                    e2.update(cx, |root, _| {
                        let from = root.fops.panel_place;
                        root.fops.panel_drag = Some(panel::PanelDrag { grab, start: at, from });
                    })
                }),
                moved: Rc::new(move |e, window, cx| e3.update(cx, |root, cx| root.ops_panel_drag(e, window, cx))),
            };
            let view = panel::View {
                place: self.fops.panel_place,
                minimized: self.fops.panel_minimized,
                selection: &self.fops.selection,
                anims: &self.fops.card_anims,
            };
            layers.push(panel::panel(p, Self::reduced_motion(cx), view, actions, window, cx));
        }
        if let Some(dialog) = &self.fops.dialog {
            layers.push(self.ops_dialog(dialog, p, window, cx));
        }
        layers
    }

    fn ops_dialog(&self, dialog: &OpsDialog, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (title, body, primary, cancel_label) = match dialog {
            OpsDialog::ConfirmDelete(paths) => {
                let question = match &paths[..] {
                    [one] => {
                        let name = one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        tf!("Permanently delete “{}”?", name)
                    }
                    _ => tf!("Permanently delete {} items?", paths.len()),
                };
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(question)
                    .child(div().text_color(p.text_secondary).child(t("This cannot be undone.")));
                (t("Delete permanently"), body.into_any_element(), t("Delete"), t("Cancel"))
            }
            OpsDialog::ExtractTo(_, input, _) => {
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(t("Target folder (created if needed; existing files are kept):"))
                    .child(text_field(input, p, window, cx));
                (t("Extract to"), body.into_any_element(), t("Extract"), t("Cancel"))
            }
        };
        let primary = primary_button("ops-dialog-ok", primary, p)
            .on_click(cx.listener(|root, _, window, cx| root.ops_dialog_accept(window, cx)));
        let cancel = button("ops-dialog-cancel", cancel_label, p)
            .on_click(cx.listener(|root, _, window, cx| root.close_ops_dialog(window, cx)));
        let card = div()
            .id("ops-dialog")
            .occlude()
            .w(px(if matches!(dialog, OpsDialog::ExtractTo(..)) { m::DIALOG_WIDTH + 120.0 } else { m::DIALOG_WIDTH }))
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

    /// Keys of the modal dialog: Enter runs the default button, Esc cancels; no key reaches anything behind it.
    fn ops_dialog_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            // Enter on a focused button clicks that button.
            "enter" if !crate::widgets::focus::on_button(window) => self.ops_dialog_accept(window, cx),
            "escape" => self.close_ops_dialog(window, cx),
            "tab" if !m.control && !m.alt && !m.platform => crate::widgets::focus::cycle(m.shift, window, cx),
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
            None => {}
        }
    }
}
