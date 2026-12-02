//! The navigation pane's actions: going to a row's folder, opening its file, the sections, the network locations and
//! cloud accounts, mounting a volume ([`NavPane::act`]); connecting and the sync pairs go to the item actions as
//! requests.

use super::dialog;
use super::item_actions::{self, ItemActions};
use super::nav_pane::NavPane;
use super::part::{WinCx, WindowRequest};
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::network::NetworkMonitor;
use crate::sidebar::SideAction;

impl NavPane {
    /// Carries out an action of the pane (a row's click, its menu); connecting and the sync pairs go to the item
    /// actions.
    pub(super) fn act(&mut self, action: SideAction, wcx: &mut WinCx<'_, '_>) {
        let settings = |cx: &mut gpui::App, f: &dyn Fn(&mut filemar_core::settings::Settings)| {
            SettingsStore::change(cx, |s| {
                f(s);
            });
        };
        match action {
            SideAction::ForgetServer(address) => settings(wcx.cx, &|s| s.tools.cloud.forget_server(&address)),
            // A location the network monitor knows to be unreachable shows a message instead of waiting for it.
            SideAction::Go(path) if NetworkMonitor::get(wcx.cx).unreachable(&path) => {
                let name = path.to_string_lossy().into_owned();
                wcx.request(WindowRequest::Message(filemar_i18n::tf!("nav.not_reachable_right_now", name), true));
                NetworkMonitor::get(wcx.cx).check_now();
            }
            SideAction::Go(path) => {
                wcx.later(workspace::at, move |w, wcx| w.go(path, wcx));
                wcx.request(WindowRequest::FocusList);
            }
            SideAction::GoNewTab(path) => wcx.later(workspace::at, move |w, wcx| w.open_in_new_tab(path, wcx)),
            // Among the sections the pane shows (empty ones are not there).
            SideAction::MoveSection(section, delta) => {
                let present: Vec<_> =
                    crate::sidebar::Section::ALL.into_iter().filter(|&s| self.sidebar.has_section(s)).collect();
                settings(wcx.cx, &|s| {
                    s.navigation.sidebar_sections.move_among(section, delta, &|x| present.contains(&x));
                });
            }
            SideAction::HideSection(section, hidden) => settings(wcx.cx, &|s| {
                s.navigation.sidebar_sections.set_hidden(section, hidden);
            }),
            SideAction::Manage(section) => {
                if let Some((page, heading)) = crate::prefs::Page::managing(section) {
                    wcx.later(dialog::at, move |d, wcx| d.open_settings(page, Some(heading), wcx));
                }
            }
            // Opened like a double click in a list (on a worker; errors in the status bar).
            SideAction::OpenFile(path) => {
                if let Some(list) = wcx.read.active_list() {
                    list.read(wcx.cx).open_files(vec![path]);
                }
            }
            SideAction::ShowInFolder(path) => {
                if let (Some(folder), Some(name)) = (path.parent(), path.file_name()) {
                    let folder = folder.to_path_buf();
                    wcx.later(workspace::at, move |w, wcx| w.go(folder, wcx));
                    let names = vec![name.to_string_lossy().into_owned()];
                    wcx.later(workspace::at, move |w, wcx| w.select_names(names, wcx));
                    wcx.request(WindowRequest::FocusList);
                }
            }
            // On a worker, then the monitor checks again; an error goes to the status bar.
            SideAction::Reconnect(path, remote) => NetworkMonitor::get(wcx.cx).connect(path, Some(remote)),
            SideAction::Disconnect(path) if crate::remote_files::disconnect(&path) => {}
            SideAction::Disconnect(path) => NetworkMonitor::get(wcx.cx).connect(path, None),
            SideAction::HideCloud(id) => settings(wcx.cx, &|s| s.tools.cloud.set_account_hidden(&id, true)),
            SideAction::RefreshCloud => NetworkMonitor::get(wcx.cx).refresh_cloud(),
            // A volume that is not mounted is mounted, then shown.
            SideAction::Mount(device) => super::volumes::volume_op(super::volumes::VolumeOp::Mount(device), wcx),
            // A remembered server that is not connected: "Connect to server" with its address and user.
            SideAction::ConnectRemembered(address) => {
                let servers = &SettingsStore::read(wcx.cx).tools.cloud.servers;
                let user = servers.iter().find(|s| s.address == address).map(|s| s.user.clone()).unwrap_or_default();
                items(wcx, move |i, wcx| i.connect_remembered(address, user, wcx));
            }
            SideAction::ConnectServer(address, user) => {
                items(wcx, move |i, wcx| i.connect_remembered(address, user, wcx))
            }
            SideAction::SyncPair(id) => items(wcx, move |_, wcx| super::sync::sync_now(&id, wcx)),
            SideAction::EditPair(id) => items(wcx, move |_, wcx| super::sync::edit_pair(Some(&id), None, false, wcx)),
            SideAction::RemovePair(id) => items(wcx, move |_, wcx| super::sync::remove_pair(&id, false, wcx)),
            SideAction::NewPair => items(wcx, |_, wcx| super::sync::edit_pair(None, None, false, wcx)),
        }
        wcx.request(WindowRequest::Notify);
    }
}

/// Connecting and the sync pairs are the item actions'.
fn items(wcx: &mut WinCx<'_, '_>, call: impl FnOnce(&mut ItemActions, &mut WinCx<'_, '_>) + 'static) {
    wcx.later(item_actions::at, call);
}
