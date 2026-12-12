//! "Clear data" on the settings page: the kinds of data filemar keeps besides the settings, each with a check box
//! and what clearing it means, and two buttons: clear the chosen kinds, or all of them. A kind is always cleared
//! as a whole. The result shows below the buttons.

use super::dialog::SettingsDialog;
use super::rows::Rows;
use crate::widgets::controls::{disabled_button, help_text};
use crate::widgets::{button, checkbox, primary_button};
use filemar_i18n::t;
use filemar_ui_base::notice::Severity;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::metrics as m;
use gpui::{Context, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div, px};

pub(crate) fn rows(d: &mut SettingsDialog, r: &mut Rows, cx: &mut Context<SettingsDialog>) {
    let tx = d.sender();
    let part = &d.parts().clear_data;
    r.section(t("clear.title"));
    let (help, chosen_label, all_label) = (t("clear.help"), t("clear.chosen"), t("clear.all"));
    let mut texts = vec![t("clear.title"), help, chosen_label, all_label];
    texts.extend(part.offered().iter().flat_map(|kind| [t(kind.label()), t(kind.help())]));
    if !r.visible(&texts) {
        return;
    }
    let p = r.p();
    r.add(help_text(help, p));
    for (at, &kind) in part.offered().iter().enumerate() {
        let id = SharedString::from(format!("clear-kind-{at}"));
        let check = checkbox(id, part.chosen(kind), "", p).on_click(cx.listener(move |this, _, _, cx| {
            this.parts_mut().clear_data.toggle(kind);
            cx.notify();
        }));
        r.setting(t(kind.label()), t(kind.help()), check);
    }
    let line = div().flex().items_center().gap(px(m::SETTINGS_SPACE_M)).pt(px(m::SETTINGS_SPACE_S));
    let chosen = if part.busy() || !part.any_chosen() {
        disabled_button("clear-chosen", chosen_label, p)
    } else {
        let tx = tx.clone();
        primary_button("clear-chosen", chosen_label, p).on_click(cx.listener(move |this, _, _, cx| {
            this.parts_mut().clear_data.clear_chosen(tx.clone(), cx);
            cx.notify();
        }))
    };
    let all = if part.busy() {
        disabled_button("clear-all", all_label, p)
    } else {
        button("clear-all", all_label, p).on_click(cx.listener(move |this, _, _, cx| {
            this.parts_mut().clear_data.clear_all(tx.clone(), cx);
            cx.notify();
        }))
    };
    r.add(line.child(chosen).child(all));
    if let Some(shown) = part.message() {
        let color = match shown.severity {
            Severity::Error => Tone::Error.color(p),
            Severity::Info => p.text_secondary,
        };
        r.add(help_text(shown.text.to_string(), p).text_color(color));
    }
}
