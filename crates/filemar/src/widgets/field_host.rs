//! filemar's part of every text field ([`FieldHost`]): the palette's colors, the translated texts of the context
//! menu (which looks as filemar's menu host says), the overlay scroll bar of a field of several lines, and moving a
//! field that got the focus by keyboard into view inside a dialog's scroll area.

use filemar_i18n::t;
use filemar_ui_base::theme;
use gpui::{AnyElement, App, Bounds, Pixels, ScrollHandle, Window};
use gpui_text_input::{FieldColors, FieldHost, FieldTexts};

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

    fn scrollbar(&self, scroll: &ScrollHandle, window: &Window, cx: &App) -> Option<AnyElement> {
        super::scroll::scrollbar(scroll, theme::palette(theme::chosen(cx), window, cx))
    }

    fn reveal(&self, target: Bounds<Pixels>, window: &Window) {
        super::focus::reveal(target, window);
    }
}
