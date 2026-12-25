//! filemar, a GPUI application.
//!
//! Command line: like explorer.exe (`filemar [folder]`, `/select,<item>`, `shell:Downloads`, `::{CLSID}`, `file:`
//! URLs, see `filemar_core::launch`) – with single instance (default) the folder opens as a tab in the running
//! instance's most recently used window. `--new-window` opens it in a new window instead. `--version` prints the
//! version and build number and quits.
//!
//! Environment:
//!   FILEMAR_CONFIG_DIR=<folder>     config folder (settings, session, machine cache)
//!   FILEMAR_TRACE=<log file>        time stamps of the start and exit steps (`trace`)
// Release builds are GUI programs without a console window; debug builds keep the console for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod action_error;
mod allocator;
mod app;
mod app_state;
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
mod kept_data;
mod launch;
mod list;
mod nav;
mod network;
mod ops;
mod persist;
mod places;
mod prefs;
mod preview;
mod program_version;
mod remote_files;
mod runner;
mod screen;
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

use crate::app_state::settings_store::SettingsStore;
use app_state::notices::{StoreNotice, StoreNotices};
use filemar_core::machine::FontFamily;
use filemar_core::machine::MachineCache;
use filemar_core::session::Session;
use filemar_core::settings::Settings;
use filemar_core::store::{ConfigDir, StoredFile};
use gpui::App;
use program_version::ProgramVersion;

fn main() {
    // Before anything else (single thread): a program started after an update tells the old one that it runs.
    filemar_core::update::confirm_start();
    let launched = std::time::Instant::now();
    allocator::configure();
    filemar_ui_base::trace::init(launched);
    filemar_platform::log_to(filemar_ui_base::trace::PlatformLog);
    let platform = filemar_platform::current();
    platform.system().limit_memory();
    // Before the settings and the running instance: a process that only prints or hands off touches neither.
    let command_line = match launch::request() {
        launch::Request::Show(command_line) => command_line,
        launch::Request::PrintVersion => {
            if let Err(e) = platform.system().print_line(&ProgramVersion::RUNNING.to_string()) {
                filemar_ui_base::trace::log(&format!("cannot print the version: {e}"));
                std::process::exit(1);
            }
            return;
        }
        launch::Request::HandedOff => return,
    };
    let config_dir = ConfigDir::current();
    // Small files read once before the window exists; everything later stays off the UI thread.
    let (mut settings, settings_report, nameless) = Settings::load(&config_dir, platform.path_case());
    let settings_on_disk = settings.clone();
    settings.list.map_modes(|mode| crate::app::views::registry().known(mode));
    filemar_ui_base::trace::load_report(StoredFile::Settings, &settings_report);
    for list in nameless {
        filemar_ui_base::trace::mark(&format!("settings: entries without a name left out of {}", list.key()));
    }
    let instance = match settings.windows.single_instance {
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
    // The process this one replaced: its update files are leftovers even while it is still quitting.
    let replaced_pid = command_line.args.from_pid().filter(|_| command_line.restart());
    let mut session_report = filemar_core::store::Report::default();
    let mut session = if separate {
        Session::default()
    } else {
        let (session, report) = Session::load(&config_dir);
        filemar_ui_base::trace::load_report(StoredFile::Session, &report);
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
    let autostart = command_line.args.has(&filemar_core::launch::Switch::Autostart);
    let visible = !(autostart && settings.windows.run_in_background);
    // The last process ended with its login session (a system restart): its windows come back like after a restart.
    let comes_back = command_line.restart() || (!separate && platform.system().ended_with_session());
    let windows = launch::start_windows(&settings, &session, command_line.folder(), comes_back);
    if visible {
        list::prefetch::start(&windows, settings.list.max_learned_folders);
    }
    let target = command_line.target;

    let application = gpui_platform::application();
    application.on_reopen(runner::on_reopen);
    // Registered before the event loop: the folder filemar is started with on macOS comes right at its beginning.
    let (show, shown) = futures::channel::mpsc::unbounded();
    application.on_open_urls(move |urls| launch::show_urls(urls, show.clone()));
    application.run(move |cx: &mut App| {
        filemar_ui_base::trace::mark("event loop running");
        let repaint = filemar_ui_base::worker::repaint_waker(cx);
        let start = app_state::startup::Start {
            settings,
            settings_on_disk,
            session,
            config_dir,
            separate,
            repaint,
            font,
            replaced_pid,
        };
        app_state::startup::install(start, cx);
        if !separate {
            // The windows come back after a system restart.
            platform.system().register_restart();
        }
        if let Some(notice) = StoreNotice::of(StoredFile::Settings, &settings_report) {
            StoreNotices::show(notice, cx);
            // Values left out are saved away right after the start (the file as it was stays as `settings.bad`), so the next start
            // reads a clean file instead of reporting them again. An unreadable file is left for the user to repair:
            // saving would replace it with the defaults.
            if settings_report.state != filemar_core::store::LoadState::Unreadable {
                SettingsStore::change(cx, |_| ());
            }
        }
        if let Some(notice) = StoreNotice::of(StoredFile::Session, &session_report) {
            StoreNotices::show(notice, cx);
        }
        tag_index::watch(cx);
        runner::start(runner::Startup { instance, windows, visible, target, shown }, cx);
        list::prefetch::clear();
        cx.activate(true);
    });
}

/// The UI font's family from the machine cache, or looked up (~10 ms, first start only) and cached.
fn ui_font_family(config_dir: &ConfigDir) -> Option<FontFamily> {
    let platform = filemar_platform::current();
    let (mut machine, report) = MachineCache::load(config_dir);
    filemar_ui_base::trace::load_report(StoredFile::MachineCache, &report);
    if let Some(family) = machine.ui_font.as_ref().and_then(|f| f.family.clone()) {
        return Some(family);
    }
    let face = platform.system().ui_font();
    let family = face.as_ref().and_then(|f| f.family.clone());
    if machine.ui_font != face {
        machine.ui_font = face;
        if let Err(e) = machine.save(config_dir) {
            filemar_ui_base::trace::log(&format!("cannot save {}: {e}", StoredFile::MachineCache.file_name()));
        }
    }
    family
}
