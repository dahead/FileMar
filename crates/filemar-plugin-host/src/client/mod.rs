//! filemar's side of the plugin host: starts it, keeps the wanted plugins loaded, survives crashes and hangs.
//!
//! [`PluginHost`] never blocks its caller: requests go to a supervisor thread and everything that happens comes back
//! as [`HostEvent`]s through the callback given to [`PluginHost::start`] (called on that thread; the UI forwards
//! them to its own thread). The plugins run in one shared host process, except those whose manifest asks for a
//! process of their own (`process = "own"`). A crash of a host process ends the contributions of its plugins
//! ([`HostEvent::HostLost`]); the plugin that caused it is disabled ([`HostEvent::Disabled`]) and the others are
//! loaded again in a new process.
//!
//! No call has a time limit. While calls are open, the supervisor asks the host for its heartbeat
//! ([`Heartbeat`]): a plugin – or the host as a whole – that leaves several requests in a row unanswered is
//! reported ([`HostEvent::NotResponding`]) and the user decides: [`PluginHost::keep_waiting`] or
//! [`PluginHost::give_up`].

mod blame;
mod heartbeat;
mod hosts;
mod jobs;
mod messages;
mod session;
mod supervisor;

pub use jobs::{JobControl, JobMsg};

pub use crate::protocol::{
    Action, Address, Answer, Ask, AskWhat, Attributes, Blob, Button, CallId, CanvasEvent, CanvasInput, CanvasPixels,
    Cell, Clipboard, Column, CommandInfo, Contribution, Description, Dialog, DocImage, DocLine, Event, Field, FileAsk,
    FileOperation, FolderData, FolderPart, FormField, IS_CONTAINER, Icon, Invocation, Item, JobProgress, ListInfo,
    ListRef, LogLevel, MENU_DROPDOWN, MENU_NODES, Mark, Menu, NodeList, NodeListInfo, NodeParts, NodeRec, NodeType,
    Offers, OwnedValue, Profile, ProvideRequest, Provided, Provider, Query, QueryId, Reply, Search, Select,
    SelectionInfo, Setting, SidebarEntry, Span, StatusItem, Surface, SurfaceContent, TabAction, TabInfo, Takeover,
    Text, Theme, TrashItem, VIRTUAL_CACHE, Value, VirtualFolder, WindowInfo,
};

use crate::manifest::{Manifest, Process};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use std::time::Duration;
use supervisor::{Input, Request, Supervisor};

/// How filemar runs the host.
#[derive(Clone, Debug)]
pub struct HostConfig {
    /// The `filemar-plugin-host` executable.
    pub host_exe: PathBuf,
    /// filemar's UI language code, handed to the plugins ([`PluginHost::set_language`] changes it).
    pub language: String,
    /// filemar's version.
    pub app_version: String,
    /// filemar's theme ([`PluginHost::set_theme`] changes it).
    pub theme: Theme,
    /// How long the host process gets from its start to its hello: before the connection stands there is
    /// nothing to ask.
    pub connect: Duration,
    pub heartbeat: Heartbeat,
}

impl HostConfig {
    pub fn new(host_exe: PathBuf, language: String) -> HostConfig {
        HostConfig {
            host_exe,
            language,
            app_version: String::new(),
            theme: Theme::default(),
            connect: Duration::from_secs(5),
            heartbeat: Heartbeat::default(),
        }
    }

    /// `filemar-plugin-host` next to the running executable (both ship together).
    pub fn default_exe() -> std::io::Result<PathBuf> {
        let exe = std::env::current_exe()?;
        Ok(exe.with_file_name(format!("filemar-plugin-host{}", std::env::consts::EXE_SUFFIX)))
    }
}

/// The heartbeat: while calls are open, filemar asks the host every `interval`; a plugin (or the host) that
/// leaves `misses` requests in a row unanswered is reported as not responding.
#[derive(Clone, Copy, Debug)]
pub struct Heartbeat {
    pub interval: Duration,
    pub misses: u32,
}

