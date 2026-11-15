//! "Dates and times" on the files page: the format (presets, relative, own pattern), seconds on or off, and an
//! example of the result. The pattern field checks its input while typing; an invalid pattern is kept but shows
//! ISO until it is fixed.

use super::SettingsDialog;
use super::rows::{Rows, update_settings_typed};
use crate::theme::metrics as m;
use crate::widgets::controls::{error_color, help_text};
use crate::widgets::{InputEvent, TextInput, text_field};
use filemar_core::datetime::{self, DateFormat, DateStyle, PATTERN_EXAMPLE};
use filemar_core::i18n::{language, t};
use filemar_core::settings::Settings;
use gpui::{
    AppContext as _, Context, Entity, IntoElement as _, ParentElement as _, Styled as _, Subscription, Window, div, px,
};

/// The pattern field (created when first shown).
pub type PatternField = Option<(Entity<TextInput>, Subscription)>;

pub fn rows(r: &mut Rows, s: &Settings, d: &mut SettingsDialog, window: &mut Window, cx: &mut Context<SettingsDialog>) {
    r.section(t("Dates and times"));
    let styles = DateStyle::ALL.map(|style| (style, t(style.label())));
    r.choice(t("Date format"), "", s.dates.style, &styles, |s, v| s.dates.style = v, cx);
    let p = r.p;
    if s.dates.style == DateStyle::Custom {
        let label = t("Pattern");
        let help = t("chrono / strftime codes: %Y year, %m month, %d day, %H hour, %M minute, %S second, %a weekday.");
        if r.visible(&[label, help]) {
            let field = pattern_field(&mut d.date_pattern, s, window, cx);
            let mut notes = Vec::new();
            if !s.dates.pattern.is_empty() && !datetime::pattern_valid(&s.dates.pattern) {
                let error = t("This pattern is not valid; ISO dates are shown.");
                notes.push(help_text(error, p).text_color(error_color(p)).into_any_element());
            }
            notes.push(help_text(help, p).into_any_element());
            r.setting_notes(label, notes, text_field(&field, p, window, cx).w(px(m::SETTINGS_CHOICE_WIDTH)));
        }
    }
    r.toggle(t("Show seconds"), "", s.dates.seconds, |s, v| s.dates.seconds = v);
    let label = t("Example");
    if r.visible(&[label]) {
        // A fixed moment a little earlier today shows what the list will look like.
        let now = datetime::now();
        let mut example = String::new();
        DateFormat::new(&s.dates, language()).write(now - 7 * 60, now, &mut example);
        r.setting(label, "", div().text_color(p.text_secondary).child(example));
    }
}

fn pattern_field(
    slot: &mut PatternField,
    s: &Settings,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) -> Entity<TextInput> {
    if let Some((field, _)) = slot {
        return field.clone();
    }
    let field = cx.new(|cx| TextInput::new(window, cx).with_placeholder(PATTERN_EXAMPLE));
    field.update(cx, |f, cx| f.set_text(s.dates.pattern.clone(), cx));
    let sub = cx.subscribe(&field, |d, field, e: &InputEvent, cx| match e {
        InputEvent::Changed => {
            let text = field.read(cx).text().to_owned();
            update_settings_typed(d, cx, |s| s.dates.pattern = text);
        }
        InputEvent::Cancel => cx.emit(super::SettingsEvent::Close),
        _ => {}
    });
    *slot = Some((field.clone(), sub));
    field
}
