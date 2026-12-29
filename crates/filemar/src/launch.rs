//! The start of the process before GPUI runs: the command line read like Explorer's (`filemar_core::launch`), the
//! single instance (later instances hand their command line to the first one and quit) and the windows to open.

use filemar_core::launch::{self, Forwarded, ProgramCopy, Switch, Target};
use filemar_core::session::{Session, TabState, TabStrip, WindowSession};
use filemar_core::settings::Settings;
use filemar_core::store::{ConfigDir, StoredFile};
use filemar_platform::instance::{self, Primary, Role};
use futures::channel::mpsc::UnboundedSender;
use std::path::PathBuf;

/// How long a restarted process (update, administrator rights) waits for the old one to quit.
const RESTART_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

/// The command line, read and resolved.
pub(crate) struct CommandLine {
    pub(crate) args: launch::Args,
    pub(crate) target: Target,
}

impl CommandLine {
    /// A restart (update, administrator rights): wait for the old process, bring back its tabs.
    pub(crate) fn restart(&self) -> bool {
        self.args.has(&Switch::Restart)
    }

    /// The folder the command line asks for (it opens as a tab in the most recent window).
    pub(crate) fn folder(&self) -> Option<PathBuf> {
        match &self.target {
            Target::Folder { folder, .. } => Some(folder.to_path()),
            _ => None,
        }
    }

    /// What a running instance needs: the resolved target and the switches.
    /// It says which copy of filemar this process is, so an older running copy makes way for it.
    fn forward(&self) -> Forwarded {
        let copy = std::env::current_exe().ok().map(|program| Switch::FromCopy(ProgramCopy::of_this_build(program)));
        Forwarded { target: self.target.clone(), switches: self.args.switches.iter().cloned().chain(copy).collect() }
    }
}

/// What the command line asks this process to do.
pub(crate) enum Request {
    /// Show windows, here or in the running instance.
    Show(CommandLine),
    /// Print the version (`--version`) and end.
    PrintVersion,
    /// Nothing more: the system's file manager took the command line (Control Panel and other locations filemar cannot
    /// show), so this process ends.
    HandedOff,
}

/// The command line, read like Explorer's and resolved.
pub(crate) fn request() -> Request {
    let platform = filemar_platform::current();
    let raw = platform.system().raw_command_line();
    let argv = || std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned());
    let tokens = match &raw {
        Some(raw) => launch::from_raw(raw),
        None => launch::from_argv(argv()),
    };
    let args = launch::parse(tokens);
    if args.has(&Switch::Version) {
        return Request::PrintVersion;
    }
    let target = launch::resolve(&args, &SystemLookup(filemar_platform::place_rules()));
    if target != Target::HandOff {
        return Request::Show(CommandLine { args, target });
    }
    let raw = raw.unwrap_or_else(|| argv().collect::<Vec<_>>().join(" "));
    match platform.system().hand_off_command_line(&raw) {
        Ok(()) => Request::HandedOff,
        Err(e) => {
            filemar_ui_base::trace::log(&format!("cannot show {raw:?}: {e}"));
            Request::Show(CommandLine { args, target: Target::None })
        }
    }
}

/// Sends what the system asks the running filemar to show at `urls` to `shown` (macOS, which hands folders to the
/// running program instead of starting another one). Resolved on a worker: a URL may lie on a server.
pub(crate) fn show_urls(urls: Vec<String>, shown: UnboundedSender<Target>) {
    filemar_ui_base::worker::spawn("shown-urls", move || {
        let lookup = SystemLookup(filemar_platform::place_rules());
        for target in urls.iter().filter_map(|url| launch::resolve_shown(url, &lookup)) {
            let _ = shown.unbounded_send(target);
        }
    });
}

/// What the single instance decided.
pub(crate) enum Instance {
    /// This process is the single instance: later ones hand their command line to it.
    Primary(Primary),
    /// Runs on its own (single instance off, or the socket is unavailable).
    Alone,
    /// Another instance took the command line: this process ends.
    Handed,
}

/// Becomes the single instance, or hands the command line to the running one. A restart waits for the old process
/// to quit and takes its place instead.
pub(crate) fn single_instance(command_line: &CommandLine, config_dir: &ConfigDir) -> Instance {
    let name = instance_name(config_dir);
    let role = if command_line.restart() {
        instance::acquire_after_exit(&name, RESTART_WAIT)
    } else {
        instance::acquire(&name, &command_line.forward().to_args())
    };
    match role {
        Ok(Role::Secondary) => Instance::Handed,
        Ok(Role::Primary(primary)) => Instance::Primary(primary),
        Err(e) => {
            filemar_ui_base::trace::log(&format!("single instance unavailable ({e}), running on its own"));
            Instance::Alone
        }
    }
}

