//! The supervisor thread: keeps the host processes (`hosts.rs`) running with the wanted plugins, asks for their
//! heartbeat (`heartbeat.rs`), routes their messages (`messages.rs`) and recovers from crashes.

use super::blame::Blame;
use super::hosts::{Host, HostKey, Pending, State};
use super::jobs::{JobControl, JobMsg, Jobs};
use super::{Event, HostConfig, HostEvent, Invocation, LossCause, PluginSpec};
use crate::protocol::{
    Ask, CallId, FileAsk, FromHost, PluginKey, ProvideRequest, Provided, QueryId, Reply, Theme, ToHost,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender};
use std::time::Instant;

/// The bits of a query number filemar sees that are the host process's own number; the bits above are the
/// generation of the process (query numbers are unique in one run of one process only).
const QUERY_BITS: u32 = 40;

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
    /// A message of the host process started as the given generation.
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

pub struct Supervisor<F> {
    pub(super) config: HostConfig,
    pub(super) inbox: Sender<Input>,
    on_event: F,
    pub(super) wanted: Vec<PluginSpec>,
    pub(super) disabled: HashSet<String>,
    pub(super) blame: Blame,
    /// The host processes that are wanted, running or not.
    pub(super) hosts: HashMap<HostKey, Host>,
    /// Of the last process started.
    pub(super) generation: u64,
    /// The next plugin's number, unique across the processes.
    pub(super) next_key: PluginKey,
    /// Provider calls waiting for their answer, with their plugins.
    pub(super) waiting: HashMap<CallId, (PluginKey, SyncSender<Option<Provided>>)>,
    pub(super) jobs: Jobs,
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
            hosts: HashMap::new(),
            generation: 0,
            next_key: 1,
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
                    for host in self.hosts.values_mut() {
                        host.halted = false;
                        host.budget.reset();
                        if let Some(live) = &mut host.live {
                            live.plugins.retain(|_, slot| slot.state != State::Failed);
                        }
                    }
                    self.reconcile();
                    if self.lives().next().is_none() {
                        self.emit(HostEvent::Idle);
                    }
                }
                Input::Call { call, plugin, request } => {
                    self.call(call, &plugin, request);
                }
                Input::Provide { call, plugin, request, reply } => {
                    // A plugin that does not respond holds up no worker: `reply` is dropped, the answer is nothing.
                    let key = self.key_of(&plugin).unwrap_or_default();
                    if self.responds(key) && self.call(call, &plugin, Request::Provide(request)) {
                        self.waiting.insert(call, (key, reply));
                    }
                }
                Input::Job { call, plugin, request, reply } => {
                    // The job is known before its request leaves: the plugin may answer during the call.
                    let key = self.key_of(&plugin).unwrap_or_default();
                    self.jobs.start(call, key, reply);
                    // A plugin that does not respond holds up no worker that asks about a file: no answer.
                    let silent = matches!(request, Request::AskFile(_)) && !self.responds(key);
                    if silent || !self.call(call, &plugin, request) {
                        self.jobs.refused(call);
                    }
                }
                Input::JobControl { call, control } => {
                    let key = self.jobs.plugin(call, control == JobControl::Cancel);
                    if let Some(plugin) = key.and_then(|key| self.id_of(key)) {
                        let event = match control {
                            JobControl::Cancel => Event::JobCancelled(call),
                            JobControl::Pause => Event::JobPaused(call),
                            JobControl::Resume => Event::JobResumed(call),
                        };
                        let call = self.new_call();
                        self.call(call, &plugin, Request::Event(event));
                    }
                }
                Input::Reply(query, reply) => self.reply(query, reply),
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
                    self.close_all();
                    if let Some(done) = done {
                        let _ = done.try_send(());
                    }
                    return;
                }
                Input::Host(generation, message) => {
                    if let Some(host) = self.host_of_generation(generation) {
                        self.on_message(&host, message);
                    }
                }
                Input::Lost(generation) => {
                    if let Some(host) = self.host_of_generation(generation) {
                        self.lose(&host, LossCause::Crash, None);
                    }
                }
            }
        }
        self.close_all();
    }

    pub(super) fn emit(&mut self, event: HostEvent) {
        (self.on_event)(event);
    }

    /// filemar's answer to the query `query` (its process's generation in the high bits).
    fn reply(&mut self, query: QueryId, reply: Reply) {
        if let Some(host) = self.host_of_generation(query >> QUERY_BITS) {
            let query = query & ((1 << QUERY_BITS) - 1);
            self.send_to(&host, &[ToHost::Reply { query, reply }]);
        }
    }

    /// The number filemar sees for the query `query` of the process that runs as `generation`.
    pub(super) fn query_id(generation: u64, query: QueryId) -> QueryId {
        (generation << QUERY_BITS) | (query & ((1 << QUERY_BITS) - 1))
    }

    /// Sends a call to a ready plugin; false (and, for commands and events, a failed `CallDone`) when it is not or
    /// the send failed.
    fn call(&mut self, call: CallId, id: &str, request: Request) -> bool {
        let target = self.find(id).and_then(|(host, key)| {
            let live = self.live_mut(&host)?;
            if live.plugins[&key].state != State::Ready {
                return None;
            }
            live.pending.insert(Pending::Call(call), Some(key));
            Some((host, key))
        });
        let Some((host, plugin)) = target else {
            if matches!(request, Request::Invoke(_) | Request::Event(_)) {
                self.emit(HostEvent::CallDone { call, ok: false });
            }
            return false;
        };
        self.send_to(
            &host,
            &[match request {
                Request::Invoke(invocation) => ToHost::Invoke { call, plugin, invocation },
                Request::Event(event) => ToHost::Event { call, plugin, event },
                Request::Provide(request) => ToHost::Provide { call, plugin, request },
                Request::Ask(ask) => ToHost::Ask { call, plugin, ask },
                Request::AskFile(ask) => ToHost::AskFile { call, plugin, ask },
            }],
        );
        // A failed send lost the process with the call: nothing will answer it.
        self.key_of(id) == Some(plugin)
    }

    fn new_call(&mut self) -> CallId {
        self.next_call += 1;
        self.next_call
    }

    /// Sends `event` to every ready plugin.
    fn broadcast(&mut self, event: &Event) {
        let ready: Vec<String> = self
            .lives()
            .flat_map(|(_, live)| live.plugins.values().filter(|s| s.state == State::Ready).map(|s| s.id.clone()))
            .collect();
        for plugin in ready {
            let call = self.new_call();
            self.call(call, &plugin, Request::Event(event.clone()));
        }
    }
}