impl Default for Heartbeat {
    fn default() -> Heartbeat {
        Heartbeat { interval: Duration::from_secs(1), misses: 5 }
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
    /// The values of its settings the user changed: (id, value).
    pub settings: Vec<(String, String)>,
    /// The API minor its manifest declares.
    pub api_minor: u16,
    /// The host process it runs in: the shared one, or one of its own.
    pub process: Process,
}

impl PluginSpec {
    /// The spec for an installed plugin in `dir`, storing its data in `<storage_root>/<id>`.
    pub fn new(manifest: &Manifest, dir: &Path, storage_root: &Path) -> PluginSpec {
        PluginSpec {
            id: manifest.id.clone(),
            library: manifest.library_path(dir),
            storage_dir: storage_root.join(&manifest.id),
            settings: Vec::new(),
            api_minor: manifest.api_version().map_or(0, |(_, minor)| minor),
            process: manifest.process,
        }
    }
}

/// Why the host was lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LossCause {
    Crash,
    /// It did not answer the heartbeat and the user gave up on it (or the host did not connect in time); the
    /// host was killed.
    Hang,
}

/// How a wait of [`HostEvent::Waiting`] goes.
#[derive(Clone, Debug, PartialEq)]
pub enum WaitState {
    /// It took long enough to be shown.
    Shown,
    /// The wait is for an operation the user started, and its plugin reports progress: it shows as a card with
    /// this title, where the user can pause and cancel it.
    Card(String),
    /// The plugin reported how far its job is.
    Progress(JobProgress),
    /// It ended: answered, failed or given up.
    Over,
}

/// What happened in the host. `plugin` is the manifest id.
#[derive(Clone, Debug, PartialEq)]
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
    /// One part of the plugin's data of one folder (API 0.9), replacing that part.
    FolderPart {
        plugin: String,
        folder: String,
        part: FolderPart,
    },
    /// The plugin removed its data of `folder` (empty: of every folder).
    FolderCleared {
        plugin: String,
        folder: String,
    },
    /// The entries of one of the plugin's navigation pane sections, replacing the previous ones.
    SidebarEntries {
        plugin: String,
        section: String,
        entries: Vec<SidebarEntry>,
    },
    /// A request of filemar's to `plugin` waits longer than the user should wonder about (made by filemar, not
    /// sent by the host): the status bars say so until it is over.
    Waiting {
        /// filemar's number of the wait.
        id: u64,
        plugin: String,
        state: WaitState,
    },
    /// The children of the plugin's node `node` as the navigation pane shows them below it (made by filemar from
    /// the plugin's answer, not sent by the host).
    NodeChildren {
        plugin: String,
        node: String,
        entries: Vec<SidebarEntry>,
    },
    /// Entries of the plugin's level `path` changed (API 0.9).
    NodesChanged {
        plugin: String,
        path: String,
        added: NodeList,
        changed: NodeList,
        removed: Vec<String>,
    },
    /// The description of the plugin's level `path` changed (API 0.9).
    DescriptionChanged {
        plugin: String,
        path: String,
        description: Description,
    },
    /// Answer to [`PluginHost::invoke`] and [`PluginHost::send_event`]; on failure the plugin logged why.
    CallDone {
        call: CallId,
        ok: bool,
    },
    /// The plugin asks something; answer with [`PluginHost::reply`] – always: it waits for the answer.
    Query {
        plugin: String,
        query: QueryId,
        request: Query,
    },
    /// The plugin no longer waits for the reply to `query` (the job it asked for was cancelled).
    QueryDropped {
        query: QueryId,
    },
    /// `plugin` (`None`: the shared host process as a whole; a process of a plugin's own is that plugin) left
    /// several heartbeat requests in a row unanswered: the user
    /// decides with [`PluginHost::keep_waiting`] or [`PluginHost::give_up`]. Provider calls waiting for it ended
    /// without an answer, and new ones do until it responds.
    NotResponding {
        plugin: Option<String>,
    },
    /// It answers again: the question to the user is void.
    Responding {
        plugin: Option<String>,
    },
    /// The plugin asks filemar to do something.
    Action {
        plugin: String,
        action: Action,
    },
    /// A host process died: every contribution of its `plugins` is gone. The ones that are not disabled load again
    /// in a new process (`Loaded` with their contributions follows). Plugins in other host processes run on.
    HostLost {
        cause: LossCause,
        plugins: Vec<String>,
    },
    /// The plugin crashed the host, or the user gave up on it, and it stays off until it is in [`PluginHost::set_plugins`] again; filemar
    /// should record this (Settings → Plugins) and tell the user.
    Disabled {
        plugin: String,
        cause: LossCause,
    },
    /// A host process cannot run (cannot start, another build, keeps crashing): its `plugins` are off and their
    /// contributions gone until the next [`PluginHost::set_plugins`].
    Stopped {
        reason: String,
        plugins: Vec<String>,
    },
    /// Answer to a [`PluginHost::set_plugins`] that left no host process running (an empty list, or the host cannot
    /// start): the plugins' files are no longer in use and may be replaced or deleted.
    Idle,
}

