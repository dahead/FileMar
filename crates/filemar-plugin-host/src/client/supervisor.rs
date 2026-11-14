//! The supervisor thread: keeps the host running with the wanted plugins, asks for its heartbeat (`heartbeat.rs`)
//! and recovers from crashes.

use super::blame::{Blame, RestartBudget};
use super::heartbeat::{Beat, Pings};
use super::jobs::{JobControl, JobMsg, Jobs};
use super::session::Session;
use super::{Event, HostConfig, HostEvent, Invocation, LossCause, PluginSpec};
use crate::protocol::{
    self, Ask, CallId, FileAsk, FromHost, LoadSpec, PluginKey, ProvideRequest, Provided, QueryId, Reply, Theme, ToHost,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender};
use std::time::{Duration, Instant};

/// Restarts allowed within [`RESTART_WINDOW`] before the host stays off.
const MAX_RESTARTS: usize = 3;
const RESTART_WINDOW: Duration = Duration::from_secs(60);
/// How long the host gets to unload its plugins and exit when it is no longer needed.
const CLOSE_GRACE: Duration = Duration::from_secs(3);

/// Messages to the supervisor thread.
pub enum Input {
    SetPlugins(Vec<PluginSpec>),
    /// A command or an event for a plugin.
    Call {
        call: CallId,
        plugin: String,
        request: Request,
    },
    /// A provider call; the answer goes to `reply` (dropped: nothing).
    Provide {
        call: CallId,
        plugin: String,
        request: ProvideRequest,
        reply: SyncSender<Option<Provided>>,
    },
    /// A job: its answers and progress go to `reply`.
    Job {
        call: CallId,
        plugin: String,
        /// [`Request::Ask`] or [`Request::AskFile`].
        request: Request,
        reply: Sender<JobMsg>,
    },
    /// The plugin of the job `call` hears that it is cancelled, paused or resumed.
    JobControl {
        call: CallId,
        control: JobControl,
    },
    /// filemar's answer to a plugin's query.
    Reply(QueryId, Reply),
    /// The user's answer about `plugin` (`None`: the host), which does not respond: wait on, or give up.
    Decide {
        plugin: Option<String>,
        wait: bool,
    },
    /// An event for every loaded plugin.
    Broadcast(Event),
    Theme(Theme),
    Language(String),
    Setting {
        plugin: String,
        id: String,
        value: String,
    },
    /// A message of the host started as the given generation.
    Host(u64, FromHost),
    /// The connection of that generation ended.
    Lost(u64),
    /// Ends the host; the sender (if any) hears when it is gone.
    Quit(Option<SyncSender<()>>),
}

/// What a call asks of a plugin.
pub enum Request {
    Invoke(Invocation),
    Event(Event),
    Provide(ProvideRequest),
    Ask(Ask),
    AskFile(FileAsk),
}

/// Something the host still has to answer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Pending {
    Load(PluginKey),
    Call(CallId),
    Unload(PluginKey),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Loading,
    Ready,
    Unloading,
    /// Did not load; kept so it is not retried before the next `SetPlugins`.
    Failed,
}

pub(super) struct Slot {
    pub(super) id: String,
    state: State,
    pub(super) beat: Beat,
}

/// A running host.
pub(super) struct Live {
    pub(super) session: Session,
    generation: u64,
    greeted: bool,
    /// Until when the host has to say hello.
    pub(super) hello_by: Instant,
    pub(super) plugins: HashMap<PluginKey, Slot>,
    next_key: PluginKey,
    /// What the host owes, with the plugin it concerns.
    pub(super) pending: HashMap<Pending, Option<PluginKey>>,
    /// The heartbeat of the host as a whole.
    pub(super) beat: Beat,
    pub(super) pings: Pings,
}

impl Live {
    pub(super) fn key_of(&self, id: &str) -> Option<PluginKey> {
        self.plugins.iter().find(|(_, slot)| slot.id == id).map(|(&key, _)| key)
    }

    pub(super) fn greeted(&self) -> bool {
        self.greeted
    }

    pub(super) fn id_of(&self, key: PluginKey) -> Option<String> {
        self.plugins.get(&key).map(|slot| slot.id.clone())
    }
}

