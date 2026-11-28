//! filemar core logic: settings, session, listing model, sorting, filtering, file operation engine.
//! No UI and no platform-specific code; everything here is unit-tested.
#![allow(
    clippy::multiple_inherent_impl,
    clippy::partial_pub_fields,
    clippy::print_stderr,
    unreachable_pub,
    reason = "migrated in M2"
)]

pub mod address;
pub mod archive;
pub mod calendar;
pub mod cloud;
pub mod command_line;
pub mod compare;
pub mod compare_files;
pub mod control;
pub mod copy_path;
pub mod custom_commands;
pub mod datetime;
pub mod dir_reader;
pub mod disk_usage;
pub mod file_ops;
pub mod folder_apps;
pub mod folder_colors;
pub mod folder_sizes;
pub mod folder_view;
pub mod fps;
pub mod hash;
pub mod history;
pub mod i18n;
pub mod ids;
pub mod job;
pub mod job_queue;
mod kinds;
pub mod launch;
pub mod library;
pub mod listing;
pub mod machine;
pub mod media;
pub mod metro;
pub mod naming;
pub mod paths;
pub mod place;
pub mod places;
pub mod plat;
pub mod remote;
pub mod rename;
pub mod saved_search;
pub mod scape;
pub mod search;
pub mod session;
pub mod settings;
pub mod shelf;
pub mod sidebar;
pub mod space;
pub mod stack;
pub mod store;
pub mod tags;
pub mod terminal;
pub mod timeline;
pub mod undo;
pub mod update;
pub mod vfs;
pub mod zoom;

/// Application name, used for the window title, config folder and binary.
pub const APP_NAME: &str = "filemar";

/// Version of the workspace (`[workspace.package] version` in the top-level `Cargo.toml`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
