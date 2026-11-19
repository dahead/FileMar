//! The functional self-tests (`FILEMAR_BENCH_ONLY=<name>`), in the order of `super::scenarios::NAMES`. Each
//! constructor gets whether its test is the last one selected (only then may "windows" and "exit" end the process).

mod compare;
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
mod queue;
mod reload;
mod rename;
mod sessions;
mod shell;
mod show;
mod snap;
mod tags;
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
    |_| Script::boxed("Keyboard", keyboard::State::default(), keyboard::steps()),
    |_| Script::boxed("Reloads", reload::State::default(), reload::steps()),
    |_| Script::boxed("File tags", tags::State::default(), tags::steps()),
    |_| Script::boxed("Job queue", queue::State::default(), queue::steps()),
    |_| Script::boxed("Compare files", compare::State::default(), compare::steps()),
    |ends| Script::boxed("Windows", windows::State::new(ends), windows::steps()),
    |ends| Script::boxed("Exit", exit::State::new(ends), exit::steps()),
];
