//! filemar's side of the plugins (`docs/plugins.md`): the installed plugins and their state, the plugin host that
//! runs them (`filemar_plugin_host::client::PluginHost`, started only while a plugin should run) and what they
//! contributed ([`registry`]: commands and menu entries; [`view`]: columns, marks, icons, event subscriptions;
//! [`ui`]: buttons, toolbars, menu bar entries, status bar items; [`providers`]; [`settings`]) and their data per
//! folder ([`folders`]); API 0.4's navigation pane sections ([`places`]) and virtual folders ([`virtual_folders`]);
//! API 0.9's surfaces ([`surfaces`]). The host's events are taken in [`apply`]; the UI glue – events to the UI thread, messages
//! – is [`pump`], queries are answered in [`queries`], actions run in [`actions`], events for the plugins are sent
//! by [`events`]; notifications and progress cards are [`notes`]. Running a command and the menu entries are
//! `app/plugin_glue.rs`. Installing, replacing and removing plugins is [`manage`] (files: [`package`]), updates
//! [`updates`]; Settings → Plugins is `prefs/plugins.rs`.
//!
//! Folders: `<config>/plugins/<folder>/` holds a plugin (manifest and library), `<config>/plugin-data/<id>/` its
//! data; the plugins that come with filemar live in the program's plugin folder ([`bundled`]).

mod act_general;
mod act_ops;
pub mod act_tabs;
pub mod actions;
mod apply;
pub mod bundled;
pub mod events;
pub mod folder_events;
pub mod folders;
mod info;
mod journal;
pub mod manage;
pub mod notes;
pub mod package;
pub mod places;
pub mod providers;
pub mod pump;
pub mod queries;
pub mod registry;
mod sections;
mod select;
pub mod settings;
pub mod surfaces;
pub mod targets;
pub mod ui;
pub mod updates;
pub mod vfs;
pub mod view;
pub mod virtual_folders;
pub mod waits;

use bundled::Source;
use filemar_core::settings::{PluginOff, Settings};
use filemar_plugin_host::client::{
    Action, Event, HostConfig, Invocation, LossCause, PluginHost, Query, QueryId, Theme,
};
use filemar_plugin_host::manifest::{Incompatible, Installed, Manifest};
pub use journal::{LogsChanged, Taken};
use registry::Contributions;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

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
    pub source: Source,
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
        Incompatible::ApiTooOld { major, minor } => {
            filemar_core::tf!("Made for an older filemar (plugin API {}.{}).", major, minor)
        }
        Incompatible::Platform => filemar_core::i18n::t("Not made for this operating system.").to_owned(),
    }
}

/// Something the user should learn about (shown by [`pump`]).
#[derive(Clone, Debug, PartialEq)]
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
    /// The plugin registered a virtual folder: lists showing one of its virtual folders read it again.
    VirtualFolder(String),
    /// Entries of the plugin's level `path` changed: lists showing or caching it change in place.
    EntriesChanged {
        plugin: String,
        path: String,
        added: filemar_plugin_host::client::NodeList,
        changed: filemar_plugin_host::client::NodeList,
        removed: Vec<String>,
    },
    /// The plugin described its level `path` anew (`level_changed`) or, with `None`, registered a profile again:
    /// lists showing its levels follow and select the entries with the addresses `selected` (none: their selection
    /// stays).
    LevelChanged { plugin: String, path: Option<String>, selected: Vec<String> },
    /// The plugin asks something ([`queries`]).
    Query { plugin: String, query: QueryId, request: Query },
    /// The plugin asks filemar to do something ([`actions`]).
    Action { plugin: String, action: Action },
}

