//! filemar on GPUI – the phase 17 port of the egui app in `crates/filemar` (stages in `PLAN.md` phase 17).
//!
//! Environment:
//!   FILEMAR_CONFIG_DIR=<folder>     config folder (settings, session, machine cache)

// Release builds are GUI programs without a console window; debug builds keep the console for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Modules moved over from the egui app carry functions the later port stages use; remove this at the switch.
#![allow(dead_code)]

mod archive;
mod list;
mod theme;
mod window;

use filemar_core::i18n::{self, Language};
use filemar_core::machine::MachineCache;
use filemar_core::session::Session;
use filemar_core::settings::Settings;
use gpui::{App, AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use std::path::{Path, PathBuf};

fn main() {
    let platform = filemar_platform::current();
    let config_dir = filemar_core::store::config_dir();
    // Small files read once before the window exists; everything later stays off the UI thread.
    let settings = Settings::load(&config_dir, platform.path_case());
    i18n::set_language(Language::resolve(&settings.language, &platform.ui_language()));
    let session = Session::load(&config_dir);
    let font = ui_font_family(platform, &config_dir);
    let folder = start_folder(&settings, &session);

    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1100.0), px(700.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions { title: Some(filemar_core::APP_NAME.into()), ..Default::default() }),
            app_id: Some(filemar_core::APP_NAME.to_owned()),
            window_min_size: Some(size(px(480.0), px(320.0))),
            ..Default::default()
        };
        let opened = cx.open_window(options, |window, cx| {
            cx.new(|cx| window::Root::new(platform, &settings, font, folder, window, cx))
        });
        match opened {
            Ok(_) => cx.activate(true),
            Err(e) => {
                eprintln!("filemar: cannot open the window: {e}");
                cx.quit();
            }
        }
    });
}

/// The folder of the first tab: a folder on the command line (Explorer-style parsing comes with the launch
/// handling later in the port), the last session's active tab when tabs are restored, or the home folder.
fn start_folder(settings: &Settings, session: &Session) -> PathBuf {
    if let Some(arg) = std::env::args_os().nth(1).map(PathBuf::from).filter(|p| p.is_dir()) {
        return arg;
    }
    let restored = settings
        .restore_tabs
        .then(|| session.windows.iter().rev().find(|w| !w.tabs.is_empty()))
        .flatten()
        .and_then(|w| w.tabs.get(w.active_tab).or(w.tabs.first()))
        .map(|tab| PathBuf::from(&tab.path));
    restored.or_else(std::env::home_dir).unwrap_or_else(|| PathBuf::from("/"))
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
