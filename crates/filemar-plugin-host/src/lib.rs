//! filemar's plugin host.
//!
//! Plugins are native libraries; a crash in one cannot be caught, so filemar never loads them itself. This crate is
//! both sides of that separation:
//! - the host process (`filemar-plugin-host`, [`runtime`]): loads every plugin library on a thread of its own,
//!   implements the plugin API (`filemar_plugin_api::abi`) and talks to filemar over a local socket;
//! - filemar's side ([`client`]): starts the host processes (one shared, one for each plugin of `process = "own"`),
//!   restarts one after a crash or a hang, finds the plugin that caused it and disables it, and turns the hosts'
//!   messages into [`client::HostEvent`]s for the UI.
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

/// Whether `id` may name a plugin: a [`valid_id`] that is also a folder name on every system, because the plugin's
/// folders are named after it. It starts with a letter or digit (not `.` or `..`, not a hidden folder the scan
/// skips), does not end with a dot (Windows drops it) and is not a name Windows reserves (`con`, `nul.txt`, `com1`).
pub fn valid_plugin_id(id: &str) -> bool {
    const RESERVED: [&str; 4] = ["con", "prn", "aux", "nul"];
    let stem = id.split('.').next().unwrap_or(id).to_ascii_lowercase();
    let numbered =
        |prefix: &str| stem.strip_prefix(prefix).is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    valid_id(id)
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && !id.ends_with('.')
        && !RESERVED.contains(&stem.as_str())
        && !numbered("com")
        && !numbered("lpt")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_ids_are_folder_names_everywhere() {
        for good in ["tags", "git-lfs", "a.b", "x_1", "console", "com10", "9"] {
            assert!(valid_plugin_id(good), "{good}");
        }
        for bad in ["", ".", "..", ".x", "-x", "_x", "x.", "con", "CON", "nul.txt", "com1", "LPT9.x", "a b", "a/b"] {
            assert!(!valid_plugin_id(bad), "{bad}");
        }
    }
}
