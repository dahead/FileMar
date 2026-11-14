//! filemar, a GPUI application.
//!
//! Command line: like explorer.exe (`filemar [folder]`, `/select,<item>`, `shell:Downloads`, `::{CLSID}`, `file:`
//! URLs, see `filemar_core::launch`) – with single instance (default) the folder opens as a tab in the running
//! instance's most recently used window. `--new-window` opens it in a new window instead.
//!
//! Environment:
//!   FILEMAR_CONFIG_DIR=<folder>     config folder (settings, session, machine cache)
//!   FILEMAR_TRACE=<log file>        time stamps of the start and exit steps (`trace`)
//!   FILEMAR_BENCH=<log file>        self-test: measure, append the results to the log and quit (`bench`)

// Release builds are GUI programs without a console window; debug builds keep the console for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod allocator;
mod anim;
mod app;
mod archive;
mod bench;
mod commands;
mod dialogs;
mod drop;
mod find;
mod glyphs;
mod icons;
mod launch;
mod list;
mod nav;
mod network;
mod notice;
mod ops;
mod persist;
mod plugins;
mod prefs;
mod preview;
mod runner;
mod shared;
mod sidebar;
mod surface;
mod tabs;
mod tasks;
mod terminal;
mod theme;
mod toolbar;
mod trace;
mod update;
mod viewer;
mod watch;
mod widgets;
mod windows;

use filemar_core::machine::MachineCache;
use filemar_core::session::Session;
use filemar_core::settings::Settings;
use gpui::App;
use std::path::Path;

fn main() {
    let launched = std::time::Instant::now();
    allocator::configure();
    trace::init(launched);
    // The self-test runs on its own, next to a running filemar, and writes nothing.
    let bench = bench::log_path();
    let platform = filemar_platform::current();
    platform.limit_memory();
    let config_dir = filemar_core::store::config_dir();
    // Small files read once before the window exists; everything later stays off the UI thread.
    let (settings, settings_report) = Settings::load(&config_dir, platform.path_case());
    let Some(command_line) = launch::command_line(platform) else { return };
    let instance = match settings.single_instance && bench.is_none() {
        true => launch::single_instance(&command_line, &config_dir),
        false => launch::Instance::Alone,
    };
    let instance = match instance {
        launch::Instance::Handed => return,
        launch::Instance::Primary(primary) => Some(primary),
        launch::Instance::Alone => None,
    };
    trace::mark("settings loaded");
    // Single instance off: a process started while another one runs is not part of the session (like FileMan).
    let separate = instance.is_none() && bench.is_none() && launch::another_process_runs(&config_dir);
    let session = if separate { Session::default() } else { Session::load(&config_dir) };
    let font = ui_font_family(platform, &config_dir);
    trace::mark("session and fonts loaded");
    // Started at sign-in with "start minimized": the windows wait in the tray (its icon is shown for them).
    let autostart = command_line.has_switch(filemar_platform::AUTOSTART_SWITCH);
    let visible = !(autostart && settings.start_minimized);
    let windows = launch::start_windows(&settings, &session, command_line.folder(), command_line.restart());
    let target = command_line.target;

    gpui_platform::application().run(move |cx: &mut App| {
        trace::mark("event loop running");
        let repaint = shared::repaint_waker(cx);
        let mut shared = shared::Shared::new(platform, settings, session, config_dir, repaint.clone());
        if bench.is_some() {
            shared.read_only();
        } else if separate {
            shared.separate();
        }
        cx.set_global(shared);
        if bench.is_none() && !separate {
            // "Restart apps after signing in": the windows come back after a Windows restart or update.
            platform.register_restart();
        }
        if bench.is_none() {
            // Update checks start 20 s after the start and wake every window when their state changes.
            cx.global::<shared::Shared>().update.start(Box::new(move || repaint()));
        }
        theme::load_system_accent(platform, cx);
        theme::set_ui_font(font.clone());
        windows::init(font, cx);
        notice::start(cx);
        filemar_platform::failure::on_failure(notice::error);
        if let Some(text) = settings_problem(&settings_report) {
            notice::error(text);
        }
        runner::start(runner::Startup { instance, windows, visible, target }, cx);
        if bench.is_none() {
            plugins::pump::start(cx);
        } else if bench::with_plugins() {
            // Only the fault plugin, from a plugin folder of the self-test's own.
            bench::install_plugins(cx);
            plugins::pump::start(cx);
        }
        cx.activate(true);
        if let Some(log) = bench.clone() {
            bench::start(log, launched, cx);
        }
    });
    bench::exited();
}

/// What to tell the user when `settings.toml` could not be read in full.
fn settings_problem(report: &filemar_core::store::Report) -> Option<String> {
    use filemar_core::tf;
    if report.is_clean() {
        return None;
    }
    let copy = report.copy.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
    Some(match report.unreadable {
        true => tf!("The settings file could not be read; the defaults are in use. The file is kept as {}.", copy),
        false => tf!(
            "Some settings could not be read and have their defaults: {}. The file is kept as {}.",
            report.dropped.join(", "),
            copy
        ),
    })
}

/// The UI font's family from the machine cache, or looked up (~10 ms, first start only) and cached.
fn ui_font_family(platform: &dyn filemar_platform::Platform, config_dir: &Path) -> Option<String> {
    let mut machine = MachineCache::load(config_dir);
    if let Some(face) = machine.ui_font.as_ref().filter(|f| !f.family.is_empty()) {
        return Some(face.family.clone());
    }
    let face = platform.ui_font();
    let family = face.as_ref().map(|f| f.family.clone()).filter(|f| !f.is_empty());
    if machine.ui_font != face {
        machine.ui_font = face;
        if let Err(e) = machine.save(config_dir) {
            eprintln!("cannot save {}: {e}", filemar_core::machine::MACHINE_FILE);
        }
    }
    family
}
