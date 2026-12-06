//! The modal dialogs' entry points of the window: the settings and confirmations. The other dialogs are opened by
//! the part they answer (`dialog::Ask`).

use super::{Ask, DialogHost, Kind};
use crate::app::dialog;
use crate::app::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use crate::commands::Cmd;
use crate::update::Updater;

use crate::prefs::{Page, SettingsAt, SettingsDialog, SettingsEvent, SettingsSection};
use gpui::{App, AppContext as _, Window};

impl DialogHost {
    /// Opens the settings at a page or a section of one, or switches the open settings there.
    pub(in crate::app) fn open_settings(&mut self, at: impl Into<SettingsAt>, wcx: &mut WinCx<'_, '_>) {
        let at = at.into();
        if self.show_settings(at, wcx.window, wcx.cx) {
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
            let mut d = SettingsDialog::new(at, renderer, groups, updates, window, cx);
            d.set_tag_host(tag_host);
            d.set_sync_host(sync_host);
            d.set_saved_search_host(saved_search_host);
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
        let at = match cmd {
            Cmd::Settings => SettingsAt::Page(Page::General),
            Cmd::EditCustomCommands => SettingsAt::Page(Page::Commands),
            Cmd::CloudSettings => SettingsAt::Page(Page::Cloud),
            Cmd::KeyboardShortcuts => SettingsAt::Page(Page::Shortcuts),
            Cmd::About => SettingsAt::Page(Page::About),
            Cmd::EditTags => SettingsAt::Section(SettingsSection::Tags),
            Cmd::CheckForUpdates => {
                Updater::get(wcx.cx).check_now();
                SettingsAt::Page(Page::Updates)
            }
            _ => return,
        };
        self.open_settings(at, wcx);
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
