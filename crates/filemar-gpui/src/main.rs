//! filemar on GPUI – the phase 17 port of the egui app in `crates/filemar` (stages in `PLAN.md` phase 17).
//!
//! Environment:
//!   FILEMAR_CONFIG_DIR=<folder>     config folder (settings, session, machine cache)

// Release builds are GUI programs without a console window; debug builds keep the console for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Modules moved over from the egui app carry functions the later port stages use; remove this at the switch.
#![allow(dead_code)]

mod app;
mod archive;
mod commands;
mod dialogs;
mod drop;
mod icons;
mod list;
mod network;
mod ops;
mod persist;
mod prefs;
mod preview;
mod shared;
mod tabs;
mod terminal;
mod theme;
mod toolbar;
mod trace;
mod update;
mod watch;
mod widgets;

use filemar_core::machine::MachineCache;
use filemar_core::session::{Session, TabState, WindowSession};
use filemar_core::settings::Settings;
use gpui::{App, AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use std::path::{Path, PathBuf};

fn main() {
    let platform = filemar_platform::current();
    let config_dir = filemar_core::store::config_dir();
    // Small files read once before the window exists; everything later stays off the UI thread.
    let settings = Settings::load(&config_dir, platform.path_case());
    let session = Session::load(&config_dir);
    let font = ui_font_family(platform, &config_dir);
    let windows = start_windows(&settings, &session, command_line_folder());

    gpui_platform::application().run(move |cx: &mut App| {
        let repaint = shared::repaint_waker(cx);
        cx.set_global(shared::Shared::new(platform, settings, session, config_dir, repaint.clone()));
        // Update checks start 20 s after the start and wake every window when their state changes.
        cx.global::<shared::Shared>().update.start(Box::new(move || repaint()));
        for window in windows {
            open_window(window, font.clone(), cx);
        }
        cx.activate(true);
    });
}

/// Opens a window with the tabs of `session`.
pub fn open_window(session: WindowSession, font: Option<String>, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1100.0), px(700.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions { title: Some(filemar_core::APP_NAME.into()), ..Default::default() }),
        app_id: Some(filemar_core::APP_NAME.to_owned()),
        window_min_size: Some(size(px(480.0), px(320.0))),
        ..Default::default()
    };
    if let Err(e) = cx.open_window(options, |window, cx| cx.new(|cx| app::Root::new(session, font, window, cx))) {
        eprintln!("filemar: cannot open a window: {e}");
    }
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
