//! filemar's application model: settings (keys and shortcuts among them), session, navigation (favorites, history,
//! recent folders), tags, undo, jobs, launching, cloud folders and update, over the file system domain of
//! `filemar-fs`. No UI and no platform-specific code.

pub mod address;
pub mod cloud;
mod columns;
pub mod command_line;
pub mod copy_path;
pub mod custom_commands;
pub mod folder_apps;
pub mod folder_colors;
pub mod folder_scan;
pub mod folder_view;
pub mod job;
pub mod kept_data;
pub mod keys;
mod kinds;
pub mod launch;
pub mod machine;
pub mod navigation;
pub mod program;
pub mod records;
pub mod rename_presets;
pub mod session;
pub mod settings;
pub mod shelf;
pub mod shortcuts;
mod sort_order;
pub mod step;
pub mod store;
pub mod tags;
pub mod toolbar;
pub mod undo;
pub mod update;
pub mod view_sections;
pub mod zoom;

/// Application name, used for the window title, config folder and binary.
pub const APP_NAME: &str = "filemar";

/// Version of the workspace (`[workspace.package] version` of the workspace manifest).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
