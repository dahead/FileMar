//! filemar's side of the plugins (`docs/plugins.md`): the installed plugins and their state, the plugin host that
//! runs them (`filemar_plugin_host::client::PluginHost`, started only while a plugin should run) and what they
//! contributed ([`registry`]: commands and menu entries; [`view`]: columns, marks, icons, event subscriptions) and
//! their data per folder ([`folders`]). The UI glue – events to the UI thread, messages – is [`pump`]; running a command and
//! the menu entries are `app/plugin_glue.rs`. Installing, replacing and removing plugins is [`manage`] (files:
//! [`package`]), updates [`updates`]; Settings → Plugins is `prefs/plugins.rs`.
//!
//! Folders: `<config>/plugins/<folder>/` holds a plugin (manifest and library), `<config>/plugin-data/<id>/` its
//! data.

pub mod folders;
pub mod manage;
pub mod package;
pub mod pump;
pub mod registry;
pub mod updates;
pub mod view;

use filemar_core::settings::PluginOff;
use filemar_plugin_host::client::{
    CallId, Contribution, Event, HostConfig, HostEvent, Invocation, LogLevel, LossCause, PluginHost,
};
use filemar_plugin_host::manifest::{Incompatible, Installed, Manifest};
use registry::Contributions;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};

/// Log lines kept per plugin (shown in Settings → Plugins).
const LOG_LINES: usize = 200;

/// What a plugin is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// The manifest cannot be read.
    Invalid(String),
    Incompatible(Incompatible),
    Off(PluginOff),
    Loading,
    Running,
    /// It did not start (its `init` failed, or the library could not be loaded).
    Failed(String),
    /// The plugin host cannot run.
    Stopped(String),
}

/// An installed plugin.
pub struct Plugin {
    /// Its folder below the plugin folder.
    pub dir: PathBuf,
    pub manifest: Result<Manifest, String>,
    pub state: State,
}

impl Plugin {
    /// The plugin's name, else its id, else its folder name.
    pub fn name(&self) -> String {
        match &self.manifest {
            Ok(m) if !m.name.trim().is_empty() => m.name.clone(),
            Ok(m) => m.id.clone(),
            Err(_) => self.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        }
    }

    /// The manifest's id (none if the manifest cannot be read).
    pub fn id(&self) -> Option<&str> {
        self.manifest.as_ref().ok().map(|m| m.id.as_str())
    }
}

/// Why a plugin cannot run in this filemar, for the user.
pub fn incompatible_text(why: Incompatible) -> String {
    match why {
        Incompatible::NeedsNewerApi { major, minor } => {
            filemar_core::tf!("Needs a newer filemar (plugin API {}.{}).", major, minor)
        }
        Incompatible::ApiTooOld { major } => filemar_core::tf!("Made for an older filemar (plugin API {}.x).", major),
        Incompatible::Platform => filemar_core::i18n::t("Not made for this operating system.").to_owned(),
    }
}

/// One line of a plugin's log.
#[derive(Clone, Debug)]
pub struct LogLine {
    pub level: LogLevel,
    pub text: String,
}

/// Something the user should learn about (shown by [`pump`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The plugin crashed or hung the host and is turned off (recorded in the settings by the caller).
    Disabled { id: String, name: String, cause: LossCause },
    /// A command run from window `window` failed.
    CallFailed { window: String, text: String },
    /// For the most recently used window's status bar.
    Status { text: String, error: bool },
    /// The host stopped for queued plugin changes ([`manage`]): run them.
    RunChanges,
    /// What the lists or the navigation pane show changed (columns, marks, icons, folder data).
    Repaint,
    /// The plugin subscribed to folder events: tell it about the folders shown now.
    FolderEvents(String),
}

/// A command that runs: the window it was run from, its plugin and title, and how many lines the plugin had logged
/// when it started (for the failure message).
struct Call {
    window: String,
    plugin: String,
    title: String,
    logged: u64,
}

