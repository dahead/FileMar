//! Remembered SFTP / FTP servers in the navigation pane: a click connects without asking when the keys (or a
//! password given earlier in this session) are enough, else "Connect to server" opens with the address and the
//! reason; "Disconnect" closes the connection.

use super::Root;
use filemar_core::cloud::server::ServerAddress;
use filemar_core::remote::{RemoteHub as _, RemotePath};
use gpui::{Context, Window};
use std::path::{Path, PathBuf};

impl Root {
    /// A remembered server's entry was clicked: connects SFTP / FTP servers directly (on a worker); the others,
    /// and a server that needs the user, through the dialog. True when the address was one filemar connects.
    pub(super) fn connect_remembered(
        &mut self,
        address: &str,
        user: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(remote) = ServerAddress::parse(address).ok().and_then(|a| a.remote(user)) else { return false };
        let (address, user) = (address.to_owned(), user.to_owned());
        let (tx, rx) = futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new().name("connect-server".into()).spawn(move || {
            let _ = tx.send(start_folder(remote).map_err(|e| e.to_string()));
        });
        cx.spawn_in(window, async move |root, cx| {
            let Ok(result) = rx.await else { return };
            let _ = root.update_in(cx, |root, window, cx| match result {
                Ok(folder) => root.go(folder, cx),
                Err(_) => root.open_connect_server(Some((address, user)), window, cx),
            });
        })
        .detach();
        true
    }
}

/// Connects (without the user) and returns the folder to show: the address's folder, or where the login starts.
pub(crate) fn start_folder(mut remote: RemotePath) -> std::io::Result<PathBuf> {
    let fs = filemar_remote::hub().connect(&remote.server)?;
    if remote.is_root() {
        remote.path = fs.home()?;
    }
    Ok(remote.to_path())
}

/// "Disconnect" of a server's entry: closes its connection (true when `path` is on a server).
pub(super) fn disconnect(path: &Path) -> bool {
    match RemotePath::parse(path) {
        Some(remote) => {
            filemar_remote::hub().disconnect(&remote.server);
            true
        }
        None => false,
    }
}
