//! The host processes of the supervisor: one shared by every plugin that asks for nothing else, and one for each
//! plugin whose manifest says `process = "own"`. Each process has a run of its own (session, heartbeat, the calls
//! it owes), a restart budget of its own and stays off on its own: a crash or a hang ends only its plugins.

use super::blame::RestartBudget;
use super::heartbeat::{Beat, Pings};
use super::session::Session;
use super::supervisor::Supervisor;
use super::{HostEvent, LossCause, PluginSpec};
use crate::manifest::Process;
use crate::protocol::{CallId, LoadSpec, PluginKey, ToHost};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Restarts of one process allowed within [`RESTART_WINDOW`] before it stays off.
const MAX_RESTARTS: usize = 3;
const RESTART_WINDOW: Duration = Duration::from_secs(60);
/// How long a host process gets to unload its plugins and exit when it is no longer needed.
pub(super) const CLOSE_GRACE: Duration = Duration::from_secs(3);

/// Which host process: the shared one or the one of a plugin (its id).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum HostKey {
    Shared,
    Own(String),
}

impl HostKey {
    pub(super) fn of(spec: &PluginSpec) -> HostKey {
        match spec.process {
            Process::Shared => HostKey::Shared,
            Process::Own => HostKey::Own(spec.id.clone()),
        }
    }

    /// Who the user hears about when the process as a whole does not respond: `None` for the shared one, the
    /// plugin for a process of its own.
    pub(super) fn speaker(&self) -> Option<String> {
        match self {
            HostKey::Shared => None,
            HostKey::Own(id) => Some(id.clone()),
        }
    }
}

/// Something a host process still has to answer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Pending {
    Load(PluginKey),
    Call(CallId),
    Unload(PluginKey),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum State {
    Loading,
    Ready,
    Unloading,
    /// Did not load; kept so it is not retried before the next `SetPlugins`.
    Failed,
}

pub(super) struct Slot {
    pub(super) id: String,
    pub(super) state: State,
    pub(super) beat: Beat,
}

/// A running host process.
pub(super) struct Live {
    pub(super) session: Session,
    pub(super) generation: u64,
    pub(super) greeted: bool,
    /// Until when the process has to say hello.
    pub(super) hello_by: Instant,
    pub(super) plugins: HashMap<PluginKey, Slot>,
    /// What the process owes, with the plugin it concerns.
    pub(super) pending: HashMap<Pending, Option<PluginKey>>,
    /// The heartbeat of the process as a whole.
    pub(super) beat: Beat,
    pub(super) pings: Pings,
}

impl Live {
    pub(super) fn id_of(&self, key: PluginKey) -> Option<String> {
        self.plugins.get(&key).map(|slot| slot.id.clone())
    }
}

/// One host process, running or not.
pub(super) struct Host {
    pub(super) live: Option<Live>,
    /// It stays off until the next `SetPlugins` (see [`HostEvent::Stopped`]).
    pub(super) halted: bool,
    pub(super) budget: RestartBudget,
}

impl Host {
    fn new() -> Host {
        Host { live: None, halted: false, budget: RestartBudget::new(MAX_RESTARTS, RESTART_WINDOW) }
    }
}

impl<F: FnMut(HostEvent)> Supervisor<F> {
    /// The running process of `key`.
    pub(super) fn live_mut(&mut self, key: &HostKey) -> Option<&mut Live> {
        self.hosts.get_mut(key)?.live.as_mut()
    }

    /// The running processes.
    pub(super) fn lives(&self) -> impl Iterator<Item = (&HostKey, &Live)> {
        self.hosts.iter().filter_map(|(key, host)| Some((key, host.live.as_ref()?)))
    }

    /// The process that runs as `generation`.
    pub(super) fn host_of_generation(&self, generation: u64) -> Option<HostKey> {
        self.lives().find(|(_, live)| live.generation == generation).map(|(key, _)| key.clone())
    }

    /// The plugin `id` in any running process, with that process.
    pub(super) fn find(&self, id: &str) -> Option<(HostKey, PluginKey)> {
        self.lives().find_map(|(host, live)| {
            live.plugins.iter().find(|(_, slot)| slot.id == id).map(|(&key, _)| (host.clone(), key))
        })
    }

    pub(super) fn key_of(&self, id: &str) -> Option<PluginKey> {
        self.find(id).map(|(_, key)| key)
    }

    pub(super) fn id_of(&self, key: PluginKey) -> Option<String> {
        self.lives().find_map(|(_, live)| live.id_of(key))
    }

    /// The wanted plugins (not disabled) that run in `host`.
    fn members(&self, host: &HostKey) -> Vec<String> {
        self.wanted
            .iter()
            .filter(|spec| !self.disabled.contains(&spec.id) && HostKey::of(spec) == *host)
            .map(|spec| spec.id.clone())
            .collect()
    }

    /// Brings the processes in line with the wanted plugins: starts or ends them, loads and unloads.
    pub(super) fn reconcile(&mut self) {
        let mut groups: Vec<(HostKey, Vec<PluginSpec>)> = Vec::new();
        for spec in self.wanted.iter().filter(|spec| !self.disabled.contains(&spec.id)) {
            let host = HostKey::of(spec);
            match groups.iter_mut().find(|(key, _)| *key == host) {
                Some((_, specs)) => specs.push(spec.clone()),
                None => groups.push((host, vec![spec.clone()])),
            }
        }
        let unwanted: Vec<HostKey> =
            self.hosts.keys().filter(|key| !groups.iter().any(|(group, _)| group == *key)).cloned().collect();
        for host in unwanted {
            self.close(&host);
            self.hosts.remove(&host);
        }
        for (host, specs) in groups {
            self.reconcile_host(&host, &specs);
        }
    }

