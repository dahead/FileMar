//! The updates page: the state of the update (check, download with progress, restart), the automatic checks and the
//! extra update sources. The work runs in the self-update (`crate::update`); the page shows it through an
//! [`UpdateHost`] and starts the next step.

use super::dialog::{SettingsDialog, SettingsEvent};
use super::hosts::{UpdateHost, UpdateState};
use super::rows::Rows;
use super::setting_id::AppSetting;
use crate::action_error::Action;
use crate::update::Phase;
use crate::widgets::controls::{busy_indicator, help_text, progress_bar};
use crate::widgets::modal;
use crate::widgets::{InputEvent, TextInput, button, primary_button, text_field};
use filemar_core::settings::Settings;
use filemar_core::update::{Release, releases_page};
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::metrics as m;
use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FontWeight, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use std::rc::Rc;

/// The state of the update with the buttons for the next step, the automatic checks, then where else filemar looks
/// for new versions.
pub(crate) fn rows(
    r: &mut Rows,
    s: &Settings,
    d: &mut SettingsDialog,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    let host = d.hosts().update.clone();
    r.section(t("prefs.updates"));
    if r.visible(&[t("prefs.check_now"), t("prefs.update_now"), t("prefs.version"), t("prefs.skip_version")]) {
        r.add(state(&host, r.p(), cx));
        r.end_row();
    }
    r.toggle(
        AppSetting::CheckForUpdates,
        t("prefs.check_updates_automatically"),
        t("prefs.update_check_times_help"),
        s.updates.check_for_updates,
        |s, v| s.updates.check_for_updates = v,
    );
    let p = r.p();
    r.section(t("prefs.update_sources"));
    let help = t("prefs.filemar_looks_new_versions");
    if r.visible(&[t("prefs.update_sources"), help]) {
        let field = sources_field(d, s, window, cx);
        r.setting_below(t("prefs.update_sources"), help, text_field(&field, p, window, cx).w_full());
    }
}

/// The update sources field (one line; semicolons separate the sources).
fn sources_field(
    d: &mut SettingsDialog,
    s: &Settings,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) -> Entity<TextInput> {
    if let Some((field, _)) = &d.parts().fields.update_url {
        return field.clone();
    }
    let field = cx.new(|cx| {
        TextInput::new(window, cx)
            .on_layer(modal::layer())
            .with_placeholder("\\\\server\\share\\filemar; https://example.org/filemar/")
    });
    field.update(cx, |f, cx| f.set_text(s.updates.sources.text(), cx));
    let sub = cx.subscribe(&field, |d, field, e: &InputEvent, cx| match e {
        InputEvent::Changed => {
            let text = field.read(cx).text().to_owned();
            d.change_typed(cx, |s| s.updates.sources = text.into());
        }
        InputEvent::Cancel => cx.emit(SettingsEvent::Close),
        _ => {}
    });
    d.parts_mut().fields.update_url = Some((field.clone(), sub));
    field
}