pub struct Supervisor<F> {
    pub(super) config: HostConfig,
    inbox: Sender<Input>,
    on_event: F,
    wanted: Vec<PluginSpec>,
    disabled: HashSet<String>,
    blame: Blame,
    budget: RestartBudget,
    pub(super) live: Option<Live>,
    generation: u64,
    /// The host stays off until the next `SetPlugins` (see [`HostEvent::Stopped`]).
    halted: bool,
    /// Provider calls waiting for their answer, with their plugins.
    pub(super) waiting: HashMap<CallId, (PluginKey, SyncSender<Option<Provided>>)>,
    jobs: Jobs,
    next_call: CallId,
}

impl<F: FnMut(HostEvent)> Supervisor<F> {
    pub fn new(config: HostConfig, inbox: Sender<Input>, on_event: F) -> Self {
        Supervisor {
            config,
            inbox,
            on_event,
            wanted: Vec::new(),
            disabled: HashSet::new(),
            blame: Blame::default(),
            budget: RestartBudget::new(MAX_RESTARTS, RESTART_WINDOW),
            live: None,
            generation: 0,
            halted: false,
            waiting: HashMap::new(),
            jobs: Jobs::default(),
            // Far from the ids `PluginHost` hands out.
            next_call: 1 << 62,
        }
    }

