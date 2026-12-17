//! "Dates and times" on the files page: the format (presets, relative, own pattern), seconds on or off, and an
//! example of the result. The pattern field checks its input while typing; only a valid pattern reaches the
//! settings, so the dates keep the last valid one until the input is fixed.

use super::dialog::{SettingsDialog, SettingsEvent};
use super::parts::fields::Field;
use super::rows::Rows;
use super::setting_id::AppSetting;
use crate::widgets::controls::help_text;
use crate::widgets::modal;
use crate::widgets::{InputEvent, TextInput, text_field};
use filemar_core::settings::Settings;
use filemar_fs::listing::{DATE_PATTERN_EXAMPLE, DateFormat, DatePattern, DateStyleKind};
use filemar_fs::time::Timestamp;
use filemar_i18n::{language, t};
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::metrics as m;
use gpui::{AppContext as _, Context, Entity, IntoElement as _, ParentElement as _, Styled as _, Window, div, px};
use std::time::Duration;

pub(crate) fn rows(
    r: &mut Rows,
    s: &Settings,
    d: &mut SettingsDialog,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    r.section(t("prefs.dates_times"));
    let kind = s.appearance.dates.style().kind();
    r.choice(
        AppSetting::DateFormat,
        t("prefs.date_format"),
        "",
        kind,
        |s, v: DateStyleKind| s.appearance.dates.choose(v),
        cx,
    );
    let p = r.p();
    if kind == DateStyleKind::Custom {
        let label = t("prefs.pattern");
        let help = t("prefs.chrono_strftime_codes_y");
        if r.visible(&[label, help]) {
            let field = pattern_field(&mut d.parts_mut().fields.date_pattern, s, window, cx);
            let mut notes = Vec::new();
            if DatePattern::new(field.read(cx).text()).is_none() {
                let error = t("prefs.pattern_not_valid_kept");
                notes.push(help_text(error, p).text_color(Tone::Error.color(p)).into_any_element());
            }
            notes.push(help_text(help, p).into_any_element());
            r.setting_notes(label, notes, text_field(&field, p, window, cx).w(px(m::SETTINGS_CHOICE_WIDTH)));
        }
    }
    let label = t("prefs.show_seconds");
    r.toggle(AppSetting::DateSeconds, label, "", s.appearance.dates.seconds, |s, v| s.appearance.dates.seconds = v);
    let label = t("prefs.example");
    if r.visible(&[label]) {
        // A fixed moment a little earlier today shows what the list will look like.
        let now = Timestamp::now();
        let mut example = String::new();
        let earlier = now.checked_sub(Duration::from_secs(7 * 60));
        DateFormat::new(&s.appearance.dates, language()).write(earlier, now, &mut example);
        r.setting(label, "", div().text_color(p.text_secondary).child(example));
    }
}

fn pattern_field(
    slot: &mut Option<Field>,
    s: &Settings,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) -> Entity<TextInput> {
    if let Some((field, _)) = slot {
        return field.clone();
    }
    let field = cx.new(|cx| TextInput::new(window, cx).on_layer(modal::layer()).with_placeholder(DATE_PATTERN_EXAMPLE));
    let text = s.appearance.dates.pattern().map_or_else(String::new, |p| p.as_str().to_owned());
    field.update(cx, |f, cx| f.set_text(text, cx));
    let sub = cx.subscribe(&field, |d, field, e: &InputEvent, cx| match e {
        InputEvent::Changed => {
            if let Some(pattern) = DatePattern::new(field.read(cx).text()) {
                d.change_typed(cx, |s| s.appearance.dates.set_pattern(pattern));
            }
            // The note under the field follows the input.
            cx.notify();
        }
        InputEvent::Cancel => cx.emit(SettingsEvent::Close),
        _ => {}
    });
    *slot = Some((field.clone(), sub));
    field
}
