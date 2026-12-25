//! The file operations' own modal dialog, the transfers part's: Edit → "Copy to …" / "Move to …" (the target folder is
//! typed like an address or chosen with the system's folder dialog, "Browse …"; the field starts with the other half's
//! folder in a split view, otherwise with the target used last in this window, otherwise with the shown folder) and
//! "Extract to …" (prefilled next to the archive). Nothing else of the file operations runs while it is open.

use super::Root;
use super::external::TransferSources;
use super::file_ops;
use super::part::{WinCx, WindowRequest};
use crate::nav::typed;
use crate::ops::{self, JobSpec};
use crate::widgets::modal;
use crate::widgets::{InputEvent, TextInput, button, primary_button, text_field};
use filemar_core::keys::Key;
use filemar_fs::archive::ArchiveFile;
use filemar_fs::path::Place;
use filemar_fs::transfer::{ConflictPolicy, TransferMode};
use filemar_i18n::t;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::notice::Notice;
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, Focusable as _, FontWeight, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, ParentElement as _, PathPromptOptions, StatefulInteractiveElement as _,
    Styled as _, Window, div, px,
};
use gpui_focus::{FocusTrap, PreviousFocus, Restored};

/// The modal dialogs of the file operations.
enum OpsDialog {
    /// "Extract to": the archives, the target folder field and the subscription to its Enter / Esc.
    ExtractTo(
        Vec<ArchiveFile>,
        Entity<TextInput>,
        #[expect(dead_code, reason = "held to keep the subscription alive")] gpui::Subscription,
    ),
    /// "Copy to" / "Move to": the operation, the items it takes (taken when the dialog opens: a row of the
    /// navigation pane is the target only while its command runs), the target folder field and the subscription to
    /// its Enter / Esc.
    TransferTo(
        TransferMode,
        TransferSources,
        Entity<TextInput>,
        #[expect(dead_code, reason = "held to keep the subscription alive")] gpui::Subscription,
    ),
}

/// The open dialog of the file operations (in the transfers part), the element around it that Tab does not leave
/// and the folder "Copy to" / "Move to" used last in this window.
pub(super) struct OpsDialogs {
    dialog: Option<Open>,
    trap: FocusTrap,
    last_target: Option<Place>,
}

/// An open dialog with the element that had the keyboard when it opened.
struct Open {
    dialog: OpsDialog,
    previous: PreviousFocus,
}

impl OpsDialogs {
    pub(super) fn new(cx: &mut Context<Root>) -> Self {
        Self { dialog: None, trap: FocusTrap::new(cx), last_target: None }
    }

    /// Whether a dialog is open (nothing else of the file operations runs meanwhile).
    pub(super) fn is_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// The trap of the open dialog, which takes a Tab that nothing inside the dialog took.
    pub(super) fn trap(&self) -> Option<&FocusTrap> {
        self.dialog.as_ref().map(|_| &self.trap)
    }

    /// "Copy to" / "Move to" for the items an item command acts on (the active list's selection, or the navigation
    /// pane's row).
    pub(super) fn open_transfer_to(&mut self, mode: TransferMode, wcx: &mut WinCx<'_, '_>) {
        let Some(sources) = wcx.read.transfer_sources(wcx.cx).filter(|s| !s.items.is_empty()) else { return };
        let shown = wcx.read.active_pane().and_then(|pane| {
            let list = pane.read(wcx.cx).shown(wcx.cx);
            // A compare view is no folder: its first selected file's folder instead.
            let shown = match list.plain_folder() {
                Some(folder) => folder.to_path_buf(),
                None => list.targets().paths().first().and_then(|p| p.parent()).unwrap_or(list.folder()).to_path_buf(),
            };
            crate::archive::place_of(&shown).filter(Place::takes_items)
        });
        // The first folder that can take items (the other half's is checked by `other_half_folder`).
        let other = wcx.read.other_half_folder().and_then(|f| crate::archive::place_of(&f));
        let last = self.last_target.clone().filter(Place::takes_items);
        let target = other.or(last).or(shown);
        let input = field(target.map(|t| t.to_string()).unwrap_or_default(), wcx);
        let sub = field_keys(&input, wcx);
        self.open(OpsDialog::TransferTo(mode, sources, input, sub), wcx);
    }

    /// "Extract to": asks for the target folder, prefilled next to the archive.
    pub(super) fn open_extract_to(&mut self, wcx: &mut WinCx<'_, '_>) {
        let archives = super::archive::selected_archives(wcx.read.active_pane(), wcx.cx);
        let Some(first) = archives.first() else { return };
        let target = first.path.folder().zip(first.stem()).map(|(folder, stem)| folder.join(stem));
        let input = field(target.map(|t| t.as_path().to_string_lossy().into_owned()).unwrap_or_default(), wcx);
        let sub = field_keys(&input, wcx);
        self.open(OpsDialog::ExtractTo(archives, input, sub), wcx);
    }