/// The socket name: with its own config folder (`FILEMAR_CONFIG_DIR`) filemar is another instance, so a test run
/// never hands its folders to the filemar on the desktop. FNV-1a keeps the name the same across builds.
fn instance_name(config_dir: &ConfigDir) -> String {
    if !ConfigDir::is_overridden() {
        return filemar_core::APP_NAME.to_owned();
    }
    let hash = config_dir
        .as_path()
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{}-{hash:016x}", filemar_core::APP_NAME)
}

/// Whether another filemar process with this config folder runs (single instance off): then this one is not part
/// of the session.
pub(crate) fn another_process_runs(config_dir: &ConfigDir) -> bool {
    let dir = config_dir.peers_dir();
    filemar_platform::peers::peer_ids(&dir)
        .into_iter()
        .any(|pid| filemar_platform::peers::alive(filemar_core::APP_NAME, &dir, pid))
}

/// A restart with single instance off: waits (up to [`RESTART_WAIT`]) until the process being replaced has quit, so
/// it has written its session and is not taken for another running process.
pub(crate) fn wait_for_replaced(command_line: &CommandLine, config_dir: &ConfigDir) {
    let Some(pid) = command_line.args.from_pid().filter(|_| command_line.restart()) else { return };
    let dir = config_dir.peers_dir();
    let until = std::time::Instant::now() + RESTART_WAIT;
    while filemar_platform::peers::alive(filemar_core::APP_NAME, &dir, pid) && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// What a restart takes over from the process it replaces.
pub(crate) enum Replaced {
    /// No restart.
    Nothing,
    /// That process owned the session (it saved `session.json`): this one owns it now, whatever else runs.
    Owner,
    /// That process did not own the session and handed over its windows (read once, then removed).
    Windows(Vec<WindowSession>),
}

/// What the process this one replaces (`--restart --from-pid=<id>`) left for it.
pub(crate) fn replaced(command_line: &CommandLine, config_dir: &ConfigDir) -> Replaced {
    let Some(pid) = command_line.args.from_pid().filter(|_| command_line.restart()) else { return Replaced::Nothing };
    let handoff = StoredFile::RestartHandoff(pid);
    let path = config_dir.file(handoff);
    if !path.exists() {
        return Replaced::Owner;
    }
    let (windows, report) = filemar_core::store::load(&path);
    filemar_ui_base::trace::load_report(handoff, &report);
    let _ = std::fs::remove_file(&path);
    Replaced::Windows(windows)
}

/// The windows to open: the saved ones (with `folder` as a new tab in the most recent one), or one window. A
/// restart brings back the tabs even when they are not restored otherwise.
pub(crate) fn start_windows(
    settings: &Settings,
    session: &Session,
    folder: Option<PathBuf>,
    restart: bool,
) -> Vec<WindowSession> {
    let tab = |path: PathBuf| TabState { place: crate::archive::place_of(&path), ..TabState::default() };
    let mut windows = if settings.windows.restore_tabs || restart { session.windows.clone() } else { Vec::new() };
    windows.retain(|w| !w.strip.tabs.is_empty());
    match (windows.last_mut(), folder) {
        (Some(last), Some(folder)) => {
            last.strip.push_active(tab(folder));
        }
        (Some(_), None) => {}
        (None, folder) => {
            let path = folder.or_else(std::env::home_dir).unwrap_or_else(|| PathBuf::from("/"));
            windows.push(WindowSession { strip: TabStrip::single(tab(path)), ..Default::default() });
        }
    }
    windows
}

/// The command line's lookups on this system: shell folders from the platform, files on the disk.
struct SystemLookup<R>(R);

impl<R: filemar_fs::path::PlaceRules> launch::LaunchLookup for SystemLookup<R> {
    fn style(&self) -> filemar_core::copy_path::PathStyle {
        filemar_core::copy_path::PathStyle::native()
    }

    fn shell_folder(&self, name: &str) -> Option<filemar_fs::path::LocalPath> {
        filemar_platform::current().places().shell_folder(name).map(filemar_fs::path::LocalPath::from_system)
    }

    fn is_file(&self, path: &filemar_fs::path::LocalPath) -> bool {
        path.is_file()
    }

    fn is_package(&self, path: &filemar_fs::path::LocalPath) -> bool {
        filemar_platform::current().items().is_package(path)
    }

    fn rules(&self) -> &dyn filemar_fs::path::PlaceRules {
        &self.0
    }
}
