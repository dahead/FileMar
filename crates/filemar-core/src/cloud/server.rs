//! The servers the user asked to remember in "Connect to server": the address and the user, never a password.

use filemar_fs::server::{ServerAddress, UserName};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A server the user asked to remember: shown dimmed in Network until connected. Stored as `address` (in its
/// canonical spelling) and `user` (`""`: none).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RememberedServer {
    pub address: ServerAddress,
    #[serde(default, with = "user_text")]
    pub user: Option<UserName>,
}

/// The user as stored: its name, `""` for none.
mod user_text {
    use super::*;

    pub(super) fn serialize<S: Serializer>(user: &Option<UserName>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(user.as_ref().map_or("", UserName::as_str))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<UserName>, D::Error> {
        Ok(UserName::new(String::deserialize(d)?.trim()))
    }
}