/// The plugins of this process.
pub struct Plugins {
    /// Where the plugins live (`<config>/plugins`).
    pub folder: PathBuf,
    /// Where the plugins that come with filemar live (the program's plugin folder; none in the self-test).
    pub bundled_folder: Option<PathBuf>,
    /// The setup turned the plugins that come with filemar on.
    bundled_on: bool,
    /// Where their data lives (`<config>/plugin-data`).
    data_folder: PathBuf,
    /// From the last scan of [`Self::folder`], sorted by folder name.
    pub installed: Vec<Plugin>,
    pub contributions: Contributions,
    pub view: view::ViewContributions,
    pub ui: ui::UiContributions,
    pub settings: settings::SettingDefs,
    pub folders: folders::FolderCache,
    pub places: places::Places,
    pub notes: notes::Notes,
    /// The theme last handed to the plugins.
    pub theme: Theme,
    /// The language last handed to the plugins.
    language: String,
    /// Plugins that got `APP_STARTED`.
    started: HashSet<String>,
    /// Icon or thumbnail providers changed: the cached images must be made again ([`Plugins::take_images_changed`]).
    images_changed: bool,
    /// Log lines and running commands ([`journal`]).
    journal: std::cell::RefCell<journal::Journal>,
    host: Option<PluginHost>,
    /// Hands the host's events to the UI thread ([`pump`]); `None`: plugins are off in this process (self-test without the group `plugins`).
    events: Option<pump::EventSender>,
    /// Installs and removals waiting for the host to stop, or running.
    pub changes: manage::Changes,
    /// The result of the last change, for Settings → Plugins: text and whether it is an error.
    pub message: Option<(String, bool)>,
    /// What is known about updates, by plugin id.
    pub updates: HashMap<String, updates::UpdateState>,
    /// Who does not answer the heartbeat and waits for the user's word: plugin ids, `None` for the plugin host as
    /// a whole. Every window shows a bar for each (`app/plugin_silent.rs`).
    pub silent: Vec<Option<String>>,
    /// Unanswered heartbeat requests in a row before the user is asked (the setting of that name).
    heartbeat_misses: u32,
}

impl Plugins {
    pub fn new(config_dir: &Path) -> Plugins {
        Plugins {
            folder: config_dir.join("plugins"),
            bundled_folder: std::env::current_exe().ok().map(|exe| filemar_core::update::bundled_plugins_dir(&exe)),
            bundled_on: false,
            data_folder: config_dir.join("plugin-data"),
            installed: Vec::new(),
            contributions: Contributions::default(),
            view: view::ViewContributions::default(),
            ui: ui::UiContributions::default(),
            settings: settings::SettingDefs::default(),
            folders: folders::FolderCache::default(),
            places: places::Places::default(),
            notes: notes::Notes::default(),
            theme: Theme::default(),
            language: filemar_core::i18n::language().code().to_owned(),
            started: HashSet::new(),
            images_changed: false,
            journal: Default::default(),
            host: None,
            events: None,
            changes: manage::Changes::default(),
            message: None,
            updates: HashMap::new(),
            silent: Vec::new(),
            heartbeat_misses: 5,
        }
    }

    /// Plugins and their data in other folders (the self-test's own plugin folder), without the plugins that come
    /// with filemar.
    pub fn use_folders(&mut self, plugins: PathBuf, data: PathBuf) {
        self.folder = plugins;
        self.data_folder = data;
        self.bundled_folder = None;
    }

    /// Where a package of plugin `id` is installed: the folder of the installed plugin, else a new folder in the
    /// user's plugin folder (also for an update of a plugin that comes with filemar: the program's folder is the
    /// program's).
    pub fn install_target(&self, id: &str) -> PathBuf {
        match self.plugin(id) {
            Some(plugin) if plugin.source != Source::Bundled => plugin.dir.clone(),
            _ => self.folder.join(id),
        }
    }

    /// Whether plugin `id` comes with filemar (turning it on is remembered in `plugins_on`).
    pub fn ships(&self, id: &str) -> bool {
        self.plugin(id).is_some_and(|p| p.source.ships())
    }

