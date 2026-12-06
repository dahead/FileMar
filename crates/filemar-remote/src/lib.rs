//! Remote folders spoken by filemar itself, on Linux and Windows alike: SFTP (`russh`, `russh-sftp`) and FTP / FTPS
//! (`suppaftp` with rustls). [`hub`] keeps one connection per server, shared by every tab and job, and closes it
//! when it has been idle for a while; fs's `server` holds the paths, the `RemoteFs` interface and the transfers.
//!
//! Logins: SSH keys from the SSH agent (the [`AgentSocket`] the app hands to [`install`]) and from `~/.ssh`
//! (`~/.ssh/config` host entries apply), then a password. Host keys are checked against `~/.ssh/known_hosts` like
//! `ssh` does: an unknown key is fs's `ConnectProblem::UnknownHostKey`, which the user must accept
//! ([`Login::accept_host_key`]; it is then added to the file), a changed one is refused. Key files a passphrase
//! protects are left to the agent and named when the login fails. Passwords are kept in memory while filemar runs
//! (to connect again after an idle close) and never written anywhere. The protocols' errors keep the server's status
//! inside the `io::Error`s they return and are worded where shown.

mod agent;
mod common;
mod error;
mod ftp;
mod ftp_list;
mod login;
mod pool;
mod runtime;
mod sftp;
mod sftp_auth;

pub use agent::{AgentSocket, AgentStream};
pub use common::Env;
pub use login::{Login, Secret};
pub use pool::{Hub, HubConfig, hub, install};
