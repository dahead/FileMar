//! filemar's application model: settings, session, navigation (favorites, history, recent folders), tags, undo,
//! jobs, launching, cloud folders and update, over the file system domain of `filemar-fs`. No UI and no
//! platform-specific code.

pub mod address;
pub mod calendar;
pub mod cloud;
pub mod command_line;
pub mod copy_path;
pub mod custom_commands;
pub mod folder_apps;
pub mod folder_colors;
pub mod folder_view;
pub mod fps;
pub mod job;
mod kinds;
pub mod launch;
pub mod library;
pub mod machine;
pub mod metro;
pub mod navigation;
pub mod plat;
pub mod scape;
pub mod session;
pub mod settings;
pub mod shelf;
pub mod space;
pub mod store;
pub mod tags;
pub mod timeline;
pub mod undo;
pub mod update;
pub mod zoom;

/// Application name, used for the window title, config folder and binary.
pub const APP_NAME: &str = "filemar";

/// Version of the workspace (`[workspace.package] version` in the top-level `Cargo.toml`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