    /// Before a package of plugin `id` goes into the user's plugin folder: a plugin that comes with filemar and is off
    /// stays off (a copy in the user's folder runs unless turned off). True if `settings` changed.
    pub fn keep_off(&self, id: &str, settings: &mut Settings) -> bool {
        let off =
            self.plugin(id).is_some_and(|p| p.source == Source::Bundled && p.state == State::Off(PluginOff::User));
        off && settings.plugins_off.insert(id.to_owned(), PluginOff::User).is_none()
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

    /// Takes the result of a scan of the plugin folders and starts / stops plugins to match the settings.
    pub fn set_scan(&mut self, scan: bundled::Scan, settings: &Settings) {
        self.bundled_on = scan.bundled_on;
        self.installed = scan
            .plugins
            .into_iter()
            .map(|(Installed { dir, manifest }, source)| {
                let state = match &manifest {
                    Ok(m) => m.check_compatible().map_or_else(State::Incompatible, |()| State::Loading),
                    Err(e) => State::Invalid(e.to_string()),
                };
                Plugin { dir, manifest: manifest.map_err(|e| e.to_string()), state, source }
            })
            .collect();
        self.prune_updates();
        self.sync(settings);
    }

    /// Hands the host the plugins that should run: compatible and not in `plugins_off` (one in the program's plugin
    /// folder also turned on by the user or the setup), with their stored settings. Starts the host for the first one.
    pub fn sync(&mut self, all: &Settings) {
        self.heartbeat_misses = all.plugin_heartbeat_misses.max(1);
        let mut specs = Vec::new();
        for plugin in &mut self.installed {
            let Ok(manifest) = &plugin.manifest else { continue };
            if matches!(plugin.state, State::Invalid(_) | State::Incompatible(_)) {
                continue;
            }
            let off = match all.plugins_off.get(&manifest.id) {
                Some(&why) => Some(why),
                None if plugin.source == Source::Bundled
                    && !self.bundled_on
                    && !all.plugins_on.contains(&manifest.id) =>
                {
                    Some(PluginOff::User)
                }
                None => None,
            };
            if let Some(why) = off {
                plugin.state = State::Off(why);
                continue;
            }
            if plugin.state != State::Running {
                plugin.state = State::Loading;
            }
            let mut spec = filemar_plugin_host::client::PluginSpec::new(manifest, &plugin.dir, &self.data_folder);
            spec.settings = settings::stored(all, &manifest.id);
            specs.push(spec);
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
        let mut config = HostConfig::new(exe, self.language.clone());
        config.app_version = env!("CARGO_PKG_VERSION").to_owned();
        config.theme = self.theme;
        config.heartbeat.misses = self.heartbeat_misses;
        match PluginHost::start(config, move |event| events.send(event)) {
            Ok(host) => {
                providers::set_client(Some(host.providers()));
                Some(host)
            }
            Err(e) => {
                self.set_running_state(State::Stopped(e.to_string()));
                None
            }
        }
    }

    /// Runs plugin command `key` (`plugin.<id>.<command>`) for window `window`; false if no such command runs.
    pub fn invoke(&self, key: &str, window: &str, invocation: Invocation) -> bool {
        let (Some(host), Some(command)) = (&self.host, self.contributions.command(key)) else { return false };
        let invocation = Invocation { command: command.id.clone(), ..invocation };
        let call = host.invoke(&command.plugin, invocation);
        self.call_started(call, window, &command.plugin, &command.title);
        true
    }

    /// Tells the plugins that subscribed to folder events about `folder` (a real folder shown in a list; `reason`:
    /// `FOLDER_*`). They answer later with folder data.
    pub fn folder_event(&self, folder: &Path, reason: u32, names: Vec<String>) {
        for plugin in self.view.subscribers(filemar_plugin_api::abi::EVENT_FOLDER) {
            self.folder_event_to(plugin, folder, reason, names.clone());
        }
    }

    /// Tells `plugin` about `folder` (see [`Self::folder_event`]).
    pub fn folder_event_to(&self, plugin: &str, folder: &Path, reason: u32, names: Vec<String>) {
        let (Some(host), Some(folder)) = (&self.host, folder.to_str()) else { return };
        host.send_event(plugin, Event::Folder { folder: folder.to_owned(), reason, names });
    }

    /// Whether icon or thumbnail providers changed since the last call.
    pub fn take_images_changed(&mut self) -> bool {
        std::mem::take(&mut self.images_changed)
    }

    /// The running host, if any.
    pub fn host(&self) -> Option<&PluginHost> {
        self.host.as_ref()
    }

    /// Hands `event` to `plugin` (answers to its dialogs and operations, settings the user changed).
    pub fn send_event(&self, plugin: &str, event: Event) {
        if let Some(host) = &self.host {
            host.send_event(plugin, event);
        }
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
