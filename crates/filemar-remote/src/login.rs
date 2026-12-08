//! What the user gave for a connect ([`Login`], its password a [`Secret`]); why a connect needs the user is fs's
//! `ConnectProblem`.

use filemar_fs::server::HostKeyFingerprint;
pub use filemar_fs::server::Secret;

/// What the user gave for one connect.
#[derive(Clone, Debug, Default)]
pub struct Login {
    pub password: Option<Secret>,
    /// An unknown host key the user accepted (fs's `ConnectProblem::UnknownHostKey`).
    pub accept_host_key: Option<HostKeyFingerprint>,
}
