//! Updates page: automatic checks, the state of the update (check, download with progress, restart) and extra
//! update sources. The work runs in the self-update (another port stage); this page shows it through an
//! [`UpdateHost`] and starts the next step. [`StubUpdates`] stands in until the update port provides the real one.

use super::SettingsDialog;
use super::rows::{Rows, update_settings};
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
use std::cell::RefCell;
use std::rc::Rc;

/// Where the update stands (the egui app's `update::Phase`).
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

/// What the updates page needs from the self-update. The host refreshes the windows when its state changes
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

/// A stand-in host: checking finds filemar up to date.
#[derive(Default)]
pub struct StubUpdates {
    state: RefCell<UpdateState>,
}

impl StubUpdates {
    pub fn shared() -> Rc<dyn UpdateHost> {
        Rc::new(StubUpdates::default())
    }
}

impl UpdateHost for StubUpdates {
    fn state(&self, _: &App) -> UpdateState {
        self.state.borrow().clone()
    }
    fn managed(&self, _: &App) -> bool {
        false
    }
    fn busy(&self, _: &App) -> bool {
        false
    }
    fn check_now(&self, cx: &mut App) {
        let now = chrono::Local::now().format("%H:%M").to_string();
        *self.state.borrow_mut() = UpdateState { phase: UpdatePhase::UpToDate, checked_at: Some(now) };
        cx.refresh_windows();
    }
    fn download(&self, _: &mut App) {}
    fn cancel(&self, _: &mut App) {}
    fn skip(&self, _: &mut App) {}
    fn install(&self, _: &mut App) {}
}

pub fn rows(
    r: &mut Rows,
    s: &Settings,
    host: Rc<dyn UpdateHost>,
    d: &mut SettingsDialog,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    let p = r.p;
    r.section(t("New versions"));
    r.toggle(
        t("Check for updates automatically"),
        t("20 seconds after the start and every 4 hours. Nothing is downloaded without asking."),
        s.check_for_updates,
        |s, v| s.check_for_updates = v,
    );
    if r.visible(&[t("Check now"), t("Update now"), t("Version"), t("Skip this version")]) {
        r.add(state(&host, p, cx).pt(px(6.0)));
    }

    r.section(t("Update sources"));
    let help = t("filemar looks for new versions on Codeberg. Network folders or web addresses that hold a \
                  filemar-update-….json can be added, separated by semicolons; the newest version of all sources wins.");
    if r.visible(&[t("Update sources"), help]) {
        let field = sources_field(d, s, window, cx);
        r.add(text_field(&field, p, window, cx).w(px(m::SETTINGS_LABEL_WIDTH + m::SETTINGS_CHOICE_WIDTH)));
        r.add(help_text(help, p));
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
    let sub = cx.subscribe(&field, |_, field, e: &InputEvent, cx| match e {
        InputEvent::Changed => {
            let text = field.read(cx).text().to_owned();
            update_settings(cx, |s| s.update_url = text);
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
    let mut out = div().flex().flex_col().gap(px(6.0));
    let mut can_check = true;
    let line: AnyElement = match &phase {
        UpdatePhase::Idle => div().child(tf!("filemar {} – not checked for updates yet.", current)).into_any_element(),
        UpdatePhase::Checking => {
            can_check = false;
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(busy_indicator("checking", 80.0, p))
                .child(t("Looking for updates …"))
                .into_any_element()
        }
        UpdatePhase::UpToDate => div().child(tf!("filemar {} is up to date.", current)).into_any_element(),
        UpdatePhase::Available(release) => {
            let mut block = release_view(release, p);
            if managed {
                let platform = Shared::get(cx).platform;
                block = block
                    .child(help_text(
                        t("This copy of filemar was installed by a package manager, which also updates it."),
                        p,
                    ))
                    .child(div().flex().child(button("download-page", t("Open download page"), p).on_click(
                        move |_, _, _| {
                            crate::dialogs::spawn_worker("open-releases", move || {
                                if let Err(e) = platform.open(std::path::Path::new(RELEASES_PAGE), ParentWindow(0)) {
                                    eprintln!("cannot open {RELEASES_PAGE}: {e}");
                                }
                            });
                        },
                    )));
            } else {
                block = block.child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(primary_button("update-now", t("Update now"), p).on_click(act(|h, cx| h.download(cx))))
                        .child(button("skip", t("Skip this version"), p).on_click(act(|h, cx| h.skip(cx)))),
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
                .gap(px(6.0))
                .child(tf!("Downloading filemar {} …", release.version))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(progress_bar(fraction, m::SETTINGS_CHOICE_WIDTH * 1.5, p))
                        .child(help_text(tf!("{} of {} MB", mb(*done), mb(*total)), p))
                        .child(button("cancel-download", t("Cancel"), p).on_click(act(|h, cx| h.cancel(cx)))),
                )
                .into_any_element()
        }
        UpdatePhase::Ready { release } => {
            can_check = false;
            let busy = host.busy(cx);
            let restart = primary_button("restart", t("Restart filemar now"), p);
            let restart = if busy { restart.opacity(0.5) } else { restart.on_click(act(|h, cx| h.install(cx))) };
            let note = if busy {
                t("Waiting for the file operations to finish.")
            } else {
                t("Windows and tabs come back after the restart.")
            };
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tf!("filemar {} is ready to be installed.", release.version)),
                )
                .child(div().flex().items_center().gap(px(12.0)).child(restart).child(help_text(note, p)))
                .into_any_element()
        }
        UpdatePhase::Failed { message, release } => {
            let mut block =
                div().flex().flex_col().gap(px(6.0)).child(div().text_color(error_color(p)).child(message.clone()));
            if release.is_some() && !managed {
                block = block.child(
                    div().flex().child(button("retry", t("Try again"), p).on_click(act(|h, cx| h.download(cx)))),
                );
            }
            block.into_any_element()
        }
    };
    out = out.child(line);
    let check = button("check-now", t("Check now"), p);
    let check = if can_check {
        check.on_click(act(|h, cx| h.check_now(cx)))
    } else {
        crate::widgets::controls::disabled_button("check-now", t("Check now"), p)
    };
    let mut row = div().flex().items_center().gap(px(12.0)).pt(px(4.0)).child(check);
    if let Some(at) = checked_at {
        row = row.child(help_text(tf!("Last checked at {}", at), p));
    }
    out.child(row)
}

fn release_view(release: &Release, p: &crate::theme::Palette) -> Div {
    let mut details = tf!("Installed: {}", filemar_core::VERSION);
    if !release.date.is_empty() {
        details.push_str(" · ");
        details.push_str(&tf!("released {}", release.date));
    }
    let mut block = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(tf!("filemar {} is available", release.version)))
        .child(help_text(details, p));
    if !release.notes.trim().is_empty() {
        block = block.child(div().child(release.notes.trim().to_owned()));
    }
    block
}

fn mb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / (1024.0 * 1024.0))
}
