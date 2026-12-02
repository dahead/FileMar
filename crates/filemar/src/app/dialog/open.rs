//! The modal dialogs' entry points of the window: the settings and confirmations. The other dialogs are opened by
//! the part they answer (`dialog::Ask`).

use super::{Ask, DialogHost, Kind};
use crate::app::dialog;
use crate::app::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use crate::commands::Cmd;

use crate::prefs::{Page, SettingsDialog, SettingsEvent};
use crate::shared::Shared;
use gpui::{App, AppContext as _, Window};

impl DialogHost {
    /// Opens the settings on `page` scrolled to the section headed by message id `section`, or switches the open
    /// settings to it.
    pub(in crate::app) fn open_settings(&mut self, page: Page, section: Option<&'static str>, wcx: &mut WinCx<'_, '_>) {
        if self.show_settings_page(page, section, wcx.window, wcx.cx) {
            return;
        }
        let groups = super::super::group_host::WindowGroups::shared(wcx.read.id());
        let updates = super::super::update_host::SharedUpdates::shared();
        let renderer = renderer_name(wcx.window);
        let weak = wcx.cx.weak_entity();
        let tag_host = super::super::tagging::window_tags(weak.clone());
        let sync_host = super::super::sync::window_sync(weak.clone());
        let saved_search_host = super::super::saved_searches::window_saved_searches(weak);
        let window = &mut *wcx.window;
        let dialog = wcx.cx.new(|cx| {
            let mut d = SettingsDialog::new(page, renderer, groups, updates, window, cx);
            d.set_tag_host(tag_host);
            d.set_sync_host(sync_host);
            d.set_saved_search_host(saved_search_host);
            if let Some(section) = section {
                d.scroll_to_section(section);
            }
            d
        });
        let kind = Kind::Settings(dialog.clone());
        let close = |d: &mut DialogHost, _: &SettingsEvent, wcx: &mut WinCx<'_, '_>| d.close(wcx);
        let ask = Ask::new(dialog, kind, true, |_| Some(SettingsEvent::Close), dialog::at, close);
        wcx.request(WindowRequest::Dialog(ask));
    }
}

impl CommandTarget for DialogHost {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        let (page, section) = match cmd {
            Cmd::Settings => (Page::General, None),
            Cmd::EditCustomCommands => (Page::Commands, None),
            Cmd::CloudSettings => (Page::Cloud, None),
            Cmd::KeyboardShortcuts => (Page::Shortcuts, None),
            Cmd::About => (Page::About, None),
            Cmd::EditTags => (Page::Navigation, Some(crate::prefs::TAGS_SECTION)),
            Cmd::CheckForUpdates => {
                Shared::get(wcx.cx).update().check_now();
                (Page::Updates, None)
            }
            _ => return,
        };
        self.open_settings(page, section, wcx);
    }

    fn enabled(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }

    fn checked(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }
}

/// The graphics adapter GPUI renders with (About page): its name and driver, marked when it is a software adapter.
fn renderer_name(window: &Window) -> String {
    let Some(gpu) = window.gpu_specs() else { return String::from("GPUI") };
    let device = [gpu.device_name.as_str(), gpu.driver_name.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let name = if device.is_empty() { String::from("GPUI") } else { format!("GPUI, {device}") };
    if gpu.is_software_emulated { filemar_i18n::tf!("app.software_no_graphics_card", name) } else { name }
}
