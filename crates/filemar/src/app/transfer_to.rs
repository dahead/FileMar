//! Edit → "Copy to …" / "Move to …": the target folder is typed like an address or chosen with the system's folder
//! dialog ("Browse …"). The field starts with the other half's folder in a split view, otherwise with the target
//! used last in this window, otherwise with the shown folder.

use super::Root;
use super::file_ops::OpsDialog;
use crate::widgets::{InputEvent, TextInput};
use filemar_core::file_ops::OpKind;
use filemar_core::i18n::t;
use gpui::{AppContext as _, Context, Entity, Focusable as _, PathPromptOptions, Window};

impl Root {
    /// Opens the dialog for the selection of the active list (`kind`: copy or move).
    pub(super) fn open_transfer_to(&mut self, kind: OpKind, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let list = list.read(cx);
        // A compare view is no folder: its first selected file's folder instead.
        let shown = match list.plain_folder() {
            Some(folder) => folder.to_path_buf(),
            None => list.selected_paths().first().and_then(|p| p.parent()).unwrap_or(list.folder()).to_path_buf(),
        };
        // The first folder that can take items (the other half's is checked by `other_half_folder`).
        let last = self.fops.last_target.clone().filter(|t| crate::drop::takes_items(t));
        let shown = Some(shown).filter(|s| crate::drop::takes_items(s));
        let target = self.other_half_folder().or(last).or(shown).unwrap_or_default();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_text(target.to_string_lossy().into_owned(), cx);
            input.select_all(cx);
            input
        });
        // The field takes Enter and Esc itself and reports them.
        let sub = cx.subscribe_in(&input, window, |root, _, event: &InputEvent, window, cx| match event {
            InputEvent::Submit => root.ops_dialog_accept(window, cx),
            InputEvent::Cancel => root.close_ops_dialog(window, cx),
            _ => {}
        });
        self.open_ops_dialog(OpsDialog::TransferTo(kind, input, sub), window, cx);
    }

    /// The dialog's answer: the typed folder (`~` is the home folder, a relative path starts at the shown folder).
    pub(super) fn accept_transfer_to(
        &mut self,
        kind: OpKind,
        input: &Entity<TextInput>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = input.read(cx).text().trim().to_owned();
        let Some(list) = self.active_list() else { return };
        if text.is_empty() {
            return;
        }
        let target = crate::nav::expand(&text, list.read(cx).folder());
        self.fops.last_target = Some(target.clone());
        self.close_ops_dialog(window, cx);
        self.transfer_selection_to(kind, target, cx);
    }

    /// "Browse …": the system's folder dialog; the chosen folder replaces the field's text.
    pub(super) fn browse_folder(input: Entity<TextInput>, window: &mut Window, cx: &mut Context<Self>) {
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
}
