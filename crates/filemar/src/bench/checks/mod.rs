//! The functional self-tests (`FILEMAR_BENCH_ONLY=<name>`), in the order of `super::scenarios::NAMES`. Each
//! constructor gets whether its test is the last one selected (only then may "windows" and "exit" end the process).

mod exit;
mod fileops;
mod fileops_engine;
mod fileops_more;
mod fs_util;
mod groups;
mod keyboard;
mod keyboard_fields;
mod keyboard_keys;
mod keyboard_menus;
mod memory;
mod network;
mod plugins;
mod plugins_ops;
mod plugins_tabs;
mod plugins_ui;
mod plugins_vfs;
mod plugins_vfs_base;
mod plugins_vfs_canvas;
mod plugins_vfs_files;
mod plugins_vfs_level;
mod plugins_vfs_list;
mod plugins_vfs_look;
mod plugins_vfs_nodes;
mod plugins_vfs_open;
mod plugins_vfs_ops;
mod plugins_vfs_recut;
mod plugins_vfs_stream;
mod plugins_vfs_surface;
mod plugins_vfs_xfer;
mod plugins_viewer;
mod reload;
mod rename;
mod sessions;
mod shell;
mod show;
mod snap;
mod typeahead;
mod windows;
mod zip;

use super::check::{Check, Script};

/// Builds a self-test; the argument tells whether it is the last one selected.
type MakeCheck = fn(bool) -> Box<dyn Check>;

pub static ALL: &[MakeCheck] = &[
    |_| Script::boxed("File operations", fileops::State::default(), fileops::steps()),
    |_| Script::boxed("Tab groups", groups::State::default(), groups::steps()),
    |_| Script::boxed("Tab sessions", sessions::State::default(), sessions::steps()),
    |_| Script::boxed("Batch rename", rename::State::default(), rename::steps()),
    |_| Script::boxed("ZIP folders", zip::State::default(), zip::steps()),
    |_| Script::boxed("Type-ahead", typeahead::State::default(), typeahead::steps()),
    |_| Script::boxed("Network", network::State::default(), network::steps()),
    |_| Script::boxed("Embedded shells", shell::State::default(), shell::steps()),
    |_| Script::boxed("Screenshots", show::State::default(), show::steps()),
    |_| Script::boxed("Memory budget", memory::State::default(), memory::steps()),
    |_| Script::boxed("Plugin API", plugins::State::default(), plugins::steps()),
    |_| Script::boxed("Keyboard", keyboard::State::default(), keyboard::steps()),
    |_| Script::boxed("Reloads", reload::State::default(), reload::steps()),
    |ends| Script::boxed("Windows", windows::State::new(ends), windows::steps()),
    |ends| Script::boxed("Exit", exit::State::new(ends), exit::steps()),
];
