//! The servers of the Network section: remembered SMB / WebDAV servers that are not connected (dimmed; a click
//! opens "Connect to server"), and the SFTP / FTP servers filemar connects itself – remembered ones dimmed until
//! connected (a click connects them), connected ones as folders with "Disconnect".

use super::row::{NetLink, Row, RowAction, RowNetwork, RowState, RowTarget, action_row, plain_row};
use filemar_core::navigation::SidebarSection as Section;
use filemar_core::settings::Settings;
use filemar_fs::path::Place;
use filemar_fs::server::{RemotePath, Server, ServerAddress};
use filemar_platform::PlaceIcon;

pub(super) fn rows(settings: &Settings, net: &crate::network::NetSnapshot) -> Vec<Row> {
    let mounted =
        |a: &ServerAddress| net.locations.iter().filter_map(|l| l.network.as_ref()).any(|s| a.is_mounted_as(s));
    let hub = filemar_remote::hub();
    let mut rows = Vec::new();
    let mut shown: Vec<Server> = Vec::new();
    for server in &settings.tools.cloud.servers {
        let address = &server.address;
        match address.remote(server.user.clone()) {
            Some(remote) if hub.is_connected(&remote.server) => {
                shown.push(remote.server.clone());
                rows.push(connected(address.title(), remote));
            }
            Some(remote) => {
                shown.push(remote.server);
                rows.push(dimmed(address.title(), address));
            }
            None if mounted(address) => {}
            None => rows.push(dimmed(address.title(), address)),
        }
    }
    // Servers connected without "Remember", while they are connected.
    for server in hub.connected().into_iter().filter(|s| !shown.contains(s)) {
        let title = server.to_string();
        rows.push(connected(title, RemotePath::root(server)));
    }
    rows
}

fn dimmed(title: String, address: &ServerAddress) -> Row {
    let row = action_row(Section::Network, title.into(), RowAction::Connect(address.clone()));
    Row { icon: Some(PlaceIcon::NetworkDriveOff), ..row }
}

/// A connected server: its address's folder, or the folder the login starts in.
fn connected(title: String, mut remote: RemotePath) -> Row {
    if remote.is_root()
        && let Some(home) = filemar_remote::hub().home(&remote.server)
    {
        remote.path = home;
    }
    let row = plain_row(Section::Network, title.into(), RowTarget::Place(Place::Remote(remote)));
    Row {
        state: RowState { network: Some(RowNetwork { link: NetLink::Connected, source: None }), ..RowState::default() },
        icon: Some(PlaceIcon::NetworkDrive),
        ..row
    }
}