    /// The open dialog's field gets the keyboard.
    pub(super) fn focus_field(&self, window: &mut Window, cx: &mut App) {
        match self.dialog.as_ref().map(|open| &open.dialog) {
            Some(OpsDialog::ExtractTo(_, input, _) | OpsDialog::TransferTo(_, _, input, _)) => {
                TextInput::focus(input, window, cx)
            }
            None => {}
        }
    }

    /// Shows the dialog with the keyboard focus.
    fn open(&mut self, dialog: OpsDialog, wcx: &mut WinCx<'_, '_>) {
        self.dialog = Some(Open { dialog, previous: PreviousFocus::remember(wcx.window, wcx.cx) });
        self.focus_field(wcx.window, wcx.cx);
        // Opened from a menu: the menu gives the focus back to the list when it closes, after this.
        wcx.cx.defer_in(wcx.window, |root, window, cx| root.transfers.dialogs.focus_field(window, cx));
        wcx.request(WindowRequest::Notify);
    }

    /// Closes the dialog; the element that had the keyboard before it gets it back (the list when that is gone).
    pub(super) fn close(&mut self, wcx: &mut WinCx<'_, '_>) {
        if let Some(open) = self.dialog.take() {
            self.closed(open.previous, wcx);
        }
    }

    /// The dialog is gone: `previous` gets the keyboard back.
    fn closed(&self, previous: PreviousFocus, wcx: &mut WinCx<'_, '_>) {
        if previous.restore(self.trap.focus_handle(), wcx.window, wcx.cx) == Restored::Gone {
            wcx.request(WindowRequest::FocusList);
        }
        wcx.request(WindowRequest::Notify);
    }

    /// The dialog's answer: the typed folder, read like an address (a relative path starts at the archive's or the
    /// shown folder). A text that names no folder keeps the dialog open and the status bar says why.
    pub(super) fn accept(&mut self, wcx: &mut WinCx<'_, '_>) {
        match self.dialog.as_ref().map(|open| &open.dialog) {
            Some(OpsDialog::ExtractTo(archives, input, _)) => {
                let text = input.read(wcx.cx).text().trim().to_owned();
                if text.is_empty() {
                    return;
                }
                let archives = archives.clone();
                let base = archives.first().and_then(|a| a.path.folder()).map(Place::Folder);
                // Extracted only to a folder on this computer.
                let target = match typed::place(&text, base.as_ref()) {
                    Ok(Place::Folder(folder)) => folder,
                    Ok(_) => {
                        return wcx.request(WindowRequest::Message(Notice::error(t("common.not_on_this_computer"))));
                    }
                    Err(problem) => {
                        return wcx.request(WindowRequest::Message(Notice::error(typed::problem_text(&text, problem))));
                    }
                };
                self.close(wcx);
                let spec = JobSpec::Extract { archives, target: Some(target) };
                ops::start_job(spec, ConflictPolicy::Ask, wcx.read.id(), wcx.cx);
            }
            Some(OpsDialog::TransferTo(mode, _, input, _)) => {
                let mode = *mode;
                let text = input.read(wcx.cx).text().trim().to_owned();
                if text.is_empty() {
                    return;
                }
                let base = wcx
                    .read
                    .active_pane()
                    .and_then(|p| crate::archive::place_of(p.read(wcx.cx).shown(wcx.cx).folder()));
                let target = match typed::place(&text, base.as_ref()) {
                    Ok(target) => target,
                    Err(problem) => {
                        return wcx.request(WindowRequest::Message(Notice::error(typed::problem_text(&text, problem))));
                    }
                };
                let Some(Open { dialog: OpsDialog::TransferTo(_, sources, ..), previous }) = self.dialog.take() else {
                    return;
                };
                self.last_target = Some(target.clone());
                self.closed(previous, wcx);
                wcx.later(file_ops::at, move |t, wcx| t.transfer_items_to(mode, sources, target, wcx));
            }
            None => {}
        }
    }

