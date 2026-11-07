//! Tabs between filemar processes (single instance off, or a second filemar with its own config): every process
//! is a peer ([`filemar_platform::peers`]) that answers [`PeerRequest`]s about its windows. The other processes'
//! windows show up in "Move to window" menus ([`crate::app::Shared::peers`], refreshed when a window gets the focus),
//! and a tab dragged over one of them shows the gap there and lands in it, like between windows of one process.
//! Where the system carries the drag (Wayland), the window it is dropped on takes the tabs from the source process
//! ([`PeerRequest::TakeDragged`]). Requests go out on one worker thread, so the UI never waits for another process.

use super::{Runner, UserEvent};
use crate::app::TabBundle;
use egui::Pos2;
use filemar_platform::peers::{self, PeerServer};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::time::Duration;
use winit::dpi::PhysicalPosition;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::WindowId;

/// How long a request waits for the UI thread of the asked process.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(3);
/// Tabs dropped on another process stay ready this long for it to take them (Wayland drags).
const HANDOFF_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Serialize, Deserialize)]
pub enum PeerRequest {
    /// The visible windows, most recently focused last.
    Windows,
    /// The asking process started, quit, or opened or closed a window: ask for the windows again.
    Changed,
    /// Dragged tabs (`count`) hover at screen point `at` (physical pixels); `None`: they left.
    Hover { at: Option<(f32, f32)>, count: usize },
    /// Tabs for the window under screen point `at`, or for window `window` (a menu); a new window if there is none.
    Give { bundle: TabBundle, window: Option<String>, at: Option<(f32, f32)> },
    /// The tabs of a drag the system carried out of this process were dropped on the asking one: hand them over.
    TakeDragged,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub enum PeerAnswer {
    #[default]
    Done,
    Windows(Vec<PeerWindow>),
    Taken(Option<TabBundle>),
}

/// A window of another process.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PeerWindow {
    pub pid: u32,
    /// `<pid>/<session id>` of the window (its own process sends the bare session id).
    pub id: String,
    pub title: String,
    /// Client area on screen (physical pixels: x, y, width, height); `None` where the system does not tell.
    pub rect: Option<[i32; 4]>,
}

impl PeerWindow {
    fn contains(&self, p: Pos2) -> bool {
        self.rect.is_some_and(|[x, y, w, h]| {
            p.x >= x as f32 && p.y >= y as f32 && p.x < (x + w) as f32 && p.y < (y + h) as f32
        })
    }
}

/// Results of the worker for the UI thread.
pub enum PeerEvent {
    /// A request from another process; the answer goes back through the sender.
    Request(PeerRequest, SyncSender<PeerAnswer>),
    /// The other processes' windows.
    Windows(Vec<PeerWindow>),
    /// Tabs could not be given to another process: they open here in a new window (nothing is lost).
    Undelivered(TabBundle),
    /// Tabs taken from another process for window `.0` at x `.1` (points).
    Taken(WindowId, f32, TabBundle),
    /// Tabs handed off in a system-carried drag (number `.0`) were not taken in time.
    HandoffExpired(u64),
}

enum Job {
    Refresh,
    /// Tell every peer that this process' windows changed.
    Announce,
    Send {
        pid: u32,
        request: PeerRequest,
    },
    Take {
        pid: u32,
        window: WindowId,
        x: f32,
    },
}

/// This process as a peer: the server for the others' requests and the worker for its own.
pub struct Peers {
    _server: PeerServer,
    jobs: Sender<Job>,
    /// The peer that shows the gap for a tab drag of this process.
    hover: Option<u32>,
    /// Tabs of system-carried drags accepted by another process, until it takes them (numbered for their
    /// timeouts; the newest is taken first).
    handoff: Vec<(u64, TabBundle)>,
    handoffs: u64,
}

impl Peers {
    pub fn start(config_dir: PathBuf, proxy: EventLoopProxy<UserEvent>) -> Option<Peers> {
        let dir = config_dir.join("peers");
        let mut server = PeerServer::start(filemar_core::APP_NAME, &dir)
            .map_err(|e| eprintln!("no tab exchange with other filemar processes: {e}"))
            .ok()?;
        let requests = proxy.clone();
        server.serve(move |message| {
            let answer = match serde_json::from_slice::<PeerRequest>(&message) {
                Ok(request) => {
                    let (tx, rx) = sync_channel(1);
                    let _ = requests.send_event(UserEvent::Peer(PeerEvent::Request(request, tx)));
                    rx.recv_timeout(ANSWER_TIMEOUT).unwrap_or_default()
                }
                Err(_) => PeerAnswer::Done,
            };
            serde_json::to_vec(&answer).unwrap_or_default()
        });
        let (jobs, rx) = channel();
        std::thread::Builder::new().name("peer-requests".into()).spawn(move || work(dir, rx, proxy)).ok()?;
        Some(Peers { _server: server, jobs, hover: None, handoff: Vec::new(), handoffs: 0 })
    }

