//! filemar's part of every text field ([`FieldHost`]): the palette's colors, the context menu as a popup menu with
//! translated texts above dialogs, the overlay scroll bar of a field of several lines, and moving a field that got
//! the focus by keyboard into view inside a dialog's scroll area.

use super::menu::{MenuEntry, MenuEvent, PopupMenu};
use super::text_input::{FieldColors, FieldHost, FieldTexts, MenuClosed, MenuItem, OpenMenu};
use filemar_core::keys::KeyboardShortcut;
use filemar_i18n::t;
use filemar_ui_base::keys::Pressed as _;
use filemar_ui_base::theme;
use gpui::{AnyElement, App, Bounds, Focusable as _, Pixels, ScrollHandle, Window};

/// The host of filemar's text fields.
pub(crate) struct AppFields;

impl FieldHost for AppFields {
    fn colors(&self, window: &Window, cx: &App) -> FieldColors {
        let p = theme::palette(theme::chosen(cx), window, cx);
        FieldColors { placeholder: p.text_tertiary.into(), caret: p.text.into(), selection: p.selection_tint().into() }
    }

    fn texts(&self) -> FieldTexts {
        FieldTexts {
            undo: t("common.undo").into(),
            redo: t("cmd.redo").into(),
            cut: t("cmd.cut").into(),
            copy: t("common.copy").into(),
            paste: t("common.paste").into(),
            delete: t("common.delete").into(),
            select_all: t("cmd.select_all").into(),
        }
    }

    fn open_menu(&self, items: Vec<MenuItem>, closed: MenuClosed, window: &mut Window, cx: &mut App) -> OpenMenu {
        let entries = items
            .into_iter()
            .map(|item| match item {
                MenuItem::Action { label, shortcut, enabled, run } => MenuEntry::item(label, move |w, cx| run(w, cx))
                    .shortcut(KeyboardShortcut::of(&shortcut))
                    .enabled(enabled),
                MenuItem::Separator => MenuEntry::Separator,
            })
            .collect();
        let popup = PopupMenu::open(entries, window, cx);
        let mut closed = Some(closed);
        window
            .subscribe(&popup, cx, move |_, _: &MenuEvent, window, cx| {
                if let Some(closed) = closed.take() {
                    closed(window, cx);
                }
            })
            .detach();
        // Above dialogs, as a drop-down in a dialog is.
        OpenMenu { focus: popup.focus_handle(cx), view: popup.into(), priority: super::modal::DIALOG_PRIORITY + 1 }
    }

    fn scrollbar(&self, scroll: &ScrollHandle, window: &Window, cx: &App) -> Option<AnyElement> {
        super::scroll::scrollbar(scroll, theme::palette(theme::chosen(cx), window, cx))
    }

    fn reveal(&self, target: Bounds<Pixels>, window: &Window) {
        super::focus::reveal(target, window);
    }
}
