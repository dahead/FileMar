//! filemar – a fast file manager for Windows and Linux.
//!
//! Environment:
//!   FILEMAR_RENDERER=auto|cpu|gpu   overrides the renderer setting (default: automatic)
//!   FILEMAR_CONFIG_DIR=<folder>     config folder (settings, session, machine cache)

// Release builds are GUI programs without a console window; debug builds keep the console for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod commands;
mod icons;
mod list;
mod render;
mod runner;
mod theme;

use filemar_core::machine::MachineCache;
use filemar_core::settings::Settings;

#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    let platform = filemar_platform::current();
    let config_dir = filemar_core::store::config_dir();
    // Small files read once before the window exists; everything later stays off the UI thread.
    let settings = Settings::load(&config_dir, platform.path_case());
    let mut machine = MachineCache::load(&config_dir);
    let fonts = ui_fonts(&mut machine, &config_dir);

    let renderer = match std::env::var("FILEMAR_RENDERER") {
        Ok(value) => render::parse_choice(&value).unwrap_or_else(|| {
            eprintln!("FILEMAR_RENDERER={value:?} is unknown (expected auto, cpu or gpu), using the setting");
            settings.renderer
        }),
        Err(_) => settings.renderer,
    };
    let app = app::App::new(settings, config_dir.clone(), fonts, start_folder());
    let startup = runner::Startup { renderer, machine, config_dir };
    if let Err(e) = runner::run(app, startup) {
        eprintln!("filemar: {e}");
        std::process::exit(1);
    }
}

/// The folder given on the command line, else the home folder.
fn start_folder() -> std::path::PathBuf {
    let arg = std::env::args_os().nth(1).map(std::path::PathBuf::from).filter(|p| p.is_dir());
    let folder = arg.or_else(std::env::home_dir).unwrap_or_else(|| std::path::PathBuf::from("/"));
    std::path::absolute(&folder).unwrap_or(folder)
}

/// The UI font from the machine cache, or looked up (~10 ms, first start only) and cached.
fn ui_fonts(machine: &mut MachineCache, config_dir: &std::path::Path) -> Option<egui::FontDefinitions> {
    if let Some(fonts) = machine.ui_font.as_ref().and_then(theme::fonts::definitions) {
        return Some(fonts);
    }
    let face = filemar_platform::current().ui_font();
    let fonts = face.as_ref().and_then(theme::fonts::definitions);
    if machine.ui_font != face {
        machine.ui_font = face;
        if let Err(e) = machine.save(config_dir) {
            eprintln!("cannot save {}: {e}", filemar_core::machine::MACHINE_FILE);
        }
    }
    fonts
}