/// A plugin's newest log lines.
#[derive(Default)]
struct Log {
    lines: VecDeque<LogLine>,
    /// Lines written since the start, including those dropped.
    written: u64,
}

/// The plugins of this process.
pub struct Plugins {
    /// Where the plugins live (`<config>/plugins`).
    pub folder: PathBuf,
    /// Where their data lives (`<config>/plugin-data`).
    data_folder: PathBuf,
    /// From the last scan of [`Self::folder`], sorted by folder name.
    pub installed: Vec<Plugin>,
    pub contributions: Contributions,
    pub view: view::ViewContributions,
    pub folders: folders::FolderCache,
    logs: HashMap<String, Log>,
    calls: HashMap<CallId, Call>,
    host: Option<PluginHost>,
    /// Hands the host's events to the UI thread ([`pump`]); `None`: plugins are off in this process (self-test).
    events: Option<pump::EventSender>,
    /// Installs and removals waiting for the host to stop, or running.
    pub changes: manage::Changes,
    /// The result of the last change, for Settings → Plugins: text and whether it is an error.
    pub message: Option<(String, bool)>,
    /// What is known about updates, by plugin id.
    pub updates: HashMap<String, updates::UpdateState>,
}

impl Plugins {
    pub fn new(config_dir: &Path) -> Plugins {
        Plugins {
            folder: config_dir.join("plugins"),
            data_folder: config_dir.join("plugin-data"),
            installed: Vec::new(),
            contributions: Contributions::default(),
            view: view::ViewContributions::default(),
            folders: folders::FolderCache::default(),
            logs: HashMap::new(),
            calls: HashMap::new(),
            host: None,
            events: None,
            changes: manage::Changes::default(),
            message: None,
            updates: HashMap::new(),
        }
    }

    /// Where the data of plugin `id` lives.
    pub fn data_dir(&self, id: &str) -> PathBuf {
        self.data_folder.join(id)
    }

    /// The installed plugin with id `id`.
    pub fn plugin(&self, id: &str) -> Option<&Plugin> {
        self.installed.iter().find(|p| p.id() == Some(id))
    }

    /// The name of plugin `id` for messages.
    pub fn name(&self, id: &str) -> String {
        self.plugin(id).map_or_else(|| id.to_owned(), Plugin::name)
    }

    /// The log of plugin `id`, oldest line first.
    pub fn log(&self, id: &str) -> impl DoubleEndedIterator<Item = &LogLine> {
        self.logs.get(id).into_iter().flat_map(|log| &log.lines)
    }

    /// Takes the result of a scan of the plugin folder and starts / stops plugins to match `off`.
    pub fn set_installed(&mut self, scanned: Vec<Installed>, off: &BTreeMap<String, PluginOff>) {
        self.installed = scanned
            .into_iter()
            .map(|Installed { dir, manifest }| {
                let state = match &manifest {
                    Ok(m) => m.check_compatible().map_or_else(State::Incompatible, |()| State::Loading),
                    Err(e) => State::Invalid(e.to_string()),
                };
                Plugin { dir, manifest: manifest.map_err(|e| e.to_string()), state }
            })
            .collect();
        self.prune_updates();
        self.sync(off);
    }

    /// Hands the host the plugins that should run: compatible and not in `off`. Starts the host for the first one.
    pub fn sync(&mut self, off: &BTreeMap<String, PluginOff>) {
        let mut specs = Vec::new();
        for plugin in &mut self.installed {
            let Ok(manifest) = &plugin.manifest else { continue };
            if matches!(plugin.state, State::Invalid(_) | State::Incompatible(_)) {
                continue;
            }
            if let Some(&why) = off.get(&manifest.id) {
                plugin.state = State::Off(why);
                continue;
            }
            if plugin.state != State::Running {
                plugin.state = State::Loading;
            }
            specs.push(filemar_plugin_host::client::PluginSpec::new(manifest, &plugin.dir, &self.data_folder));
        }
        if self.changes.holds_host() {
            return;
        }
        if self.host.is_none() && !specs.is_empty() {
            self.host = self.start_host();
        }
        if let Some(host) = &self.host {
            host.set_plugins(specs);
        }
    }