    /// The open dialog, drawn above the window's content.
    pub(super) fn render(&self, p: &Palette, wcx: &mut WinCx<'_, '_>) -> Option<AnyElement> {
        let dialog = &self.dialog.as_ref()?.dialog;
        let (window, cx) = (&mut *wcx.window, &mut *wcx.cx);
        let (title, body, primary, cancel_label) = match dialog {
            OpsDialog::ExtractTo(_, input, _) => {
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(t("ops.target_folder_created_if"))
                    .child(text_field(input, p, window, cx));
                (t("ops.extract_to"), body.into_any_element(), t("ops.extract"), t("common.cancel"))
            }
            OpsDialog::TransferTo(mode, _, input, _) => {
                let browse = {
                    let input = input.clone();
                    button("ops-dialog-browse", t("ops.browse"), p)
                        .on_click(cx.listener(move |_, _, window, cx| browse_folder(input.clone(), window, cx)))
                };
                let field = div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().flex_1().min_w_0().child(text_field(input, p, window, cx)))
                    .child(browse);
                let body = div().flex().flex_col().gap(px(8.0)).child(t("ops.target_folder")).child(field);
                let (title, action) = match mode {
                    TransferMode::Move => (t("ops.move_to"), t("ops.move")),
                    TransferMode::Copy => (t("ops.copy_to"), t("common.copy")),
                };
                (title, body.into_any_element(), action, t("common.cancel"))
            }
        };
        let primary =
            primary_button("ops-dialog-ok", primary, p).on_click(cx.listener(|root, _, window, cx| {
                root.with_part(file_ops::at, window, cx, |t, wcx| t.dialogs.accept(wcx))
            }));
        let cancel =
            button("ops-dialog-cancel", cancel_label, p).on_click(cx.listener(|root, _, window, cx| {
                root.with_part(file_ops::at, window, cx, |t, wcx| t.dialogs.close(wcx))
            }));
        let card = div()
            .id("ops-dialog")
            .occlude()
            .w(px(m::DIALOG_WIDTH + 120.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .p(px(m::DIALOG_PADDING as f32))
            .rounded(px(m::RADIUS_OVERLAY as f32))
            .border_1()
            .dress(&p.surface(Part::Dialog, State::Rest))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().text_size(px(m::FONT_HEADING)).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(body)
            .child(div().flex().justify_end().gap(px(8.0)).child(primary).child(cancel));
        let backdrop = crate::widgets::focus::dialog_keys(&self.trap, div().id("ops-dialog-backdrop"))
            .on_key_down(cx.listener(|root, e: &KeyDownEvent, window, cx| {
                root.with_part(file_ops::at, window, cx, |t, wcx| t.dialogs.key(e, wcx))
            }))
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::Rgba { a: 0.3, ..gpui::black().into() })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|root, _, window, cx| {
                    root.with_part(file_ops::at, window, cx, |t, wcx| t.dialogs.close(wcx))
                }),
            )
            .child(card);
        Some(backdrop.into_any_element())
    }

    /// Keys of the modal dialog: Enter runs the default button, Esc cancels; no shortcut reaches anything behind it.
    /// Plain keys in the target field stay unhandled, so they become text.
    fn key(&mut self, e: &KeyDownEvent, wcx: &mut WinCx<'_, '_>) {
        let m = e.keystroke.modifiers;
        let plain = !m.control && !m.alt && !m.platform;
        match Key::of(&e.keystroke) {
            // Enter on a focused button clicks that button.
            Some(Key::Enter) if !crate::widgets::focus::on_button(wcx.window) => self.accept(wcx),
            Some(Key::Escape) => self.close(wcx),
            _ if plain && super::keyboard::typing(wcx.window) => return,
            _ => {}
        }
        wcx.cx.stop_propagation();
    }
}

/// The target folder's field with `text` selected.
fn field(text: String, wcx: &mut WinCx<'_, '_>) -> Entity<TextInput> {
    let window = &mut *wcx.window;
    wcx.cx.new(|cx| {
        let mut input = TextInput::new(window, cx).on_layer(modal::layer());
        input.set_text(text, cx);
        input.select_all(cx);
        input
    })
}

/// The field takes Enter and Esc itself and reports them.
fn field_keys(input: &Entity<TextInput>, wcx: &mut WinCx<'_, '_>) -> gpui::Subscription {
    wcx.cx.subscribe_in(input, wcx.window, |root, _, event: &InputEvent, window, cx| match event {
        InputEvent::Submit => root.with_part(file_ops::at, window, cx, |t, wcx| t.dialogs.accept(wcx)),
        InputEvent::Cancel => root.with_part(file_ops::at, window, cx, |t, wcx| t.dialogs.close(wcx)),
        _ => {}
    })
}

/// "Browse …": the system's folder dialog; the chosen folder replaces the field's text.
pub(super) fn browse_folder(input: Entity<TextInput>, window: &mut Window, cx: &mut Context<Root>) {
    let prompt = Some(t("ops.choose_folder").into());
    let options = PathPromptOptions { files: false, directories: true, multiple: false, prompt };
    let chosen = cx.prompt_for_paths(options);
    cx.spawn_in(window, async move |_, cx| {
        let Ok(Ok(Some(paths))) = chosen.await else { return };
        let Some(folder) = paths.into_iter().next() else { return };
        let _ = input.update_in(cx, |input, window, cx| {
            input.set_text(folder.to_string_lossy().into_owned(), cx);
            window.focus(&input.focus_handle(cx), cx);
        });
    })
    .detach();
}
