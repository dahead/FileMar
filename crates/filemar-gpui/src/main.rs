//! filemar on GPUI – the phase 17 port of the egui app in `crates/filemar` (stages in `PLAN.md` phase 17).
//!
//! Environment:
//!   FILEMAR_CONFIG_DIR=<folder>     config folder (settings, session, machine cache)
//!   FILEMAR_BENCH=<log file>        self-test: measure, append the results to the log and quit (`bench`)

// Release builds are GUI programs without a console window; debug builds keep the console for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Modules moved over from the egui app carry functions the later port stages use; remove this at the switch.
#![allow(dead_code)]

mod anim;
mod app;
mod archive;
mod bench;
mod commands;
mod dialogs;
mod drop;
mod glyphs;
mod icons;
mod list;
mod nav;
mod network;
mod ops;
mod persist;
mod prefs;
mod preview;
mod shared;
mod sidebar;
mod tabs;
mod terminal;
mod theme;
mod toolbar;
mod trace;
mod update;
mod watch;
mod widgets;
mod windows;

use filemar_core::machine::MachineCache;
use filemar_core::session::{Session, TabState, WindowSession};
use filemar_core::settings::Settings;
use gpui::App;
use std::path::{Path, PathBuf};

fn main() {
    let launched = std::time::Instant::now();
    let bench = bench::log_path();
    let platform = filemar_platform::current();
    let config_dir = filemar_core::store::config_dir();
    // Small files read once before the window exists; everything later stays off the UI thread.
    let settings = Settings::load(&config_dir, platform.path_case());
    let session = Session::load(&config_dir);
    let font = ui_font_family(platform, &config_dir);
    let windows = start_windows(&settings, &session, command_line_folder());

    gpui_platform::application().run(move |cx: &mut App| {
        let repaint = shared::repaint_waker(cx);
        let mut shared = shared::Shared::new(platform, settings, session, config_dir, repaint.clone());
        if bench.is_some() {
            // The self-test runs next to a normal filemar and never writes settings or session.
            shared.read_only();
        } else {
            // Update checks start 20 s after the start and wake every window when their state changes.
            shared.update.start(Box::new(move || repaint()));
        }
        cx.set_global(shared);
        windows::init(font, cx);
        for window in windows {
            windows::open_window(window, cx);
        }
        cx.activate(true);
        if let Some(log) = bench.clone() {
            bench::start(log, launched, cx);
        }
    });
    bench::exited();
}

/// A folder on the command line (Explorer-style parsing comes with the launch handling later in the port).
fn command_line_folder() -> Option<PathBuf> {
    std::env::args_os().nth(1).map(PathBuf::from).filter(|p| p.is_dir())
}

/// The windows to open: the saved ones (with `folder` as a new tab in the most recent one), or one window.
fn start_windows(settings: &Settings, session: &Session, folder: Option<PathBuf>) -> Vec<WindowSession> {
    let tab = |path: PathBuf| TabState { path: path.to_string_lossy().into_owned(), ..Default::default() };
    let mut windows = if settings.restore_tabs { session.windows.clone() } else { Vec::new() };
    windows.retain(|w| !w.tabs.is_empty());
    match (windows.last_mut(), folder) {
        (Some(last), Some(folder)) => {
            last.tabs.push(tab(folder));
            last.active_tab = last.tabs.len() - 1;
        }
        (Some(_), None) => {}
        (None, folder) => {
            let path = folder.or_else(std::env::home_dir).unwrap_or_else(|| PathBuf::from("/"));
            windows.push(WindowSession { tabs: vec![tab(path)], ..Default::default() });
        }
    }
    windows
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
