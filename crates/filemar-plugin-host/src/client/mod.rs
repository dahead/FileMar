//! filemar's side of the plugin host: starts it, keeps the wanted plugins loaded, survives crashes and hangs.
//!
//! [`PluginHost`] never blocks its caller: requests go to a supervisor thread and everything that happens comes back
//! as [`HostEvent`]s through the callback given to [`PluginHost::start`] (called on that thread; the UI forwards
//! them to its own thread). A crash or a hang of the host ends every plugin's contributions ([`HostEvent::HostLost`]);
//! the plugin that caused it is disabled ([`HostEvent::Disabled`]) and the others are loaded again in a new host.

mod blame;
mod session;
mod supervisor;

pub use crate::protocol::{CallId, Column, Contribution, Event, FolderData, Icon, Invocation, LogLevel, Mark};

use crate::manifest::Manifest;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;
use supervisor::{Input, Request, Supervisor};

/// How filemar runs the host.
#[derive(Clone, Debug)]
pub struct HostConfig {
    /// The `filemar-plugin-host` executable.
    pub host_exe: PathBuf,
    /// filemar's UI language code, handed to the plugins.
    pub language: String,
    pub timeouts: Timeouts,
}

impl HostConfig {
    pub fn new(host_exe: PathBuf, language: String) -> HostConfig {
        HostConfig { host_exe, language, timeouts: Timeouts::default() }
    }

    /// `filemar-plugin-host` next to the running executable (both ship together).
    pub fn default_exe() -> std::io::Result<PathBuf> {
        let exe = std::env::current_exe()?;
        Ok(exe.with_file_name(format!("filemar-plugin-host{}", std::env::consts::EXE_SUFFIX)))
    }
}

/// How long the host may take before it counts as hung.
#[derive(Clone, Copy, Debug)]
pub struct Timeouts {
    /// From starting the process to its hello.
    pub connect: Duration,
    /// Loading one plugin (its `init`).
    pub load: Duration,
    /// One command, or unloading one plugin.
    pub call: Duration,
}

impl Default for Timeouts {
    fn default() -> Timeouts {
        Timeouts { connect: Duration::from_secs(5), load: Duration::from_secs(10), call: Duration::from_secs(5) }
    }
}

/// A plugin that should run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginSpec {
    /// The manifest's id.
    pub id: String,
    pub library: PathBuf,
    /// Its storage folder (created by the host).
    pub storage_dir: PathBuf,
}

impl PluginSpec {
    /// The spec for an installed plugin in `dir`, storing its data in `<storage_root>/<id>`.
    pub fn new(manifest: &Manifest, dir: &Path, storage_root: &Path) -> PluginSpec {
        PluginSpec {
            id: manifest.id.clone(),
            library: manifest.library_path(dir),
            storage_dir: storage_root.join(&manifest.id),
        }
    }
}

/// Why the host was lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LossCause {
    Crash,
    /// A call did not return in time; the host was killed.
    Hang,
}

/// What happened in the host. `plugin` is the manifest id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostEvent {
    /// The plugin is running; its contributions arrived just before.
    Loaded {
        plugin: String,
    },
    LoadFailed {
        plugin: String,
        reason: String,
    },
    Contributed {
        plugin: String,
        contribution: Contribution,
    },
    /// Contributions removed by id.
    Withdrawn {
        plugin: String,
        ids: Vec<String>,
    },
    /// The plugin is gone with all its contributions.
    Unloaded {
        plugin: String,
    },
    Log {
        plugin: String,
        level: LogLevel,
        text: String,
    },
    /// A message for the status bar.
    Status {
        plugin: String,
        error: bool,
        text: String,
    },
    /// The events the plugin wants (`EVENT_*` flags), replacing the previous set.
    Subscribed {
        plugin: String,
        events: u32,
    },
    /// The plugin's data of one folder, replacing its previous data of that folder.
    FolderData {
        plugin: String,
        data: FolderData,
    },
    /// The plugin removed its data of `folder` (empty: of every folder).
    FolderCleared {
        plugin: String,
        folder: String,
    },
    /// Answer to [`PluginHost::invoke`] and [`PluginHost::send_event`]; on failure the plugin logged why.
    CallDone {
        call: CallId,
        ok: bool,
    },
    /// The host died: every contribution of every plugin is gone. The plugins that are not disabled load again in
    /// a new host (`Loaded` with their contributions follows).
    HostLost {
        cause: LossCause,
    },
    /// The plugin crashed or hung the host and stays off until it is in [`PluginHost::set_plugins`] again; filemar
    /// should record this (Settings → Plugins) and tell the user.
    Disabled {
        plugin: String,
        cause: LossCause,
    },
    /// The host cannot run (cannot start, another build, keeps crashing): all plugins are off and their
    /// contributions gone until the next [`PluginHost::set_plugins`].
    Stopped {
        reason: String,
    },
    /// Answer to a [`PluginHost::set_plugins`] that left no host process running (an empty list, or the host cannot
    /// start): the plugins' files are no longer in use and may be replaced or deleted.
    Idle,
}

/// filemar's handle to the plugin host. Dropping it shuts the host down in the background.
pub struct PluginHost {
    inbox: Sender<Input>,
    next_call: AtomicU64,
}

impl PluginHost {
    /// Starts the supervisor thread; the host process starts with the first non-empty [`PluginHost::set_plugins`].
    pub fn start(config: HostConfig, on_event: impl FnMut(HostEvent) + Send + 'static) -> std::io::Result<PluginHost> {
        let (inbox, rx) = channel();
        let supervisor = Supervisor::new(config, inbox.clone(), on_event);
        std::thread::Builder::new().name("plugin supervisor".into()).spawn(move || supervisor.run(&rx))?;
        Ok(PluginHost { inbox, next_call: AtomicU64::new(1) })
    }

    /// The plugins that should run: missing ones are loaded, others unloaded; an empty list stops the host (waiting
    /// until its process is gone, then [`HostEvent::Idle`]). Also gives disabled plugins and failed loads in the list
    /// a new chance.
    pub fn set_plugins(&self, plugins: Vec<PluginSpec>) {
        let _ = self.inbox.send(Input::SetPlugins(plugins));
    }

    /// Runs a command of a loaded plugin; [`HostEvent::CallDone`] with the returned id answers it.
    pub fn invoke(&self, plugin: &str, invocation: Invocation) -> CallId {
        let call = self.next_call.fetch_add(1, Ordering::Relaxed);
        let _ = self.inbox.send(Input::Call { call, plugin: plugin.to_owned(), request: Request::Invoke(invocation) });
        call
    }

    /// Hands a loaded plugin an event; [`HostEvent::CallDone`] with the returned id says it was handled (a plugin
    /// that is slow to take it counts as hung, like a slow command).
    pub fn send_event(&self, plugin: &str, event: Event) -> CallId {
        let call = self.next_call.fetch_add(1, Ordering::Relaxed);
        let _ = self.inbox.send(Input::Call { call, plugin: plugin.to_owned(), request: Request::Event(event) });
        call
    }
}

impl Drop for PluginHost {
    fn drop(&mut self) {
        let _ = self.inbox.send(Input::Quit);
    }
}