    fn start_host(&mut self) -> Option<PluginHost> {
        let events = self.events.clone()?;
        let exe = match HostConfig::default_exe() {
            Ok(exe) => exe,
            Err(e) => {
                self.set_running_state(State::Stopped(e.to_string()));
                return None;
            }
        };
        let language = filemar_core::i18n::language().code().to_owned();
        match PluginHost::start(HostConfig::new(exe, language), move |event| events.send(event)) {
            Ok(host) => Some(host),
            Err(e) => {
                self.set_running_state(State::Stopped(e.to_string()));
                None
            }
        }
    }

    /// Runs plugin command `key` (`plugin.<id>.<command>`) for window `window`; false if no such command runs.
    pub fn invoke(&mut self, key: &str, window: &str, invocation: Invocation) -> bool {
        let (Some(host), Some(command)) = (&self.host, self.contributions.command(key)) else { return false };
        let invocation = Invocation { command: command.id.clone(), ..invocation };
        let call = host.invoke(&command.plugin, invocation);
        let logged = self.logs.get(&command.plugin).map_or(0, |l| l.written);
        let (plugin, title) = (command.plugin.clone(), command.title.clone());
        self.calls.insert(call, Call { window: window.to_owned(), plugin, title, logged });
        true
    }

    /// Tells the plugins that subscribed to folder events about `folder` (a real folder shown in a list; `reason`:
    /// `FOLDER_*`). They answer later with folder data.
    pub fn folder_event(&self, folder: &Path, reason: u32) {
        for plugin in self.view.subscribers(filemar_plugin_api::abi::EVENT_FOLDER) {
            self.folder_event_to(plugin, folder, reason);
        }
    }

    /// Tells `plugin` about `folder` (see [`Self::folder_event`]).
    pub fn folder_event_to(&self, plugin: &str, folder: &Path, reason: u32) {
        let (Some(host), Some(folder)) = (&self.host, folder.to_str()) else { return };
        host.send_event(plugin, Event::Folder { folder: folder.to_owned(), reason });
    }

    /// Removes everything `plugin` contributed and the data it set.
    fn remove_plugin(&mut self, plugin: &str) {
        self.contributions.remove_plugin(plugin);
        self.view.remove_plugin(plugin);
        self.folders.remove_plugin(plugin);
    }

    fn clear_contributions(&mut self) {
        self.contributions.clear();
        self.view.clear();
        self.folders.clear_all();
    }

    fn contribute(&mut self, plugin: &str, contribution: Contribution) -> Option<Notice> {
        match contribution {
            Contribution::Column(c) => self.view.add_column(plugin, c),
            Contribution::Mark(m) => self.view.add_mark(plugin, m),
            Contribution::Icon(i) => self.view.add_icon(plugin, i),
            other => {
                self.contributions.add(plugin, other);
                return None;
            }
        }
        Some(Notice::Repaint)
    }

