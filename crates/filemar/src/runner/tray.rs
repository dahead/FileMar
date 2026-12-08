//! The tray icon (`System::create_tray`): a click brings the windows back, its menu opens a new window or quits.
//! Windows minimized to the tray, or the last one closed while filemar keeps running there, wait in
//! the runner's state: GPUI cannot hide a window, so it closes (its shells parked) and opens again.

use super::state::{Inbound, Runner};
use crate::app_state::settings_store::SettingsStore;
use crate::window_list::{OpenWindow, Windows};
use crate::windows;
use filemar_platform::{TrayEntryId, TrayItem, TraySpec};
use gpui::App;
use std::sync::Arc;

/// What the tray icon's menu offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TrayCommand {
    NewWindow,
    Exit,
}

impl TrayCommand {
    const ALL: [TrayCommand; 2] = [TrayCommand::NewWindow, TrayCommand::Exit];

    /// The name the platform's tray gives back when the entry is chosen.
    fn id(self) -> TrayEntryId {
        match self {
            TrayCommand::NewWindow => TrayEntryId(1),
            TrayCommand::Exit => TrayEntryId(2),
        }
    }

    /// The command the tray names `id`; `None` for an id no entry of the menu carries.
    pub(super) fn of(id: TrayEntryId) -> Option<TrayCommand> {
        TrayCommand::ALL.into_iter().find(|command| command.id() == id)
    }

    fn entry(self) -> TrayItem {
        let label = match self {
            TrayCommand::NewWindow => filemar_i18n::t("common.new_window"),
            TrayCommand::Exit => filemar_i18n::t("common.exit"),
        };
        TrayItem::Entry { id: self.id(), label: label.into() }
    }
}

pub(super) fn create(cx: &mut App) {
    let Some(icon) = filemar_platform::decode_image(include_bytes!("../../../../assets/linux/filemar.png"), 64) else {
        return;
    };
    let spec = TraySpec {
        tooltip: filemar_core::APP_NAME.to_owned(),
        icon,
        menu: vec![TrayCommand::NewWindow.entry(), TrayItem::Separator, TrayCommand::Exit.entry()],
    };
    let inbox = cx.global::<Runner>().inbox().clone();
    let on_event = Arc::new(move |event| {
        let _ = inbox.unbounded_send(Inbound::Tray(event));
    });
    match filemar_platform::current().system().create_tray(spec, on_event) {
        Ok(tray) => {
            cx.global_mut::<Runner>().set_tray(Some(tray));
        }
        Err(e) => filemar_ui_base::notice::error(filemar_i18n::tf!("app.tray_icon_cannot_shown", e)),
    }
}

/// Shows or removes the tray icon after the setting changed. Windows waiting in the tray come back first.
pub(super) fn sync(cx: &mut App) {
    let wanted = SettingsStore::read(cx).windows.tray_icon();
    match (wanted, cx.global::<Runner>().has_tray()) {
        (true, false) => create(cx),
        (false, true) => {
            show_hidden(cx);
            cx.global_mut::<Runner>().set_tray(None);
        }
        _ => {}
    }
}

/// A click on the icon: the windows waiting in the tray come back and the one used last gets the focus.
pub(super) fn activate(cx: &mut App) {
    show_hidden(cx);
    let last = Windows::get(cx).focus_order.last().and_then(|id| Windows::get(cx).handle_of(id));
    if let Some(handle) = last.and_then(windows::root) {
        windows::open::activate(handle, cx);
    }
}

/// Opens the windows waiting in the tray again (their parked shells go back to their tabs).
pub(super) fn show_hidden(cx: &mut App) {
    let hidden = match Runner::try_get_mut(cx) {
        Some(r) if r.has_hidden() => r.take_hidden(),
        _ => return,
    };
    for window in hidden {
        windows::open_window(window, cx);
    }
}

/// Whether closing the last window leaves filemar running in the background (a tray icon exists and the setting is
/// on).
pub(super) fn runs_in_background(cx: &App) -> bool {
    let tray = Runner::try_get(cx).is_some_and(Runner::has_tray);
    tray && SettingsStore::read(cx).windows.run_in_background
}

/// Window `id` goes into the tray, to open again as `window` (its tabs keep their parked shells and compare views);
/// the caller removes the window.
pub(super) fn hide_window(window: OpenWindow, id: &filemar_core::session::WindowId, cx: &mut App) {
    crate::window_list::forget(id, cx);
    if let Some(runner) = Runner::try_get_mut(cx) {
        runner.hide(window);
    }
    crate::window_list::schedule_save(cx);
}