    pub fn refresh(&self) {
        let _ = self.jobs.send(Job::Refresh);
    }

    /// The other processes learn that this process' windows changed.
    pub fn announce(&self) {
        let _ = self.jobs.send(Job::Announce);
    }

    /// This process quits: its marker goes away and the others learn it (waits briefly for each of them).
    pub fn leave(self, config_dir: &std::path::Path) {
        drop(self._server);
        let message = serde_json::to_vec(&PeerRequest::Changed).unwrap_or_default();
        for pid in peers::peer_ids(&config_dir.join("peers")) {
            let _ = peers::request(filemar_core::APP_NAME, pid, &message);
        }
    }

    fn send(&self, pid: u32, request: PeerRequest) {
        let _ = self.jobs.send(Job::Send { pid, request });
    }
}

fn work(dir: PathBuf, rx: Receiver<Job>, proxy: EventLoopProxy<UserEvent>) {
    let ask = |pid: u32, request: &PeerRequest| -> Option<PeerAnswer> {
        let message = serde_json::to_vec(request).ok()?;
        match peers::request(filemar_core::APP_NAME, pid, &message) {
            Ok(answer) => serde_json::from_slice(&answer).ok(),
            Err(_) => {
                peers::forget(&dir, pid);
                None
            }
        }
    };
    let event = |e: PeerEvent| {
        let _ = proxy.send_event(UserEvent::Peer(e));
    };
    while let Ok(first) = rx.recv() {
        let mut jobs: Vec<Job> = std::iter::once(first).chain(rx.try_iter()).collect();
        // A hover is outdated by any later hover.
        let last_hover = jobs.iter().rposition(|j| matches!(j, Job::Send { request: PeerRequest::Hover { .. }, .. }));
        let mut index = 0;
        jobs.retain(|j| {
            index += 1;
            !matches!(j, Job::Send { request: PeerRequest::Hover { .. }, .. }) || Some(index - 1) == last_hover
        });
        for job in jobs {
            match job {
                Job::Refresh => {
                    let mut all = Vec::new();
                    for pid in peers::peer_ids(&dir) {
                        if let Some(PeerAnswer::Windows(windows)) = ask(pid, &PeerRequest::Windows) {
                            // Two processes may show windows of the same saved session: the process id keeps ids apart.
                            all.extend(windows.into_iter().map(|w| PeerWindow {
                                pid,
                                id: format!("{pid}/{}", w.id),
                                ..w
                            }));
                        }
                    }
                    event(PeerEvent::Windows(all));
                }
                Job::Announce => {
                    for pid in peers::peer_ids(&dir) {
                        ask(pid, &PeerRequest::Changed);
                    }
                }
                Job::Send { pid, request: PeerRequest::Give { bundle, window, at } } => {
                    let request = PeerRequest::Give { bundle, window, at };
                    if ask(pid, &request).is_none()
                        && let PeerRequest::Give { bundle, .. } = request
                    {
                        event(PeerEvent::Undelivered(bundle));
                    }
                }
                Job::Send { pid, request } => {
                    ask(pid, &request);
                }
                Job::Take { pid, window, x } => {
                    if let Some(PeerAnswer::Taken(Some(bundle))) = ask(pid, &PeerRequest::TakeDragged) {
                        event(PeerEvent::Taken(window, x, bundle));
                    }
                }
            }
        }
    }
}

impl Runner {
    pub(super) fn on_peer(&mut self, event_loop: &ActiveEventLoop, event: PeerEvent) {
        match event {
            PeerEvent::Request(request, reply) => {
                let answer = self.answer_peer(event_loop, request);
                let _ = reply.send(answer);
            }
            PeerEvent::Windows(windows) => {
                if self.shared.peers != windows {
                    self.shared.peers = windows;
                    self.redraw_all();
                }
            }
            PeerEvent::Undelivered(bundle) => self.open_tabs_window(event_loop, bundle, None, None),
            PeerEvent::Taken(window, x, bundle) => {
                if self.windows.contains_key(&window) {
                    self.give_tabs(window, bundle, x);
                } else {
                    self.open_tabs_window(event_loop, bundle, None, None);
                }
            }
            PeerEvent::HandoffExpired(n) => {
                let Some(peers) = self.peers.as_mut() else { return };
                if let Some(i) = peers.handoff.iter().position(|(k, _)| *k == n) {
                    let (_, bundle) = peers.handoff.remove(i);
                    self.open_tabs_window(event_loop, bundle, None, None);
                }
            }
        }
    }

