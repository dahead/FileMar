//! Servers, the item actions part's: Tools → Connect to server and Disconnect, and the remembered SFTP / FTP servers
//! in the navigation pane: a click connects without asking when the keys (or a password given earlier in this
//! session) are enough, else "Connect to server" opens with the address and the reason.

use super::dialog::{Ask, Kind};
use super::item_actions;
use super::item_actions::ItemActions;
use super::part::{WinCx, WindowRequest};
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::dialogs::connect_server::{ConnectEvent, ConnectServer};
use crate::network::NetworkMonitor;
use filemar_fs::server::{ServerAddress, UserName};
use gpui::AppContext as _;

impl ItemActions {
    /// A remembered server's entry: connects SFTP / FTP servers directly (on a worker); the others, and a server that
    /// needs the user, through the dialog.
    pub(super) fn connect_remembered(
        &mut self,
        address: ServerAddress,
        user: Option<UserName>,
        wcx: &mut WinCx<'_, '_>,
    ) {
        let typed = (address.to_string(), user.as_ref().map(UserName::to_string).unwrap_or_default());
        let Some(remote) = address.remote(user) else {
            return self.connect_server(Some(typed), wcx);
        };
        let (address, user) = typed;
        // Whatever keeps it from connecting, the dialog asks for the rest and says why.
        let work = move || crate::remote_files::start_folder(remote).ok();
        filemar_ui_base::worker::run_in(wcx.window, wcx.cx, "connect-server", work, |root, result, window, cx| {
            root.with_part(item_actions::at, window, cx, |items, wcx| match result {
                None => {}
                Some(Some(folder)) => wcx.later(workspace::at, move |w, wcx| w.go(folder, wcx)),
                Some(None) => items.connect_server(Some((address, user)), wcx),
            });
        });
    }

    /// Tools → Connect to server (both systems), also a remembered server's entry: filled with `server` (address
    /// and user; `None`: the address connected last). The share is shown once it is connected.
    pub(super) fn connect_server(&mut self, server: Option<(String, String)>, wcx: &mut WinCx<'_, '_>) {
        let (address, user) = server.unwrap_or_else(|| (self.last_server().to_owned(), String::new()));
        let window = &mut *wcx.window;
        let dialog = wcx.cx.new(|cx| ConnectServer::new(&address, &user, window, cx));
        let entity = dialog.clone();
        let answer = move |items: &mut ItemActions, e: &ConnectEvent, wcx: &mut WinCx<'_, '_>| {
            items.set_last_server(entity.read(wcx.cx).address(wcx.cx));
            if let ConnectEvent::Connected { folder, remember } = e {
                if let Some((address, user)) = remember {
                    SettingsStore::change(wcx.cx, |s| {
                        s.tools.cloud.remember_server(address.clone(), user.clone());
                    });
                }
                NetworkMonitor::get(wcx.cx).check_now();
                let folder = folder.clone();
                wcx.later(workspace::at, move |w, wcx| w.go(folder, wcx));
            }
            wcx.request(WindowRequest::CloseDialog);
        };
        let ask = Ask::new(dialog, Kind::Other, false, |_| Some(ConnectEvent::Cancel), item_actions::at, answer);
        wcx.request(WindowRequest::Dialog(ask));
    }

    /// Tools → Disconnect (both systems): network drives, mounts and remembered servers.
    pub(super) fn disconnect(wcx: &mut WinCx<'_, '_>) {
        use crate::dialogs::disconnect::{Disconnect, DisconnectEvent, DisconnectTarget};
        let dialog = wcx.cx.new(Disconnect::new);
        let answer = |_: &mut ItemActions, e: &DisconnectEvent, wcx: &mut WinCx<'_, '_>| match e {
            DisconnectEvent::Close => wcx.request(WindowRequest::CloseDialog),
            DisconnectEvent::Disconnect(DisconnectTarget::Server(server)) => filemar_remote::hub().disconnect(server),
            DisconnectEvent::Disconnect(DisconnectTarget::NetworkDrive(path)) => {
                NetworkMonitor::get(wcx.cx).disconnect(path.clone())
            }
            DisconnectEvent::Forget(address) => SettingsStore::change(wcx.cx, |s| {
                s.tools.cloud.forget_server(address);
            }),
        };
        let ask = Ask::new(dialog, Kind::Other, false, |_| Some(DisconnectEvent::Close), item_actions::at, answer);
        wcx.request(WindowRequest::Dialog(ask));
    }
}