/// The current state with the buttons for the next step.
fn state(host: &Rc<dyn UpdateHost>, p: &filemar_ui_base::theme::Palette, cx: &mut Context<SettingsDialog>) -> Div {
    let current = filemar_core::VERSION;
    let UpdateState { phase, checked_at } = host.state(cx);
    let no_self_update = host.no_self_update(cx);
    let act = |f: fn(&dyn UpdateHost, &mut App)| {
        let host = host.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| f(host.as_ref(), cx)
    };
    let mut out = div().flex().flex_col().gap(px(m::SETTINGS_SPACE_M));
    let mut can_check = true;
    let line: AnyElement = match &phase {
        Phase::Idle => div().child(tf!("prefs.filemar_not_checked_updates", current)).into_any_element(),
        Phase::Checking => {
            can_check = false;
            div()
                .flex()
                .items_center()
                .gap(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S))
                .child(busy_indicator(80.0, p))
                .child(t("prefs.looking_updates"))
                .into_any_element()
        }
        Phase::UpToDate => div().child(tf!("prefs.filemar_up_date", current)).into_any_element(),
        Phase::Available(release) => {
            let mut block = release_view(release, p);
            if let Some(why) = no_self_update {
                let platform = filemar_platform::current();
                block = block.child(help_text(why.to_string(), p)).child(div().flex().child(
                    button("download-page", t("prefs.open_download_page"), p).on_click(move |_, _, _| {
                        filemar_ui_base::worker::spawn("open-releases", move || {
                            let page = releases_page();
                            if let Err(e) = platform.launcher().open_url(&page) {
                                filemar_ui_base::notice::failure(Action::OpenPage(page).failed(e));
                            }
                        });
                    }),
                ));
            } else {
                block = block.child(
                    div()
                        .flex()
                        .gap(px(m::SETTINGS_SPACE_M))
                        .child(
                            primary_button("update-now", t("prefs.update_now"), p)
                                .on_click(act(|h, cx| h.download(cx))),
                        )
                        .child(button("skip", t("prefs.skip_version"), p).on_click(act(|h, cx| h.skip(cx)))),
                );
            }
            block.into_any_element()
        }
        Phase::Downloading { release, done, total } => {
            can_check = false;
            let fraction = total.map_or(0.0, |total| (*done as f32 / total as f32).min(1.0));
            let progress = match total {
                Some(total) => tf!("prefs.download_progress", size(*done), size(*total)),
                None => size(*done),
            };
            div()
                .flex()
                .flex_col()
                .gap(px(m::SETTINGS_SPACE_M))
                .child(tf!("prefs.downloading_filemar", release.version))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S))
                        // The bar takes what the amount and the button leave, so the button stays inside a narrow page.
                        .child(
                            progress_bar(fraction, m::SETTINGS_CHOICE_WIDTH * 1.5, p)
                                .flex_1()
                                .min_w(px(m::SETTINGS_SPACE_M * 4.0))
                                .max_w(px(m::SETTINGS_CHOICE_WIDTH * 1.5)),
                        )
                        .child(help_text(progress, p).flex_none())
                        .child(
                            button("cancel-download", t("common.cancel"), p)
                                .flex_none()
                                .on_click(act(|h, cx| h.cancel(cx))),
                        ),
                )
                .into_any_element()
        }
        Phase::Ready { release, .. } => {
            can_check = false;
            let busy = host.busy(cx);
            let restart = primary_button("restart", t("prefs.restart_filemar_now"), p);
            let restart = if busy { restart.opacity(0.5) } else { restart.on_click(act(|h, cx| h.install(cx))) };
            let note = if busy { t("prefs.waiting_file_operations_finish") } else { t("prefs.windows_tabs_come_back") };
            div()
                .flex()
                .flex_col()
                .gap(px(m::SETTINGS_SPACE_M))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tf!("prefs.filemar_ready_installed", release.version)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S))
                        .child(restart)
                        .child(help_text(note, p)),
                )
                .into_any_element()
        }
        Phase::Failed { failure, release } => {
            let mut block = div()
                .flex()
                .flex_col()
                .gap(px(m::SETTINGS_SPACE_M))
                .child(div().text_color(Tone::Error.color(p)).child(failure.to_string()));
            if release.is_some() && no_self_update.is_none() {
                block = block.child(
                    div().flex().child(button("retry", t("prefs.try_again"), p).on_click(act(|h, cx| h.download(cx)))),
                );
            }
            block.into_any_element()
        }
    };
    out = out.child(line);
    let check = button("check-now", t("prefs.check_now"), p);
    let check = if can_check {
        check.on_click(act(|h, cx| h.check_now(cx)))
    } else {
        crate::widgets::controls::disabled_button("check-now", t("prefs.check_now"), p)
    };
    let mut row = div()
        .flex()
        .items_center()
        .gap(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S))
        .pt(px(m::SETTINGS_SPACE_S))
        .child(check);
    if let Some(at) = checked_at.and_then(|at| at.local()) {
        row = row.child(help_text(tf!("prefs.last_checked", at.format("%H:%M")), p));
    }
    out.child(row)
}

fn release_view(release: &Release, p: &filemar_ui_base::theme::Palette) -> Div {
    let mut details = tf!("prefs.installed", filemar_core::VERSION);
    if let Some(date) = release.date {
        details.push_str(" · ");
        details.push_str(&tf!("prefs.released", date));
    }
    let mut block = div()
        .flex()
        .flex_col()
        .gap(px(m::SETTINGS_SPACE_S))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(tf!("prefs.filemar_available", release.version)))
        .child(help_text(details, p));
    if !release.notes.trim().is_empty() {
        block = block.child(div().child(release.notes.trim().to_owned()));
    }
    block
}

fn size(bytes: u64) -> String {
    let mut text = String::new();
    filemar_ui_base::format::size_human(bytes, &mut text);
    text
}