    /// Takes one event of the host; returns what the user should learn about it.
    pub fn apply(&mut self, event: HostEvent) -> Option<Notice> {
        match event {
            HostEvent::Loaded { plugin } => self.set_state(&plugin, State::Running),
            HostEvent::LoadFailed { plugin, reason } => {
                self.remove_plugin(&plugin);
                self.set_state(&plugin, State::Failed(reason.clone()));
                let text = filemar_core::tf!("The plugin “{}” could not be started: {}", self.name(&plugin), reason);
                return Some(Notice::Status { text, error: true });
            }
            HostEvent::Contributed { plugin, contribution } => return self.contribute(&plugin, contribution),
            HostEvent::Withdrawn { plugin, ids } => {
                self.contributions.withdraw(&plugin, &ids);
                self.view.withdraw(&plugin, &ids);
                return Some(Notice::Repaint);
            }
            HostEvent::Unloaded { plugin } => {
                self.remove_plugin(&plugin);
                if self.state_of(&plugin) == Some(&State::Running) {
                    self.set_state(&plugin, State::Loading);
                }
                return Some(Notice::Repaint);
            }
            HostEvent::Log { plugin, level, text } => self.push_log(plugin, level, text),
            HostEvent::Status { plugin: _, error, text } => return Some(Notice::Status { text, error }),
            HostEvent::Subscribed { plugin, events } => {
                let folder = filemar_plugin_api::abi::EVENT_FOLDER;
                let new = events & folder != 0 && !self.view.subscribers(folder).any(|p| p == plugin);
                self.view.subscribe(&plugin, events);
                return new.then_some(Notice::FolderEvents(plugin));
            }
            HostEvent::FolderData { plugin, data } => {
                self.folders.set(&plugin, data, &self.view);
                return Some(Notice::Repaint);
            }
            HostEvent::FolderCleared { plugin, folder } => {
                self.folders.clear(&plugin, &folder);
                return Some(Notice::Repaint);
            }
            HostEvent::CallDone { call, ok } => {
                let call = self.calls.remove(&call)?;
                if ok {
                    return None;
                }
                let text = match self.error_since(&call.plugin, call.logged) {
                    Some(reason) => filemar_core::tf!("“{}” failed: {}", call.title, reason),
                    None => filemar_core::tf!("“{}” failed.", call.title),
                };
                return Some(Notice::CallFailed { window: call.window, text });
            }
            HostEvent::HostLost { .. } => {
                self.clear_contributions();
                for plugin in &mut self.installed {
                    if plugin.state == State::Running {
                        plugin.state = State::Loading;
                    }
                }
                return Some(Notice::Repaint);
            }
            HostEvent::Disabled { plugin, cause } => {
                self.remove_plugin(&plugin);
                let why = match cause {
                    LossCause::Crash => PluginOff::Crashed,
                    LossCause::Hang => PluginOff::Hung,
                };
                self.set_state(&plugin, State::Off(why));
                return Some(Notice::Disabled { name: self.name(&plugin), id: plugin, cause });
            }
            HostEvent::Idle => return self.host_idle(),
            HostEvent::Stopped { reason } => {
                self.clear_contributions();
                self.set_running_state(State::Stopped(reason.clone()));
                let text = filemar_core::tf!("Plugins are off: {}", reason);
                return Some(Notice::Status { text, error: true });
            }
        }
        None
    }

    /// The newest error `plugin` logged after its `logged`-th line.
    fn error_since(&self, plugin: &str, logged: u64) -> Option<String> {
        let log = self.logs.get(plugin)?;
        let new = usize::try_from(log.written - logged).unwrap_or(usize::MAX);
        log.lines.iter().rev().take(new).find(|l| l.level == LogLevel::Error).map(|l| l.text.clone())
    }

    fn push_log(&mut self, plugin: String, level: LogLevel, text: String) {
        if matches!(level, LogLevel::Error | LogLevel::Warn) {
            eprintln!("plugin {plugin}: {text}");
        }
        let log = self.logs.entry(plugin).or_default();
        if log.lines.len() == LOG_LINES {
            log.lines.pop_front();
        }
        log.lines.push_back(LogLine { level, text });
        log.written += 1;
    }

    fn state_of(&self, id: &str) -> Option<&State> {
        self.plugin(id).map(|p| &p.state)
    }

    fn set_state(&mut self, id: &str, state: State) {
        if let Some(plugin) = self.installed.iter_mut().find(|p| p.id() == Some(id)) {
            plugin.state = state;
        }
    }

    /// Every plugin that should run gets `state`.
    fn set_running_state(&mut self, state: State) {
        for plugin in &mut self.installed {
            if matches!(plugin.state, State::Loading | State::Running) {
                plugin.state = state.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests;