/// filemar's handle to the plugin host. Dropping it shuts the host down in the background.
pub struct PluginHost {
    inbox: Sender<Input>,
    next_call: Arc<AtomicU64>,
}

/// Answers plugins' queries from any thread; see [`PluginHost::replier`].
#[derive(Clone)]
pub struct Replier(Sender<Input>);

impl Replier {
    pub fn reply(&self, query: QueryId, reply: Reply) {
        let _ = self.0.send(Input::Reply(query, reply));
    }
}

/// Asks plugins' providers from any thread (icon, thumbnail and preview workers); see [`PluginHost::providers`].
#[derive(Clone)]
pub struct ProviderClient {
    inbox: Sender<Input>,
    next_call: Arc<AtomicU64>,
}

impl ProviderClient {
    /// Asks `plugin`'s provider and waits for the answer; `None` when the plugin is not running, hands over
    /// nothing, fails or does not respond (it stopped answering the heartbeat, or stops while this waits).
    pub fn provide(&self, plugin: &str, request: ProvideRequest) -> Option<Provided> {
        let call = self.next_call.fetch_add(1, Ordering::Relaxed);
        let (reply, answer) = sync_channel(1);
        let input = Input::Provide { call, plugin: plugin.to_owned(), request, reply };
        self.inbox.send(input).ok()?;
        answer.recv().ok().flatten()
    }

    /// Starts a job (API 0.9): asks `plugin` about its virtual file system without waiting. The answer and, after
    /// [`Provided::Pending`], the later answers and the progress arrive on the returned channel (its end without a
    /// last answer: the plugin stopped). The call's number is the job.
    pub fn job(&self, plugin: &str, ask: Ask) -> (CallId, Receiver<JobMsg>) {
        let call = self.next_call.fetch_add(1, Ordering::Relaxed);
        let (reply, rx) = channel();
        let _ = self.inbox.send(Input::Job { call, plugin: plugin.to_owned(), request: Request::Ask(ask), reply });
        (call, rx)
    }

    /// Starts a job that asks `plugin` about a file (API 0.9), as [`ProviderClient::job`]. A plugin that does not
    /// respond (it stopped answering the heartbeat) is not asked: the job ends without an answer.
    pub fn file_job(&self, plugin: &str, ask: FileAsk) -> (CallId, Receiver<JobMsg>) {
        let call = self.next_call.fetch_add(1, Ordering::Relaxed);
        let (reply, rx) = channel();
        let request = Request::AskFile(ask);
        let _ = self.inbox.send(Input::Job { call, plugin: plugin.to_owned(), request, reply });
        (call, rx)
    }

    /// Tells the plugin of the pending job `call` that filemar no longer waits for it (`EVENT_JOB_CANCELLED`; later
    /// answers are dropped), or that the user paused / resumed it.
    pub fn control_job(&self, call: CallId, control: JobControl) {
        let _ = self.inbox.send(Input::JobControl { call, control });
    }

    /// Hands `plugin` an event from any thread (nobody waits for its answer).
    pub fn notify(&self, plugin: &str, event: Event) {
        let call = self.next_call.fetch_add(1, Ordering::Relaxed);
        let _ = self.inbox.send(Input::Call { call, plugin: plugin.to_owned(), request: Request::Event(event) });
    }
}

