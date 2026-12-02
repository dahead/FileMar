//! filemar, a GPUI application.
//!
//! Command line: like explorer.exe (`filemar [folder]`, `/select,<item>`, `shell:Downloads`, `::{CLSID}`, `file:`
//! URLs, see `filemar_core::launch`) – with single instance (default) the folder opens as a tab in the running
//! instance's most recently used window. `--new-window` opens it in a new window instead.
//!
//! Environment:
//!   FILEMAR_CONFIG_DIR=<folder>     config folder (settings, session, machine cache)
//!   FILEMAR_TRACE=<log file>        time stamps of the start and exit steps (`trace`)
// Release builds are GUI programs without a console window; debug builds keep the console for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod allocator;
mod app;
mod archive;
mod command_menu;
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
mod ops;
mod persist;
mod places;
mod prefs;
mod preview;
mod remote_files;
mod runner;
mod shared;
mod shelf;
mod shelf_view;
mod sidebar;
mod sync;
mod tabs;
mod tag_index;
mod terminal;
mod toolbar;
mod update;
mod watch;
mod widgets;
mod window_list;
mod window_ref;
mod windows;

use filemar_core::machine::MachineCache;
use filemar_core::session::Session;
use filemar_core::settings::Settings;
use gpui::App;
use std::path::Path;

fn main() {
    // Before anything else (single thread): a program started after an update tells the old one that it runs.
    filemar_core::update::confirm_start();
    let launched = std::time::Instant::now();
    app::views::install();
    allocator::configure();
    filemar_ui_base::trace::init(launched);
    filemar_platform::log_to(filemar_ui_base::trace::PlatformLog);
    let platform = filemar_platform::current();
    platform.system().limit_memory();
    let config_dir = filemar_core::store::config_dir();
    // Small files read once before the window exists; everything later stays off the UI thread.
    let (mut settings, settings_report) = Settings::load(&config_dir, platform.path_case());
    settings.map_modes(|mode| filemar_view::registry::registry().known(mode));
    filemar_ui_base::trace::load_report("settings", &settings_report);
    for field in &settings_report.unusable {
        filemar_ui_base::trace::mark(&format!("settings: entries without a name left out of {field}"));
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
    filemar_ui_base::trace::mark("settings loaded");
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
    let mut session_report = filemar_core::store::Report::default();
    let mut session = if separate {
        Session::default()
    } else {
        let (session, report) = Session::load(&config_dir);
        filemar_ui_base::trace::load_report("session", &report);
        session_report = report;
        session
    };
    // A restarted process that did not own the session brings back its own windows.
    if let launch::Replaced::Windows(windows) = replaced {
        session.windows.extend(windows);
    }
    let font = ui_font_family(&config_dir);
    filemar_ui_base::trace::mark("session and fonts loaded");
    // Started at sign-in while filemar runs in the background: the windows wait in the tray.
    let autostart = command_line.has_switch(filemar_platform::AUTOSTART_SWITCH);
    let visible = !(autostart && settings.run_in_background);
    let windows = launch::start_windows(&settings, &session, command_line.folder(), command_line.restart());
    if visible {
        list::prefetch::start(&windows);
    }
    let target = command_line.target;

    gpui_platform::application().run(move |cx: &mut App| {
        filemar_ui_base::trace::mark("event loop running");
        let repaint = filemar_ui_base::worker::repaint_waker(cx);
        cx.set_global(commands::keymap::Keymap::new(&settings.shortcuts));
        let mut shared = shared::Shared::new(settings, session, config_dir, repaint.clone());
        if separate {
            shared.separate();
        }
        cx.set_global(shared);
        filemar_ui_base::theme::read_settings_with(
            |cx| cx.try_global::<shared::Shared>().map(shared::Shared::settings),
            cx,
        );
        if !separate {
            // "Restart apps after signing in": the windows come back after a Windows restart or update.
            platform.system().register_restart();
        }
        // Update checks start 20 s after the start and wake every window when their state changes.
        cx.global::<shared::Shared>().update().start(Box::new(move || repaint()), leftovers);
        filemar_ui_base::theme::load_system_accent(cx);
        filemar_ui_base::theme::set_ui_font(font.clone());
        window_list::init(font, cx);
        window_list::set_process(&runner::link::ThisProcess, cx);
        filemar_ui_base::notice::start(windows::show_notice, cx);
        remote_files::start(windows::ask_upload, cx);
        ops::card::on_details(app::compare_files::show_compare_result, cx);
        watch::on_every_change(windows::folder_changed, cx);
        drop::set_host(&app::dnd::WindowDrops, cx);
        list::budget::count_shown_with(windows::shown_lists, cx);
        filemar_platform::on_failure(filemar_ui_base::notice::error);
        if let Some(notice) = shared::StoreNotice::of(shared::Store::Settings, &settings_report) {
            shared::Shared::show_store_notice(notice, cx);
            // Values left out are saved away right after the start (the file as it was stays as `settings.bad`), so the next start
            // reads a clean file instead of reporting them again. An unreadable file is left for the user to repair:
            // saving would replace it with the defaults.
            if !settings_report.unreadable {
                shared::Shared::change_settings(cx, |_| ());
            }
        }
        if let Some(notice) = shared::StoreNotice::of(shared::Store::Session, &session_report) {
            shared::Shared::show_store_notice(notice, cx);
        }
        shared::watch_tag_index(cx);
        runner::start(runner::Startup { instance, windows, visible, target }, cx);
        list::prefetch::clear();
        cx.activate(true);
    });
}

/// The UI font's family from the machine cache, or looked up (~10 ms, first start only) and cached.
fn ui_font_family(config_dir: &Path) -> Option<String> {
    let platform = filemar_platform::current();
    let (mut machine, report) = MachineCache::load(config_dir);
    filemar_ui_base::trace::load_report("machine cache", &report);
    if let Some(face) = machine.ui_font.as_ref().filter(|f| !f.family.is_empty()) {
        return Some(face.family.clone());
    }
    let face = platform.system().ui_font();
    let family = face.as_ref().map(|f| f.family.clone()).filter(|f| !f.is_empty());
    if machine.ui_font != face {
        machine.ui_font = face;
        if let Err(e) = machine.save(config_dir) {
            filemar_ui_base::trace::log(&format!("cannot save {}: {e}", filemar_core::machine::MACHINE_FILE));
        }
    }
    family
}
