//! The messages of a host process: answers, contributions and what its plugins ask, handed on as
//! [`HostEvent`]s with the plugins' ids.

use super::HostEvent;
use super::hosts::{HostKey, Pending, State};
use super::supervisor::Supervisor;
use crate::protocol::{self, FromHost, Reply, ToHost};

impl<F: FnMut(HostEvent)> Supervisor<F> {
    pub(super) fn on_message(&mut self, host: &HostKey, message: FromHost) {
        let Some(live) = self.live_mut(host) else { return };
        let generation = live.generation;
        match message {
            FromHost::Hello { build, token } => {
                if build != protocol::build_id() || token != live.session.token {
                    self.halt(host, format!("the plugin host is from another filemar build ({build})"));
                    return;
                }
                // The handshake's other half: the connection stands.
                live.greeted = true;
                self.send_to(host, &[ToHost::Welcome]);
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
                        self.send_to(host, &[ToHost::Unload { plugin }]);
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
            // A process answers only the jobs of its own plugins.
            FromHost::JobAnswer { plugin, job, answer, done } => {
                if live.plugins.contains_key(&plugin) {
                    self.jobs.answer(plugin, job, answer, done);
                }
            }
            FromHost::JobProgress { plugin, job, progress } => {
                if live.plugins.contains_key(&plugin) {
                    self.jobs.progress(plugin, job, progress);
                }
            }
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
                Some(plugin) => {
                    let query = Self::query_id(generation, query);
                    self.emit(HostEvent::Query { plugin, query, request });
                }
                None => self.send_to(host, &[ToHost::Reply { query, reply: Reply::FAILED }]),
            },
            FromHost::QueryDropped { query } => {
                self.emit(HostEvent::QueryDropped { query: Self::query_id(generation, query) });
            }
            FromHost::Pong { silent, .. } => self.pong(host, &silent),
            FromHost::Act { plugin, action } => {
                if let Some(plugin) = live.id_of(plugin) {
                    self.emit(HostEvent::Action { plugin, action });
                }
            }
        }
    }
}
