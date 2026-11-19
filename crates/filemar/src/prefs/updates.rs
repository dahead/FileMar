//! The updates: on the about page below the version the state of the update (check, download with progress,
//! restart) and the automatic checks, on the Expert page the extra update sources. The work runs in the self-update
//! (`crate::update`); the about page shows it through an
//! [`UpdateHost`] (`app/update_host.rs`) and starts the next step.

use super::SettingsDialog;
use super::rows::{Rows, update_settings_typed};
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::controls::{busy_indicator, error_color, help_text, progress_bar};
use crate::widgets::{InputEvent, TextInput, button, primary_button, text_field};
use filemar_core::i18n::t;
use filemar_core::settings::Settings;
use filemar_core::tf;
use filemar_core::update::{RELEASES_PAGE, Release};
use filemar_platform::ParentWindow;
use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FontWeight, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use std::rc::Rc;

/// Where the update stands.
#[derive(Clone, Debug, Default)]
pub enum UpdatePhase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading {
        release: Release,
        done: u64,
        total: u64,
    },
    Ready {
        release: Release,
    },
    Failed {
        message: String,
        release: Option<Release>,
    },
}

#[derive(Clone, Debug, Default)]
pub struct UpdateState {
    pub phase: UpdatePhase,
    /// "14:05" of the last check.
    pub checked_at: Option<String>,
}

/// What the about page's updates need from the self-update. The host refreshes the windows when its state changes
/// (download progress), so the page follows.
pub trait UpdateHost {
    fn state(&self, cx: &App) -> UpdateState;
    /// Installed by a package manager: filemar only points to the new version.
    fn managed(&self, cx: &App) -> bool;
    /// File operations are running (restarting waits for them).
    fn busy(&self, cx: &App) -> bool;
    fn check_now(&self, cx: &mut App);
    fn download(&self, cx: &mut App);
    fn cancel(&self, cx: &mut App);
    /// Skip the available version (stored in the settings).
    fn skip(&self, cx: &mut App);
    /// Restart into the downloaded version.
    fn install(&self, cx: &mut App);
}

/// The state of the update with the buttons for the next step, then the automatic checks (inside the about page's
/// Version section).
pub fn version_rows(r: &mut Rows, s: &Settings, host: &Rc<dyn UpdateHost>, cx: &mut Context<SettingsDialog>) {
    if r.visible(&[t("prefs.check_now"), t("prefs.update_now"), t("prefs.version"), t("prefs.skip_version")]) {
        r.add(state(host, r.p, cx));
        r.end_row();
    }
    r.toggle(
        t("prefs.check_updates_automatically"),
        t("prefs.update_check_times_help"),
        s.check_for_updates,
        |s, v| s.check_for_updates = v,
    );
}

/// Where else filemar looks for new versions (Expert page).
pub fn sources_rows(
    r: &mut Rows,
    s: &Settings,
    d: &mut SettingsDialog,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    let p = r.p;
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
    if let Some((field, _)) = &d.update_url {
        return field.clone();
    }
    let field = cx.new(|cx| {
        TextInput::new(window, cx).with_placeholder("\\\\server\\share\\filemar; https://example.org/filemar/")
    });
    field.update(cx, |f, cx| f.set_text(s.update_url.clone(), cx));
    let sub = cx.subscribe(&field, |d, field, e: &InputEvent, cx| match e {
        InputEvent::Changed => {
            let text = field.read(cx).text().to_owned();
            update_settings_typed(d, cx, |s| s.update_url = text);
        }
        InputEvent::Cancel => cx.emit(super::SettingsEvent::Close),
        _ => {}
    });
    d.update_url = Some((field.clone(), sub));
    field
}

/// The current state with the buttons for the next step.
fn state(host: &Rc<dyn UpdateHost>, p: &crate::theme::Palette, cx: &mut Context<SettingsDialog>) -> Div {
    let current = filemar_core::VERSION;
    let UpdateState { phase, checked_at } = host.state(cx);
    let managed = host.managed(cx);
    let act = |f: fn(&dyn UpdateHost, &mut App)| {
        let host = host.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| f(host.as_ref(), cx)
    };
    let mut out = div().flex().flex_col().gap(px(m::SETTINGS_SPACE_M));
    let mut can_check = true;
    let line: AnyElement = match &phase {
        UpdatePhase::Idle => div().child(tf!("prefs.filemar_not_checked_updates", current)).into_any_element(),
        UpdatePhase::Checking => {
            can_check = false;
            div()
                .flex()
                .items_center()
                .gap(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S))
                .child(busy_indicator(80.0, p))
                .child(t("prefs.looking_updates"))
                .into_any_element()
        }
        UpdatePhase::UpToDate => div().child(tf!("prefs.filemar_up_date", current)).into_any_element(),
        UpdatePhase::Available(release) => {
            let mut block = release_view(release, p);
            if managed {
                let platform = Shared::get(cx).platform;
                block = block.child(help_text(t("prefs.copy_filemar_was_installed"), p)).child(div().flex().child(
                    button("download-page", t("prefs.open_download_page"), p).on_click(move |_, _, _| {
                        crate::dialogs::spawn_worker("open-releases", move || {
                            if let Err(e) = platform.open(std::path::Path::new(RELEASES_PAGE), ParentWindow(0)) {
                                crate::notice::error(filemar_core::tf!("common.cannot_open", RELEASES_PAGE, e));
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
        UpdatePhase::Downloading { release, done, total } => {
            can_check = false;
            let fraction = if *total > 0 { (*done as f32 / *total as f32).min(1.0) } else { 0.0 };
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
                        .child(progress_bar(fraction, m::SETTINGS_CHOICE_WIDTH * 1.5, p))
                        .child(help_text(tf!("prefs.download_progress_mb", mb(*done), mb(*total)), p))
                        .child(button("cancel-download", t("common.cancel"), p).on_click(act(|h, cx| h.cancel(cx)))),
                )
                .into_any_element()
        }
        UpdatePhase::Ready { release } => {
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
        UpdatePhase::Failed { message, release } => {
            let mut block = div()
                .flex()
                .flex_col()
                .gap(px(m::SETTINGS_SPACE_M))
                .child(div().text_color(error_color(p)).child(message.clone()));
            if release.is_some() && !managed {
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
    if let Some(at) = checked_at {
        row = row.child(help_text(tf!("prefs.last_checked", at), p));
    }
    out.child(row)
}

fn release_view(release: &Release, p: &crate::theme::Palette) -> Div {
    let mut details = tf!("prefs.installed", filemar_core::VERSION);
    if !release.date.is_empty() {
        details.push_str(" · ");
        details.push_str(&tf!("prefs.released", release.date));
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

fn mb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / (1024.0 * 1024.0))
}
