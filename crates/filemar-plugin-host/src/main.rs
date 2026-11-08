//! `filemar-plugin-host`: started by filemar, never by hand (see the library docs).

// No console window on Windows: filemar starts the host in the background.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    std::process::exit(filemar_plugin_host::runtime::main());
}