impl PluginHost {
    /// Starts the supervisor thread; the host process starts with the first non-empty [`PluginHost::set_plugins`].
    pub fn start(config: HostConfig, on_event: impl FnMut(HostEvent) + Send + 'static) -> std::io::Result<PluginHost> {
        let (inbox, rx) = channel();
        let supervisor = Supervisor::new(config, inbox.clone(), on_event);
        std::thread::Builder::new().name("plugin supervisor".into()).spawn(move || supervisor.run(&rx))?;
        Ok(PluginHost { inbox, next_call: Arc::new(AtomicU64::new(1)) })
    }

    /// A handle for asking the plugins' providers from other threads.
    pub fn providers(&self) -> ProviderClient {
        ProviderClient { inbox: self.inbox.clone(), next_call: self.next_call.clone() }
    }

    /// Answers a [`HostEvent::Query`].
    pub fn reply(&self, query: QueryId, reply: Reply) {
        let _ = self.inbox.send(Input::Reply(query, reply));
    }

    /// The user's answer to [`HostEvent::NotResponding`]: wait on. The question comes again when `plugin`
    /// (`None`: the host) leaves as many requests unanswered once more.
    pub fn keep_waiting(&self, plugin: Option<&str>) {
        let _ = self.inbox.send(Input::Decide { plugin: plugin.map(str::to_owned), wait: true });
    }

    /// The user's answer to [`HostEvent::NotResponding`]: no longer wait. The host process of `plugin` is ended
    /// and started again without it, which is disabled ([`HostEvent::Disabled`], cause [`LossCause::Hang`]); a
    /// process of the plugin's own is not started again. `None`: the shared process is started again with every
    /// plugin.
    pub fn give_up(&self, plugin: Option<&str>) {
        let _ = self.inbox.send(Input::Decide { plugin: plugin.map(str::to_owned), wait: false });
    }

    /// A handle for answering queries from other threads (an answer read by a worker).
    pub fn replier(&self) -> Replier {
        Replier(self.inbox.clone())
    }

    /// Hands every loaded plugin `event` (theme, language, start and exit: the host updates what it keeps and
    /// passes it on to the plugins that subscribed); the answers are [`HostEvent::CallDone`]s nobody waits for.
    pub fn broadcast(&self, event: Event) {
        let _ = self.inbox.send(Input::Broadcast(event));
    }

    /// Ends the host at filemar's exit: the plugins get the events sent before, are shut down, and the host process
    /// ends (killed after a grace period); waits at most `timeout` for it.
    pub fn shutdown(self, timeout: Duration) {
        let (done, gone) = sync_channel(1);
        let _ = self.inbox.send(Input::Quit(Some(done)));
        let _ = gone.recv_timeout(timeout);
    }

    /// filemar's theme changed: the plugins learn it now and get it when they load.
    pub fn set_theme(&self, theme: Theme) {
        let _ = self.inbox.send(Input::Theme(theme));
    }

    /// filemar's language changed (see [`PluginHost::set_theme`]).
    pub fn set_language(&self, language: String) {
        let _ = self.inbox.send(Input::Language(language));
    }

    /// The user changed setting `id` of `plugin`: it gets an event now and the value when it loads again.
    pub fn set_setting(&self, plugin: &str, id: String, value: String) {
        let _ = self.inbox.send(Input::Setting { plugin: plugin.to_owned(), id, value });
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

    /// Hands a loaded plugin an event; [`HostEvent::CallDone`] with the returned id says it was handled.
    pub fn send_event(&self, plugin: &str, event: Event) -> CallId {
        let call = self.next_call.fetch_add(1, Ordering::Relaxed);
        let _ = self.inbox.send(Input::Call { call, plugin: plugin.to_owned(), request: Request::Event(event) });
        call
    }
}

impl Drop for PluginHost {
    fn drop(&mut self) {
        let _ = self.inbox.send(Input::Quit(None));
    }
}
