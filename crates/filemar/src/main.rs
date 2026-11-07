//! filemar – a fast file manager for Windows and Linux.
//!
//! Command line: like explorer.exe (`filemar [folder]`, `/select,<item>`, `shell:Downloads`, `::{CLSID}`, `file:`
//! URLs, see `filemar_core::launch`) – with single instance (default) the folder opens as a tab in the running
//! instance's most recently used window. `--new-window` opens it in a new window instead.
//!
//! Environment:
//!   FILEMAR_RENDERER=auto|cpu|gpu   overrides the renderer setting (default: automatic)
//!   FILEMAR_CONFIG_DIR=<folder>     config folder (settings, session, machine cache)
//!   FILEMAR_BENCH=<log file>        self-test: measure, append the results to the log and quit (`bench`)
//!   FILEMAR_BENCH_DIR=<folder>      folder with 100,000 files for the self-test (created when missing)

// Release builds are GUI programs without a console window; debug builds keep the console for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod anim;
mod app;
mod archive;
mod bench;
mod commands;
mod dialogs;
mod drop;
mod find;
mod icons;
mod list;
mod nav;
mod network;
mod ops;
mod prefs;
mod preview;
mod render;
mod runner;
mod sidebar;
mod tabs;
mod terminal;
mod theme;
mod toolbar;
mod trace;
mod update;
mod watch;

use filemar_core::launch::{self, Target};
use filemar_core::machine::MachineCache;
use filemar_core::session::{Session, TabState, WindowSession};
use filemar_core::settings::Settings;
use filemar_platform::instance::{self, Role};
use std::path::{Path, PathBuf};

#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    let launched = std::time::Instant::now();
    trace::init(launched);
    let bench = bench::log_path();
    let platform = filemar_platform::current();
    let config_dir = filemar_core::store::config_dir();
    // Small files read once before the window exists; everything later stays off the UI thread.
    let settings = Settings::load(&config_dir, platform.path_case());
    let Some((args, target)) = command_line(platform) else { return };
    // What a running instance needs: the resolved target and the switches.
    let mut forward = target.to_forward();
    forward.extend(args.switches.iter().cloned());
    if args.new_window {
        forward.push(launch::NEW_WINDOW_SWITCH.to_owned());
    }
    // The self-test runs on its own, next to a running filemar.
    let shots = std::env::var_os("FILEMAR_THEME_SHOTS").is_some_and(|d| !d.is_empty());
    let instance = if settings.single_instance && bench.is_none() && !shots {
        let role = if args.has_switch(filemar_platform::RESTART_SWITCH) {
            instance::acquire_after_exit(filemar_core::APP_NAME, std::time::Duration::from_secs(15))
        } else {
            instance::acquire(filemar_core::APP_NAME, &forward)
        };
        match role {
            Ok(Role::Secondary) => return,
            Ok(Role::Primary(primary)) => Some(primary),
            Err(e) => {
                eprintln!("single instance unavailable ({e}), running on its own");
                None
            }
        }
    } else {
        None
    };
    trace::mark("settings loaded");
    // Single instance off: a process started while another one runs is not part of the session (like FileMan).
    let peers_dir = config_dir.join("peers");
    let separate = instance.is_none()
        && bench.is_none()
        && !shots
        && filemar_platform::peers::peer_ids(&peers_dir)
            .into_iter()
            .any(|pid| filemar_platform::peers::alive(filemar_core::APP_NAME, &peers_dir, pid));
    let session = if separate { Session::default() } else { Session::load(&config_dir) };
    let mut machine = MachineCache::load(&config_dir);
    let fonts = ui_fonts(&mut machine, &config_dir);
    trace::mark("session and fonts loaded");

    let renderer = match std::env::var("FILEMAR_RENDERER") {
        Ok(value) => render::parse_choice(&value).unwrap_or_else(|| {
            eprintln!("FILEMAR_RENDERER={value:?} is unknown (expected auto, cpu or gpu), using the setting");
            settings.renderer
        }),
        Err(_) => settings.renderer,
    };
    // Theme screenshots copy the CPU renderer's frames.
    let renderer = if shots { filemar_core::settings::RendererChoice::Cpu } else { renderer };
    let autostart = args.has_switch(filemar_platform::AUTOSTART_SWITCH);
    let visible = !(autostart && settings.start_minimized && settings.show_tray_icon);
    let folder = match &target {
        Target::Folder { folder, .. } => Some(folder.clone()),
        _ => None,
    };
    // A restart (update, administrator rights) brings back the tabs even when they are not restored otherwise.
    let restart = args.has_switch(filemar_platform::RESTART_SWITCH);
    let windows = start_windows(&settings, &session, folder, restart).into_iter().map(|w| (w, visible)).collect();
    let mut shared = app::Shared::new(platform, settings, session, config_dir.clone());
    if bench.is_some() || shots {
        shared.read_only();
    } else if separate {
        shared.separate();
    }
    let bench = bench.map(|log| bench::Bench::new(log, launched));
    let startup = runner::Startup { renderer, machine, config_dir, fonts, windows, instance, bench, launch: target };
    if let Err(e) = runner::run(shared, startup) {
        eprintln!("filemar: {e}");
        std::process::exit(1);
    }
}

/// The command line, read like Explorer's and resolved; `None` when it was handed to the system's file manager
/// (Control Panel and other locations filemar cannot show), so this process ends.
fn command_line(platform: &dyn filemar_platform::Platform) -> Option<(launch::Args, Target)> {
    let raw = platform.raw_command_line();
    let argv = || std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned());
    let tokens = match &raw {
        Some(raw) => launch::from_raw(raw),
        None => launch::from_argv(argv()),
    };
    let args = launch::parse(tokens);
    let shell_folder = |name: &str| platform.shell_folder(name);
    let is_file = |path: &Path| path.is_file();
    let style = filemar_core::copy_path::PathStyle::native();
    let target = launch::resolve(&args, &launch::Lookup { style, shell_folder: &shell_folder, is_file: &is_file });
    if target != Target::HandOff {
        return Some((args, target));
    }
    let raw = raw.unwrap_or_else(|| argv().collect::<Vec<_>>().join(" "));
    match platform.hand_off_command_line(&raw) {
        Ok(()) => None,
        Err(e) => {
            eprintln!("cannot show {raw:?}: {e}");
            Some((args, Target::None))
        }
    }
}

/// The windows to open: the saved ones (with `folder` as a new tab in the most recent one), or one window.
fn start_windows(settings: &Settings, session: &Session, folder: Option<PathBuf>, restart: bool) -> Vec<WindowSession> {
    let tab = |path: PathBuf| TabState { path: path.to_string_lossy().into_owned(), ..Default::default() };
    let mut windows = if settings.restore_tabs || restart { session.windows.clone() } else { Vec::new() };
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
