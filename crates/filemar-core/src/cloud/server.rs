//! The servers the user asked to remember in "Connect to server": the address as typed and the user, never a
//! password. The address itself is parsed by fs's `server::ServerAddress`.

use serde::{Deserialize, Serialize};

/// A server the user asked to remember: shown dimmed in Network until connected.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RememberedServer {
    pub address: String,
    pub user: String,
}
