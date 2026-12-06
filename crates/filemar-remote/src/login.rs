//! What the user gave for a connect ([`Login`], its password a [`Secret`]); why a connect needs the user is fs's
//! `ConnectProblem`.

use filemar_fs::server::HostKeyFingerprint;
use std::fmt;
use zeroize::Zeroizing;

/// A password: its memory is wiped when it is dropped, and it never shows in `Debug` output (and has no
/// `Display`). Copies the protocol libraries (`russh`, `suppaftp`) and the dialog's text field make are not covered.
#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(text: String) -> Secret {
        Secret(Zeroizing::new(text))
    }

    /// The password's text, for the protocol that sends it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

/// What the user gave for one connect.
#[derive(Clone, Debug, Default)]
pub struct Login {
    pub password: Option<Secret>,
    /// An unknown host key the user accepted (fs's `ConnectProblem::UnknownHostKey`).
    pub accept_host_key: Option<HostKeyFingerprint>,
}
