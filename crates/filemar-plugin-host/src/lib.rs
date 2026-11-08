//! filemar's plugin host.
//!
//! Plugins are native libraries; a crash in one cannot be caught, so filemar never loads them itself. This crate is
//! both sides of that separation:
//! - the host process (`filemar-plugin-host`, [`runtime`]): loads every plugin library on a thread of its own,
//!   implements the plugin API (`filemar_plugin_api::abi`) and talks to filemar over a local socket;
//! - filemar's side ([`client`]): starts the host, restarts it after a crash or a hang, finds the plugin that caused
//!   it and disables it, and turns the host's messages into [`client::HostEvent`]s for the UI.
//!
//! [`manifest`] reads the plugin folder; [`protocol`] is the internal IPC between the two.

pub mod client;
pub mod manifest;
pub mod protocol;
pub mod runtime;

/// Whether `id` is a valid plugin, command or menu item id: 1–64 ASCII letters, digits, `_`, `-` and `.`.
pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}
