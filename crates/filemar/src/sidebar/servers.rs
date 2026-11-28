//! The servers of the Network section: remembered SMB / WebDAV servers that are not connected (dimmed; a click
//! opens "Connect to server"), and the SFTP / FTP servers filemar connects itself – remembered ones dimmed until
//! connected (a click connects them), connected ones as folders with "Disconnect".

use super::row::{Row, RowAction, RowState, SERVER_KEY, plain_row};
use filemar_core::navigation::SidebarSection as Section;
use filemar_core::settings::Settings;
use filemar_fs::server::ServerAddress;
use filemar_fs::server::{RemotePath, Server};
use filemar_platform::PlaceIcon;
use std::path::PathBuf;

pub(super) fn rows(settings: &Settings, net: &crate::network::NetSnapshot) -> Vec<Row> {
    let mounted = |a: &ServerAddress| {
        let (key, unc) = (a.mount_key(), a.unc().map(|u| u.to_lowercase()));
        net.locations.iter().filter_map(|l| l.remote.as_deref()).any(|r| {
            let r = r.to_lowercase();
            r == key || Some(&r) == unc.as_ref()
        })
    };
    let hub = filemar_remote::hub();
    let mut rows = Vec::new();
    let mut shown: Vec<Server> = Vec::new();
    for server in &settings.cloud.servers {
        let Ok(address) = ServerAddress::parse(&server.address) else { continue };
        let entry = || PathBuf::from(format!("{}{}", SERVER_KEY, server.address));
        match address.remote(&server.user) {
            Some(remote) if hub.is_connected(&remote.server) => {
                shown.push(remote.server.clone());
                rows.push(connected(address.title(), remote));
            }
            Some(remote) => {
                shown.push(remote.server);
                rows.push(dimmed(address.title(), entry(), &server.address));
            }
            None if mounted(&address) => {}
            None => rows.push(dimmed(address.title(), entry(), &server.address)),
        }
    }
    // Servers connected without "Remember", while they are connected.
    for server in hub.connected().into_iter().filter(|s| !shown.contains(s)) {
        let title = server.key();
        rows.push(connected(title, RemotePath { server, path: "/".into() }));
    }
    rows
}

fn dimmed(title: String, path: PathBuf, address: &str) -> Row {
    let action = Some(RowAction::Connect(address.to_owned()));
    let row = plain_row(Section::Network, title.into(), path);
    Row { state: RowState { dim: true, ..RowState::default() }, place: Some(PlaceIcon::NetworkDriveOff), action, ..row }
}

/// A connected server: its address's folder, or the folder the login starts in.
fn connected(title: String, mut remote: RemotePath) -> Row {
    if remote.is_root()
        && let Some(home) = filemar_remote::hub().home(&remote.server)
    {
        remote.path = home;
    }
    let row = plain_row(Section::Network, title.into(), remote.to_path());
    Row {
        state: RowState { network: Some((true, None)), ..RowState::default() },
        place: Some(PlaceIcon::NetworkDrive),
        ..row
    }
}
