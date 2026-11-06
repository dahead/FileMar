//! filemar core logic: settings, session, listing model, sorting, filtering, file operation engine.
//! No UI and no platform-specific code; everything here is unit-tested.

/// Application name, used for the window title, config folder and binary.
pub const APP_NAME: &str = "filemar";

/// Version of the workspace (`[workspace.package] version` in the top-level `Cargo.toml`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