    fn answer_peer(&mut self, event_loop: &ActiveEventLoop, request: PeerRequest) -> PeerAnswer {
        match request {
            PeerRequest::Windows => PeerAnswer::Windows(self.own_peer_windows()),
            PeerRequest::Changed => {
                if let Some(peers) = &self.peers {
                    peers.refresh();
                }
                PeerAnswer::Done
            }
            PeerRequest::Hover { at, count } => {
                let target = at.and_then(|(x, y)| self.window_at(Pos2::new(x, y), None));
                self.set_tab_hover(target.map(|(id, x)| (id, x, count)));
                PeerAnswer::Done
            }
            PeerRequest::Give { bundle, window, at } => {
                self.set_tab_hover(None);
                let under = at.and_then(|(x, y)| self.window_at(Pos2::new(x, y), None));
                let named = window.and_then(|w| self.window_by_session(w.split_once('/').map_or(&w, |(_, id)| id)));
                match (under, named) {
                    (Some((id, x)), _) => self.give_tabs(id, bundle, x),
                    (None, Some(id)) => {
                        if let Some(state) = self.windows.get_mut(&id) {
                            state.app.receive_tabs(bundle, None);
                        }
                        self.show_window(id);
                        self.shared.session_dirty = true;
                    }
                    (None, None) => {
                        let at = at.map(|(x, y)| PhysicalPosition::new(x as i32 - 80, y as i32 - 16));
                        self.open_tabs_window(event_loop, bundle, None, at);
                    }
                }
                PeerAnswer::Done
            }
            PeerRequest::TakeDragged => {
                PeerAnswer::Taken(self.peers.as_mut().and_then(|p| p.handoff.pop()).map(|(_, bundle)| bundle))
            }
        }
    }

    /// This process' visible windows for another process, most recently focused last.
    fn own_peer_windows(&self) -> Vec<PeerWindow> {
        let pid = std::process::id();
        let windows = self.order.iter().filter_map(|id| self.windows.get(id)).filter(|s| s.visible);
        windows
            .map(|state| {
                let rect = state.window.inner_position().ok().map(|p| {
                    let size = state.window.inner_size();
                    [p.x, p.y, size.width as i32, size.height as i32]
                });
                let title = state.app.window_title();
                PeerWindow { pid, id: state.app.id.clone(), title, rect }
            })
            .collect()
    }

    /// The other processes' window under screen point `p` (the most recently focused one first).
    pub(super) fn peer_at(&self, p: Pos2) -> Option<u32> {
        self.shared.peers.iter().rev().find(|w| w.contains(p)).map(|w| w.pid)
    }

    /// A tab drag of window `source` hovers at screen point `screen` outside this process' windows: the window of
    /// another process under it shows the gap (the previous one hides it).
    pub(super) fn hover_peer(&mut self, screen: Option<Pos2>, count: usize) {
        let target = screen.and_then(|p| self.peer_at(p));
        let Some(peers) = &mut self.peers else { return };
        if let Some(old) = peers.hover.filter(|old| Some(*old) != target) {
            peers.send(old, PeerRequest::Hover { at: None, count });
        }
        peers.hover = target;
        if let (Some(pid), Some(p)) = (target, screen) {
            peers.send(pid, PeerRequest::Hover { at: Some((p.x, p.y)), count });
        }
    }

    /// Tabs dropped at screen point `p`: given to the other process' window there. Returns them when there is none.
    pub(super) fn drop_on_peer(&mut self, p: Option<Pos2>, bundle: TabBundle) -> Option<TabBundle> {
        let Some((pid, p)) = p.and_then(|p| Some((self.peer_at(p)?, p))) else { return Some(bundle) };
        let peers = self.peers.as_mut()?;
        peers.hover = None;
        peers.send(pid, PeerRequest::Give { bundle, window: None, at: Some((p.x, p.y)) });
        None
    }

    /// Tabs for window `window` of another process (a "Move to window" menu). Returns them when no process has it.
    pub(super) fn give_to_peer(&mut self, window: &str, bundle: TabBundle) -> Option<TabBundle> {
        let Some(pid) = self.shared.peers.iter().find(|w| w.id == window).map(|w| w.pid) else { return Some(bundle) };
        let peers = self.peers.as_ref()?;
        peers.send(pid, PeerRequest::Give { bundle, window: Some(window.to_owned()), at: None });
        None
    }

    /// Tabs a system-carried drag brought from process `pid` were dropped on `window` at x `x`: take them.
    pub(super) fn take_from_peer(&mut self, pid: u32, window: WindowId, x: f32) {
        if let Some(peers) = &self.peers {
            let _ = peers.jobs.send(Job::Take { pid, window, x });
        }
    }

    /// Another process accepted this process' system-carried tab drag: keep the tabs ready for it.
    pub(super) fn hand_off(&mut self, bundle: TabBundle) {
        let Some(peers) = &mut self.peers else { return };
        peers.handoffs += 1;
        let n = peers.handoffs;
        peers.handoff.push((n, bundle));
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("handoff".into()).spawn(move || {
            std::thread::sleep(HANDOFF_TIMEOUT);
            let _ = proxy.send_event(UserEvent::Peer(PeerEvent::HandoffExpired(n)));
        });
    }
}
