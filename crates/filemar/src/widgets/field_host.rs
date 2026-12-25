//! filemar's part of every text field ([`FieldHost`]): the palette's colors, the scroll bar's of a field of several
//! lines too, and the translated texts of the context menu (which looks as filemar's menu host says).

use filemar_i18n::t;
use filemar_ui_base::theme;
use gpui::{App, Window};
use gpui_text_input::{FieldColors, FieldHost, FieldTexts};

/// The host of filemar's text fields.
pub(crate) struct AppFields;

impl FieldHost for AppFields {
    fn colors(&self, window: &Window, cx: &App) -> FieldColors {
        let p = theme::palette(theme::chosen(cx), window, cx);
        FieldColors {
            placeholder: p.placeholder().into(),
            // The text's own color: a field may lie on a ground that is not the theme's (a sheet of paper).
            caret: window.text_style().color,
            selection: p.selection_tint().into(),
            scrollbar: super::scroll::colors(p),
        }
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
}