    fn reconcile_host(&mut self, host: &HostKey, specs: &[PluginSpec]) {
        let entry = self.hosts.entry(host.clone()).or_insert_with(Host::new);
        if entry.live.is_none() && (entry.halted || !self.start(host)) {
            return;
        }
        // A plugin still in another process (unloading after its manifest changed) loads once it is gone there.
        let to_load: Vec<&PluginSpec> = specs.iter().filter(|spec| self.key_of(&spec.id).is_none()).collect();
        let mut next_key = self.next_key;
        let Some(live) = self.hosts.get_mut(host).and_then(|h| h.live.as_mut()) else { return };
        if !live.greeted {
            return;
        }
        let mut requests = Vec::new();
        for spec in to_load {
            let plugin = next_key;
            next_key += 1;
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
        for (&plugin, slot) in &mut live.plugins {
            if slot.state == State::Ready && !specs.iter().any(|spec| spec.id == slot.id) {
                slot.state = State::Unloading;
                live.pending.insert(Pending::Unload(plugin), Some(plugin));
                requests.push(ToHost::Unload { plugin });
            }
        }
        self.next_key = next_key;
        self.send_to(host, &requests);
    }

    fn start(&mut self, host: &HostKey) -> bool {
        self.generation += 1;
        let connect = self.config.connect;
        match Session::start(&self.config.host_exe, self.generation, connect, self.inbox.clone()) {
            Ok(session) => {
                let live = Live {
                    session,
                    generation: self.generation,
                    greeted: false,
                    hello_by: Instant::now() + connect,
                    plugins: HashMap::new(),
                    pending: HashMap::new(),
                    beat: Beat::default(),
                    pings: Pings::default(),
                };
                if let Some(entry) = self.hosts.get_mut(host) {
                    entry.live = Some(live);
                }
                true
            }
            Err(e) => {
                self.halt(host, format!("cannot start the plugin host: {e}"));
                false
            }
        }
    }

    /// Ends the process of `host` gracefully (none of its plugins is wanted any more).
    pub(super) fn close(&mut self, host: &HostKey) {
        let Some(live) = self.hosts.get_mut(host).and_then(|h| h.live.take()) else { return };
        let loaded: Vec<String> =
            live.plugins.values().filter(|s| s.state != State::Failed).map(|s| s.id.clone()).collect();
        live.session.close(CLOSE_GRACE);
        for plugin in loaded {
            self.emit(HostEvent::Unloaded { plugin });
        }
    }

    /// Ends every process at filemar's exit.
    pub(super) fn close_all(&mut self) {
        for host in self.hosts.values_mut() {
            if let Some(live) = host.live.take() {
                live.session.close(CLOSE_GRACE);
            }
        }
    }

    /// Sends to the process of `host`; a failed send loses it.
    pub(super) fn send_to(&mut self, host: &HostKey, requests: &[ToHost]) {
        let Some(live) = self.live_mut(host) else { return };
        if requests.iter().any(|r| live.session.send(r).is_err()) {
            self.lose(host, LossCause::Crash, None);
        }
    }

    /// The process of `host` died (`Crash`, suspects: every plugin in a call; in a process of a plugin's own that
    /// plugin, in a call or not) or was killed (`Hang`, suspects: `late`).
    pub(super) fn lose(&mut self, host: &HostKey, cause: LossCause, late: Option<Vec<PluginKey>>) {
        let Some(live) = self.hosts.get_mut(host).and_then(|h| h.live.take()) else { return };
        let mut suspects: Vec<PluginKey> = late.unwrap_or_else(|| match host {
            HostKey::Own(_) => live.plugins.keys().copied().collect(),
            HostKey::Shared => live.pending.values().filter_map(|&plugin| plugin).collect(),
        });
        suspects.sort_unstable();
        suspects.dedup();
        let suspects: Vec<String> = suspects.into_iter().filter_map(|key| live.id_of(key)).collect();
        let calls: Vec<CallId> =
            live.pending.keys().filter_map(|p| if let Pending::Call(c) = p { Some(*c) } else { None }).collect();
        let keys: Vec<PluginKey> = live.plugins.keys().copied().collect();
        let plugins: Vec<String> =
            live.plugins.values().filter(|s| s.state != State::Failed).map(|s| s.id.clone()).collect();
        // The user's question about the shared process is void (those about plugins go with their contributions).
        let asked = *host == HostKey::Shared && live.beat.asked();
        live.session.kill();
        // Provider calls and jobs of its plugins end with no answer.
        self.waiting.retain(|_, (plugin, _)| !keys.contains(plugin));
        for key in keys {
            self.jobs.drop_plugin(key);
        }
        for call in calls {
            self.emit(HostEvent::CallDone { call, ok: false });
        }
        if asked {
            self.emit(HostEvent::Responding { plugin: None });
        }
        self.emit(HostEvent::HostLost { cause, plugins });
        for plugin in self.blame.judge(cause, &suspects) {
            self.disabled.insert(plugin.clone());
            self.emit(HostEvent::Disabled { plugin, cause });
        }
        let now = Instant::now();
        let restart = self.hosts.get_mut(host).is_some_and(|h| h.budget.take(now));
        if !restart && !self.members(host).is_empty() {
            self.halt(host, "the plugin host keeps crashing".into());
            return;
        }
        self.reconcile();
    }

    /// Kills the process of `host` and keeps it off until the next `SetPlugins`.
    pub(super) fn halt(&mut self, host: &HostKey, reason: String) {
        let plugins = self.members(host);
        let Some(entry) = self.hosts.get_mut(host) else { return };
        if let Some(live) = entry.live.take() {
            live.session.kill();
        }
        entry.halted = true;
        self.emit(HostEvent::Stopped { reason, plugins });
    }
}