    pub fn run(mut self, rx: &Receiver<Input>) {
        loop {
            let input = match self.next_wake() {
                Some(wake) => match rx.recv_timeout(wake.saturating_duration_since(Instant::now())) {
                    Ok(input) => input,
                    Err(RecvTimeoutError::Timeout) => {
                        self.tick();
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                },
                None => match rx.recv() {
                    Ok(input) => input,
                    Err(_) => break,
                },
            };
            match input {
                Input::SetPlugins(plugins) => {
                    self.wanted = plugins;
                    self.disabled.clear();
                    self.halted = false;
                    self.budget.reset();
                    if let Some(live) = &mut self.live {
                        live.plugins.retain(|_, slot| slot.state != State::Failed);
                    }
                    self.reconcile();
                    if self.live.is_none() {
                        self.emit(HostEvent::Idle);
                    }
                }
                Input::Call { call, plugin, request } => {
                    self.call(call, &plugin, request);
                }
                Input::Provide { call, plugin, request, reply } => {
                    // A plugin that does not respond holds up no worker: `reply` is dropped, the answer is nothing.
                    let key = self.live.as_ref().and_then(|l| l.key_of(&plugin)).unwrap_or_default();
                    if self.responds(key) && self.call(call, &plugin, Request::Provide(request)) {
                        self.waiting.insert(call, (key, reply));
                    }
                }
                Input::Job { call, plugin, request, reply } => {
                    // The job is known before its request leaves: the plugin may answer during the call.
                    let key = self.live.as_ref().and_then(|l| l.key_of(&plugin)).unwrap_or_default();
                    self.jobs.start(call, key, reply);
                    // A plugin that does not respond holds up no worker that asks about a file: no answer.
                    let silent = matches!(request, Request::AskFile(_)) && !self.responds(key);
                    if silent || !self.call(call, &plugin, request) {
                        self.jobs.refused(call);
                    }
                }
                Input::JobControl { call, control } => {
                    let key = self.jobs.plugin(call, control == JobControl::Cancel);
                    if let Some(plugin) = key.and_then(|key| self.live.as_ref()?.id_of(key)) {
                        let event = match control {
                            JobControl::Cancel => Event::JobCancelled(call),
                            JobControl::Pause => Event::JobPaused(call),
                            JobControl::Resume => Event::JobResumed(call),
                        };
                        let call = self.new_call();
                        self.call(call, &plugin, Request::Event(event));
                    }
                }
                Input::Reply(query, reply) => self.send_all(&[ToHost::Reply { query, reply }]),
                Input::Decide { plugin, wait } => self.decide(plugin.as_deref(), wait),
                Input::Broadcast(event) => self.broadcast(&event),
                Input::Theme(theme) => {
                    self.config.theme = theme;
                    self.broadcast(&Event::Theme(theme));
                }
                Input::Language(language) => {
                    self.config.language.clone_from(&language);
                    self.broadcast(&Event::Language(language));
                }
                Input::Setting { plugin, id, value } => {
                    if let Some(spec) = self.wanted.iter_mut().find(|w| w.id == plugin) {
                        spec.settings.retain(|(i, _)| *i != id);
                        spec.settings.push((id.clone(), value.clone()));
                    }
                    let call = self.new_call();
                    self.call(call, &plugin, Request::Event(Event::Setting { id, value }));
                }
                Input::Quit(done) => {
                    if let Some(live) = self.live.take() {
                        live.session.close(CLOSE_GRACE);
                    }
                    if let Some(done) = done {
                        let _ = done.try_send(());
                    }
                    return;
                }
                Input::Host(generation, message) if self.is_current(generation) => self.on_message(message),
                Input::Lost(generation) if self.is_current(generation) => self.lose(LossCause::Crash, None),
                Input::Host(..) | Input::Lost(_) => {}
            }
        }
        if let Some(live) = self.live.take() {
            live.session.close(CLOSE_GRACE);
        }
    }

    pub(super) fn emit(&mut self, event: HostEvent) {
        (self.on_event)(event);
    }

    fn is_current(&self, generation: u64) -> bool {
        self.live.as_ref().is_some_and(|l| l.generation == generation)
    }

    /// Brings the host in line with the wanted plugins: starts or stops it, loads and unloads.
    fn reconcile(&mut self) {
        let wanted: Vec<PluginSpec> = self.wanted.iter().filter(|p| !self.disabled.contains(&p.id)).cloned().collect();
        if wanted.is_empty() {
            self.close();
            return;
        }
        if self.live.is_none() && (self.halted || !self.start()) {
            return;
        }
        let Some(live) = &mut self.live else { return };
        if !live.greeted {
            return;
        }
        let mut requests = Vec::new();
        for spec in &wanted {
            if live.key_of(&spec.id).is_none() {
                let plugin = live.next_key;
                live.next_key += 1;
                live.plugins.insert(plugin, Slot { id: spec.id.clone(), state: State::Loading, beat: Beat::default() });
                live.pending.insert(Pending::Load(plugin), Some(plugin));
                requests.push(ToHost::Load(LoadSpec {
                    plugin,
                    id: spec.id.clone(),
                    library: spec.library.clone(),
                    storage_dir: spec.storage_dir.clone(),
                    language: self.config.language.clone(),
                    app_version: self.config.app_version.clone(),
                    theme: self.config.theme,
                    settings: spec.settings.clone(),
                    api_minor: spec.api_minor,
                }));
            }
        }
        for (&plugin, slot) in &mut live.plugins {
            if slot.state == State::Ready && !wanted.iter().any(|w| w.id == slot.id) {
                slot.state = State::Unloading;
                live.pending.insert(Pending::Unload(plugin), Some(plugin));
                requests.push(ToHost::Unload { plugin });
            }
        }
        self.send_all(&requests);
    }

    fn start(&mut self) -> bool {
        self.generation += 1;
        let connect = self.config.connect;
        match Session::start(&self.config.host_exe, self.generation, connect, self.inbox.clone()) {
            Ok(session) => {
                self.live = Some(Live {
                    session,
                    generation: self.generation,
                    greeted: false,
                    hello_by: Instant::now() + connect,
                    plugins: HashMap::new(),
                    next_key: 1,
                    pending: HashMap::new(),
                    beat: Beat::default(),
                    pings: Pings::default(),
                });
                true
            }
            Err(e) => {
                self.halted = true;
                self.emit(HostEvent::Stopped { reason: format!("cannot start the plugin host: {e}") });
                false
            }
        }
    }

    /// Ends the host gracefully (no plugin wanted any more).
    fn close(&mut self) {
        let Some(live) = self.live.take() else { return };
        let loaded: Vec<String> =
            live.plugins.values().filter(|s| s.state != State::Failed).map(|s| s.id.clone()).collect();
        live.session.close(CLOSE_GRACE);
        for plugin in loaded {
            self.emit(HostEvent::Unloaded { plugin });
        }
    }

    pub(super) fn send_all(&mut self, requests: &[ToHost]) {
        let Some(live) = &mut self.live else { return };
        if requests.iter().any(|r| live.session.send(r).is_err()) {
            self.lose(LossCause::Crash, None);
        }
    }

    /// Sends a call to a ready plugin; false (and, for commands and events, a failed `CallDone`) when it is not.
    fn call(&mut self, call: CallId, id: &str, request: Request) -> bool {
        let target = self.live.as_mut().and_then(|live| {
            let key = live.key_of(id).filter(|key| live.plugins[key].state == State::Ready)?;
            live.pending.insert(Pending::Call(call), Some(key));
            Some(key)
        });
        let Some(plugin) = target else {
            if matches!(request, Request::Invoke(_) | Request::Event(_)) {
                self.emit(HostEvent::CallDone { call, ok: false });
            }
            return false;
        };
        self.send_all(&[match request {
            Request::Invoke(invocation) => ToHost::Invoke { call, plugin, invocation },
            Request::Event(event) => ToHost::Event { call, plugin, event },
            Request::Provide(request) => ToHost::Provide { call, plugin, request },
            Request::Ask(ask) => ToHost::Ask { call, plugin, ask },
            Request::AskFile(ask) => ToHost::AskFile { call, plugin, ask },
        }]);
        true
    }

    fn new_call(&mut self) -> CallId {
        self.next_call += 1;
        self.next_call
    }

    /// Sends `event` to every ready plugin.
    fn broadcast(&mut self, event: &Event) {
        let ready: Vec<String> = self.live.as_ref().map_or_else(Vec::new, |live| {
            live.plugins.values().filter(|s| s.state == State::Ready).map(|s| s.id.clone()).collect()
        });
        for plugin in ready {
            let call = self.new_call();
            self.call(call, &plugin, Request::Event(event.clone()));
        }
    }

    fn on_message(&mut self, message: FromHost) {
        let Some(live) = &mut self.live else { return };
        match message {
            FromHost::Hello { build, token } => {
                if build != protocol::build_id() || token != live.session.token {
                    self.halt(format!("the plugin host is from another filemar build ({build})"));
                    return;
                }
                // The handshake's other half: the connection stands.
                live.greeted = true;
                self.send_all(&[ToHost::Welcome]);
                self.reconcile();
            }
            FromHost::Loaded { plugin, result } => {
                live.pending.remove(&Pending::Load(plugin));
                let Some(slot) = live.plugins.get_mut(&plugin) else { return };
                let id = slot.id.clone();
                match result {
                    Ok(()) => {
                        slot.state = State::Ready;
                        self.emit(HostEvent::Loaded { plugin: id });
                        // It may have been removed from the wanted list while loading.
                        self.reconcile();
                    }
                    Err(reason) => {
                        // The host keeps a thread for it until it is unloaded.
                        slot.state = State::Failed;
                        live.pending.insert(Pending::Unload(plugin), Some(plugin));
                        self.emit(HostEvent::LoadFailed { plugin: id, reason });
                        self.send_all(&[ToHost::Unload { plugin }]);
                    }
                }
            }
            FromHost::Unloaded { plugin } => {
                live.pending.remove(&Pending::Unload(plugin));
                if live.plugins.get(&plugin).is_some_and(|s| s.state != State::Failed) {
                    let id = live.plugins.remove(&plugin).map(|s| s.id).unwrap_or_default();
                    self.jobs.drop_plugin(plugin);
                    self.emit(HostEvent::Unloaded { plugin: id });
                    self.reconcile();
                }
            }
            FromHost::Contribute { plugin, contribution } => {
                if let Some(plugin) = live.id_of(plugin) {
                    self.emit(HostEvent::Contributed { plugin, contribution });
                }
            }
            FromHost::Withdraw { plugin, ids } => {
                if let Some(plugin) = live.id_of(plugin) {
                    self.emit(HostEvent::Withdrawn { plugin, ids });
                }
            }
            FromHost::Log { plugin, level, text } => {
                if let Some(plugin) = live.id_of(plugin) {
                    self.emit(HostEvent::Log { plugin, level, text });
                }
            }
            FromHost::Status { plugin, error, text } => {
                if let Some(plugin) = live.id_of(plugin) {
                    self.emit(HostEvent::Status { plugin, error, text });
                }
            }
            FromHost::Subscribe { plugin, events } => {
                if let Some(plugin) = live.id_of(plugin) {
                    self.emit(HostEvent::Subscribed { plugin, events });
                }
            }
            FromHost::FolderData { plugin, data } => {
                if let Some(plugin) = live.id_of(plugin) {
                    self.emit(HostEvent::FolderData { plugin, data });
                }
            }
            FromHost::FolderPart { plugin, folder, part } => {
                if let Some(plugin) = live.id_of(plugin) {
                    self.emit(HostEvent::FolderPart { plugin, folder, part });
                }
            }
            FromHost::ClearFolder { plugin, folder } => {
                if let Some(plugin) = live.id_of(plugin) {
                    self.emit(HostEvent::FolderCleared { plugin, folder });
                }
            }
            FromHost::SidebarEntries { plugin, section, entries } => {
                if let Some(plugin) = live.id_of(plugin) {
                    self.emit(HostEvent::SidebarEntries { plugin, section, entries });
                }
            }
            FromHost::Done { call, ok } => {
                live.pending.remove(&Pending::Call(call));
                self.emit(HostEvent::CallDone { call, ok });
            }
            FromHost::Provided { call, data } => {
                live.pending.remove(&Pending::Call(call));
                if let Some((_, reply)) = self.waiting.remove(&call) {
                    let _ = reply.try_send(data);
                }
            }
            FromHost::Asked { call, taken } => {
                live.pending.remove(&Pending::Call(call));
                if !taken {
                    self.jobs.refused(call);
                }
            }
            FromHost::JobAnswer { plugin, job, answer, done } => self.jobs.answer(plugin, job, answer, done),
            FromHost::JobProgress { plugin, job, progress } => self.jobs.progress(plugin, job, progress),
            FromHost::DescriptionChanged { plugin, path, description } => {
                if let Some(plugin) = live.id_of(plugin) {
                    self.emit(HostEvent::DescriptionChanged { plugin, path, description });
                }
            }
            FromHost::NodesChanged { plugin, path, added, changed, removed } => {
                if let Some(plugin) = live.id_of(plugin) {
                    self.emit(HostEvent::NodesChanged { plugin, path, added, changed, removed });
                }
            }
            FromHost::Query { query, plugin, request } => match live.id_of(plugin) {
                Some(plugin) => self.emit(HostEvent::Query { plugin, query, request }),
                None => self.send_all(&[ToHost::Reply { query, reply: Reply::FAILED }]),
            },
            FromHost::QueryDropped { query } => self.emit(HostEvent::QueryDropped { query }),
            FromHost::Pong { silent, .. } => self.pong(&silent),
            FromHost::Act { plugin, action } => {
                if let Some(plugin) = live.id_of(plugin) {
                    self.emit(HostEvent::Action { plugin, action });
                }
            }
        }
    }

    /// The host died (`Crash`, suspects: every plugin in a call) or was killed (`Hang`, suspects: `late`).
    pub(super) fn lose(&mut self, cause: LossCause, late: Option<Vec<PluginKey>>) {
        let Some(live) = self.live.take() else { return };
        let mut suspects: Vec<PluginKey> =
            late.unwrap_or_else(|| live.pending.values().filter_map(|&plugin| plugin).collect());
        suspects.sort_unstable();
        suspects.dedup();
        let suspects: Vec<String> = suspects.into_iter().filter_map(|key| live.id_of(key)).collect();
        let calls: Vec<CallId> =
            live.pending.keys().filter_map(|p| if let Pending::Call(c) = p { Some(*c) } else { None }).collect();
        live.session.kill();
        // Provider calls and jobs end with no answer.
        self.waiting.clear();
        self.jobs.clear();
        for call in calls {
            self.emit(HostEvent::CallDone { call, ok: false });
        }
        self.emit(HostEvent::HostLost { cause });
        for plugin in self.blame.judge(cause, &suspects) {
            self.disabled.insert(plugin.clone());
            self.emit(HostEvent::Disabled { plugin, cause });
        }
        if !self.budget.take(Instant::now()) {
            self.halted = true;
            self.emit(HostEvent::Stopped { reason: "the plugin host keeps crashing".into() });
            return;
        }
        self.reconcile();
    }

    /// Kills the host and keeps it off until the next `SetPlugins`.
    fn halt(&mut self, reason: String) {
        if let Some(live) = self.live.take() {
            live.session.kill();
        }
        self.halted = true;
        self.emit(HostEvent::Stopped { reason });
    }
}
