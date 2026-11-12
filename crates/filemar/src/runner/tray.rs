//! The tray icon (`Platform::create_tray`): a click brings the windows back, its menu opens a new window or quits.
//! Windows minimized to the tray, or the last one closed while filemar keeps running there, wait in
//! [`Runner::hidden`](super::Runner): GPUI cannot hide a window, so it closes (its shells parked) and opens again.

use super::{Inbound, Runner};
use crate::shared::Shared;
use crate::windows::{self, Windows};
use filemar_core::session::WindowSession;
use filemar_platform::{TrayEvent, TraySpec};
use gpui::{App, BorrowAppContext as _};
use std::sync::Arc;

const TRAY_NEW_WINDOW: u32 = 1;
const TRAY_EXIT: u32 = 2;

pub(super) fn create(cx: &mut App) {
    let Some(icon) = filemar_platform::image_util::decode(include_bytes!("../../../../assets/linux/filemar.png"), 64)
    else {
        return;
    };
    let spec = TraySpec {
        tooltip: filemar_core::APP_NAME.to_owned(),
        icon,
        menu: vec![
            (TRAY_NEW_WINDOW, filemar_core::i18n::t("New window").into()),
            (0, String::new()),
            (TRAY_EXIT, filemar_core::i18n::t("Exit").into()),
        ],
    };
    let inbox = cx.global::<Runner>().inbox.clone();
    let on_event = Arc::new(move |event| {
        let _ = inbox.unbounded_send(Inbound::Tray(event));
    });
    match Shared::get(cx).platform.create_tray(spec, on_event) {
        Ok(tray) => {
            cx.global_mut::<Runner>().tray = Some(tray);
            cx.update_global::<Shared, _>(|s, _| s.tray = true);
        }
        Err(e) => crate::notice::error(filemar_core::tf!("The tray icon cannot be shown: {}", e)),
    }
}

/// Shows or removes the tray icon after the setting changed. Windows waiting in the tray come back first.
pub(super) fn sync(cx: &mut App) {
    let wanted = Shared::get(cx).settings.show_tray_icon;
    match (wanted, cx.global::<Runner>().tray.is_some()) {
        (true, false) => create(cx),
        (false, true) => {
            show_hidden(cx);
            cx.global_mut::<Runner>().tray = None;
            cx.update_global::<Shared, _>(|s, _| s.tray = false);
        }
        _ => {}
    }
}

pub(super) fn on_event(event: TrayEvent, cx: &mut App) {
    match event {
        TrayEvent::Activate => {
            show_hidden(cx);
            if let Some(handle) = Windows::get(cx).focus_order.last().and_then(|id| Windows::get(cx).handle_of(id)) {
                windows::open::activate(handle, cx);
            }
        }
        TrayEvent::Menu(TRAY_NEW_WINDOW) => windows::open_bundle(super::outside::home_bundle(), None, None, cx),
        TrayEvent::Menu(TRAY_EXIT) => super::exit::try_exit(None, cx),
        TrayEvent::Menu(_) => {}
    }
}

/// Opens the windows waiting in the tray again (their parked shells go back to their tabs).
pub(super) fn show_hidden(cx: &mut App) {
    let hidden = match cx.try_global::<Runner>() {
        Some(r) if !r.hidden.is_empty() => std::mem::take(&mut cx.global_mut::<Runner>().hidden),
        _ => return,
    };
    for session in hidden {
        windows::open_window(session, cx);
    }
}

/// Whether minimizing a window hides it in the tray (a tray icon exists and the setting is on).
pub fn minimize_to_tray(cx: &App) -> bool {
    let tray = Runner::try_get(cx).is_some_and(|r| r.tray.is_some());
    tray && Shared::get(cx).settings.minimize_to_tray
}

/// Whether closing the last window leaves filemar running in the tray.
pub fn keeps_running_in_tray(cx: &App) -> bool {
    let tray = Runner::try_get(cx).is_some_and(|r| r.tray.is_some());
    tray && Shared::get(cx).settings.keep_running_in_tray
}

/// Window `id` goes into the tray with its state `session` (shells parked); the caller removes the window.
pub fn hide_window(session: WindowSession, id: &str, cx: &mut App) {
    windows::forget(id, cx);
    if let Some(runner) = cx.try_global::<Runner>().is_some().then(|| cx.global_mut::<Runner>()) {
        runner.hidden.push(session);
    }
    windows::session::schedule_save(cx);
}
