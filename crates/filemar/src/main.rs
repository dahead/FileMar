//! filemar, a GPUI application.
//!
//! Command line: like explorer.exe (`filemar [folder]`, `/select,<item>`, `shell:Downloads`, `::{CLSID}`, `file:`
//! URLs, see `filemar_core::launch`) – with single instance (default) the folder opens as a tab in the running
//! instance's most recently used window. `--new-window` opens it in a new window instead.
//!
//! Environment:
//!   FILEMAR_CONFIG_DIR=<folder>     config folder (settings, session, machine cache)
//!   FILEMAR_TRACE=<log file>        time stamps of the start and exit steps (`trace`)
#![allow(clippy::print_stderr, unreachable_pub, reason = "migrated in M5")]
// Release builds are GUI programs without a console window; debug builds keep the console for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Build number: commits up to the built one and its short hash, `524 (d78f699)` (empty without git; `build.rs`).
pub const BUILD: &str = env!("FILEMAR_BUILD");

mod allocator;
mod anim;
mod app;
mod archive;
mod commands;
mod compared;
mod dialogs;
mod drop;
mod find;
mod glyphs;
mod icons;
mod jobs;
mod launch;
mod list;
mod nav;
mod network;
mod notice;
mod ops;
mod persist;
mod places;
mod prefs;
mod preview;
mod remote_files;
mod runner;
mod shared;
mod shelf;
mod sidebar;
mod sync;
mod tabs;
mod tag_index;
mod terminal;
mod theme;
mod toolbar;
mod trace;
mod update;
mod watch;
mod widgets;
mod windows;
mod worker;

use filemar_core::machine::MachineCache;
use filemar_core::session::Session;
use filemar_core::settings::Settings;
use gpui::{App, BorrowAppContext as _};
use std::path::Path;

fn main() {
    // Before anything else (single thread): a program started after an update tells the old one that it runs.
    filemar_core::update::confirm_start();
    let launched = std::time::Instant::now();
    allocator::configure();
    trace::init(launched);
    let platform = filemar_platform::current();
    platform.system().limit_memory();
    let config_dir = filemar_core::store::config_dir();
    // Small files read once before the window exists; everything later stays off the UI thread.
    let (settings, settings_report) = Settings::load(&config_dir, platform.path_case());
    trace::load_report("settings", &settings_report);
    for field in &settings_report.unusable {
        trace::mark(&format!("settings: entries without a name left out of {field}"));
    }
    let Some(command_line) = launch::command_line() else { return };
    let instance = match settings.single_instance {
        true => launch::single_instance(&command_line, &config_dir),
        false => launch::Instance::Alone,
    };
    let instance = match instance {
        launch::Instance::Handed => return,
        launch::Instance::Primary(primary) => Some(primary),
        launch::Instance::Alone => None,
    };
    trace::mark("settings loaded");
    if instance.is_none() {
        launch::wait_for_replaced(&command_line, &config_dir);
    }
    // Single instance off: a process started while another one runs is not part of the session, except the
    // restart of the process that owned it.
    let replaced = launch::replaced(&command_line, &config_dir);
    let others_run = instance.is_none() && launch::another_process_runs(&config_dir);
    let separate = others_run && !matches!(replaced, launch::Replaced::Owner);
    // Leftovers of an update: all when alone, else only those of the process this one replaced.
    let leftovers = match (others_run, command_line.args.from_pid().filter(|_| command_line.restart())) {
        (false, _) => Some(filemar_core::update::Leftovers::All),
        (true, pid) => pid.map(filemar_core::update::Leftovers::Of),
    };
    let mut session = if separate {
        Session::default()
    } else {
        let (session, report) = Session::load(&config_dir);
        trace::load_report("session", &report);
        session
    };
    // A restarted process that did not own the session brings back its own windows.
    if let launch::Replaced::Windows(windows) = replaced {
        session.windows.extend(windows);
    }
    let font = ui_font_family(&config_dir);
    trace::mark("session and fonts loaded");
    // Started at sign-in while filemar runs in the background: the windows wait in the tray.
    let autostart = command_line.has_switch(filemar_platform::AUTOSTART_SWITCH);
    let visible = !(autostart && settings.run_in_background);
    let windows = launch::start_windows(&settings, &session, command_line.folder(), command_line.restart());
    if visible {
        list::prefetch::start(&windows);
    }
    let target = command_line.target;

    gpui_platform::application().run(move |cx: &mut App| {
        trace::mark("event loop running");
        let repaint = shared::repaint_waker(cx);
        cx.set_global(commands::keymap::Keymap::new(&settings.shortcuts));
        let mut shared = shared::Shared::new(settings, session, config_dir, repaint.clone());
        if separate {
            shared.separate();
        }
        cx.set_global(shared);
        if !separate {
            // "Restart apps after signing in": the windows come back after a Windows restart or update.
            platform.system().register_restart();
        }
        // Update checks start 20 s after the start and wake every window when their state changes.
        cx.global::<shared::Shared>().update.start(Box::new(move || repaint()), leftovers);
        theme::load_system_accent(cx);
        theme::set_ui_font(font.clone());
        windows::init(font, cx);
        notice::start(cx);
        remote_files::start(cx);
        filemar_platform::failure::on_failure(notice::error);
        if let Some(problem) = settings_problem(&settings_report) {
            cx.update_global::<shared::Shared, _>(|s, cx| {
                s.settings_notice = Some(problem);
                // Values left out are saved away at once (the file as it was stays as `settings.bad`), so the
                // next start reads a clean file instead of reporting them again. An unreadable file is left for the
                // user to repair: saving would replace it with the defaults.
                if !settings_report.unreadable {
                    s.save_settings(cx);
                }
            });
        }
        runner::start(runner::Startup { instance, windows, visible, target }, cx);
        list::prefetch::clear();
        cx.activate(true);
    });
}

/// What to tell the user when `settings.toml` could not be read in full (a card in every window).
fn settings_problem(report: &filemar_core::store::Report) -> Option<shared::SettingsNotice> {
    use filemar_i18n::{t, tf};
    if report.is_clean() {
        return None;
    }
    let copy = report.copy.as_ref().map(|p| p.display().to_string());
    let text = match (report.unreadable, copy) {
        (true, Some(copy)) => tf!("app.settings_file_could_not", copy),
        (true, None) => t("app.settings_file_not_kept").to_owned(),
        (false, copy) => tf!("app.some_settings_could_not", report.dropped.join(", "), copy.unwrap_or_default()),
    };
    let title = if report.unreadable { t("app.default_settings_loaded") } else { t("app.some_default_settings") };
    Some(shared::SettingsNotice { title: title.to_owned(), text })
}

/// The UI font's family from the machine cache, or looked up (~10 ms, first start only) and cached.
fn ui_font_family(config_dir: &Path) -> Option<String> {
    let platform = filemar_platform::current();
    let (mut machine, report) = MachineCache::load(config_dir);
    trace::load_report("machine cache", &report);
    if let Some(face) = machine.ui_font.as_ref().filter(|f| !f.family.is_empty()) {
        return Some(face.family.clone());
    }
    let face = platform.system().ui_font();
    let family = face.as_ref().map(|f| f.family.clone()).filter(|f| !f.is_empty());
    if machine.ui_font != face {
        machine.ui_font = face;
        if let Err(e) = machine.save(config_dir) {
            eprintln!("cannot save {}: {e}", filemar_core::machine::MACHINE_FILE);
        }
    }
    family
}
