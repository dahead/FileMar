//! Tabs between filemar processes (single instance off, or a second filemar with its own config): every process
//! is a peer ([`filemar_platform::peers`]) that answers [`PeerRequest`]s about its windows. The other processes'
//! windows show up in "Move to window" menus (refreshed when a window gets the focus), and a tab dragged over one
//! of them shows the gap there and lands in it, like between windows of one process. Requests
//! go out on one worker thread, so the UI never waits for another process.

use crate::screen::ScreenPoint;
use crate::tabs::TabId;
use crate::window_list::{GroupCmd, PeerWindow, TabBundle};
use crate::window_ref::WindowRef;
use filemar_core::session::WindowId;
use filemar_core::store::ConfigDir;
use filemar_fs::ids::Pid;
use filemar_platform::peers::{self, PeerServer};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::time::Duration;

/// How long a request waits for the UI thread of the asked process.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(3);

/// How long the exit waits for each other process to take the news that this one quits.
const LEAVE_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum PeerRequest {
    /// The visible windows, most recently focused last.
    Windows,
    /// The asking process started, quit, or opened or closed a window: ask for the windows again.
    Changed,
    /// Dragged tabs (`count`) hover at screen point `at`; `None`: they left.
    Hover { at: Option<ScreenPoint>, count: usize },
    /// Tabs for another process' window.
    Give(Gift),
    /// Tabs `ids` of this process' window `window` were dropped on window `to` of process `from` at its x `x` (a
    /// drag the system carried, Wayland): they go there.
    Take { window: WindowId, ids: Vec<TabId>, from: Pid, to: WindowId, x: f32 },
    /// A change of a group of this process' window `window`, from the settings of another process.
    Group { window: WindowId, cmd: GroupCmd },
}

/// Tabs given to another process, and where they go there; sent with the fields `bundle`, `window`, `at` and `x`
/// (of which a target uses `window` and `x`, or `at`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(from = "GiftWire", into = "GiftWire")]
pub(crate) struct Gift {
    pub(crate) bundle: TabBundle,
    pub(crate) target: GiveTarget,
}

/// Where tabs given to another process go.
#[derive(Clone, Debug)]
pub(crate) enum GiveTarget {
    /// To the window under this screen point (dropped there); a new window there if there is none.
    At(ScreenPoint),
    /// To this window (a menu, or a drop at its x `x`; `None`: at the end); a new window if it is gone.
    Window { window: WindowRef, x: Option<f32> },
    /// A new window (a sender naming neither).
    NewWindow,
}

#[derive(Serialize, Deserialize)]
struct GiftWire {
    bundle: TabBundle,
    window: Option<WindowRef>,
    at: Option<ScreenPoint>,
    #[serde(default)]
    x: Option<f32>,
}

impl From<GiftWire> for Gift {
    fn from(wire: GiftWire) -> Self {
        let target = match (wire.at, wire.window) {
            (Some(at), _) => GiveTarget::At(at),
            (None, Some(window)) => GiveTarget::Window { window, x: wire.x },
            (None, None) => GiveTarget::NewWindow,
        };
        Gift { bundle: wire.bundle, target }
    }
}

impl From<Gift> for GiftWire {
    fn from(gift: Gift) -> Self {
        let (window, at, x) = match gift.target {
            GiveTarget::At(at) => (None, Some(at), None),
            GiveTarget::Window { window, x } => (Some(window), None, x),
            GiveTarget::NewWindow => (None, None, None),
        };
        GiftWire { bundle: gift.bundle, window, at, x }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) enum PeerAnswer {
    #[default]
    Done,
    Windows(Vec<PeerWindow>),
}

/// Hands a [`PeerEvent`] to the UI thread; called from the server's and the worker's threads.
pub(crate) type PeerSink = Arc<dyn Fn(PeerEvent) + Send + Sync>;

/// Results of the worker for the UI thread.
pub(crate) enum PeerEvent {
    /// A request from another process; the answer goes back through the sender.
    Request(PeerRequest, SyncSender<PeerAnswer>),
    /// The other processes' windows.
    Windows(Vec<PeerWindow>),
    /// Tabs given to another process arrived there.
    Delivered,
    /// Tabs could not be given to another process: they open here in a new window (nothing is lost).
    Undelivered(TabBundle),
}

enum Job {
    Refresh,
    /// Tell every peer that this process' windows changed.
    Announce,
    Send {
        pid: Pid,
        request: PeerRequest,
    },
}

/// This process as a peer: the server for the others' requests and the worker for its own.
pub(crate) struct Peers {
    _server: PeerServer,
    jobs: Sender<Job>,
    /// The other processes' windows, refreshed when a window gets the focus or a peer announces a change.
    windows: Vec<PeerWindow>,
    /// The peer that shows the gap for a tab drag of this process.
    hover: Option<Pid>,
    /// Tabs given to other processes that have not arrived or come back yet: the process does not quit before.
    giving: usize,
}

impl Peers {
    /// Joins the other filemar processes; `sink` takes what the others ask and what the worker learns.
    pub(crate) fn start(config_dir: &ConfigDir, sink: PeerSink) -> Option<Peers> {
        let dir = config_dir.peers_dir();
        let mut server = PeerServer::start(filemar_core::APP_NAME, &dir)
            .map_err(|e| filemar_ui_base::trace::log(&format!("no tab exchange with other filemar processes: {e}")))
            .ok()?;
        let requests = sink.clone();
        server.serve(move |message| {
            let answer = match serde_json::from_slice::<PeerRequest>(&message) {
                Ok(request) => {
                    let (tx, rx) = sync_channel(1);
                    requests(PeerEvent::Request(request, tx));
                    rx.recv_timeout(ANSWER_TIMEOUT).unwrap_or_default()
                }
                Err(_) => PeerAnswer::Done,
            };
            serde_json::to_vec(&answer).unwrap_or_default()
        });
        let (jobs, rx) = channel();
        filemar_ui_base::worker::service("peer-requests", move || work(dir, rx, sink)).ok()?;
        Some(Peers { _server: server, jobs, windows: Vec::new(), hover: None, giving: 0 })
    }

    /// The other processes' windows as last learned.
    pub(crate) fn windows(&self) -> &[PeerWindow] {
        &self.windows
    }

    /// Keeps the other processes' windows `list`; false when they did not change.
    pub(crate) fn set_windows(&mut self, list: Vec<PeerWindow>) -> bool {
        if self.windows == list {
            return false;
        }
        self.windows = list;
        true
    }

    /// The peer showing the gap for this process' tab drag.
    pub(crate) fn hover(&self) -> Option<Pid> {
        self.hover
    }

    pub(crate) fn set_hover(&mut self, pid: Option<Pid>) {
        self.hover = pid;
    }

    /// Tabs given to other processes are still on their way: the process does not quit yet.
    pub(crate) fn is_giving(&self) -> bool {
        self.giving > 0
    }

    /// Tabs given to another process arrived there or came back.
    pub(crate) fn gave(&mut self) {
        self.giving = self.giving.saturating_sub(1);
    }

    pub(crate) fn refresh(&self) {
        let _ = self.jobs.send(Job::Refresh);
    }

    /// The other processes learn that this process' windows changed.
    pub(crate) fn announce(&self) {
        let _ = self.jobs.send(Job::Announce);
    }

    pub(crate) fn send(&self, pid: Pid, request: PeerRequest) {
        let _ = self.jobs.send(Job::Send { pid, request });
    }

    /// Gives `bundle` to process `pid` for `target`; the worker reports [`PeerEvent::Delivered`] or
    /// [`PeerEvent::Undelivered`].
    pub(crate) fn give(&mut self, pid: Pid, bundle: TabBundle, target: GiveTarget) {
        let request = PeerRequest::Give(Gift { bundle, target });
        if self.jobs.send(Job::Send { pid, request }).is_ok() {
            self.giving += 1;
        }
    }

    /// This process quits: its marker goes away and the others learn it (waits briefly for each of them: this runs
    /// on the UI thread, and a hung peer must not hold up the exit).
    pub(crate) fn leave(self, config_dir: &ConfigDir) {
        drop(self._server);
        let message = serde_json::to_vec(&PeerRequest::Changed).unwrap_or_default();
        for pid in peers::peer_ids(&config_dir.peers_dir()) {
            let _ = peers::request_within(filemar_core::APP_NAME, pid, &message, LEAVE_TIMEOUT);
        }
    }
}

/// The process a job sends a hover to.
fn hover_pid(job: &Job) -> Option<Pid> {
    match job {
        Job::Send { pid, request: PeerRequest::Hover { .. } } => Some(*pid),
        _ => None,
    }
}

/// A hover is outdated by a later hover to the same process only: the process the drag left must still get its
/// `Hover { at: None }`, or its gap stays open.
fn latest_hovers(jobs: Vec<Job>) -> Vec<Job> {
    let pids: Vec<Option<Pid>> = jobs.iter().map(hover_pid).collect();
    let outdated = |i: usize| pids[i].is_some_and(|pid| pids[i + 1..].contains(&Some(pid)));
    jobs.into_iter().enumerate().filter(|(i, _)| !outdated(*i)).map(|(_, j)| j).collect()
}

fn work(dir: PathBuf, rx: Receiver<Job>, sink: PeerSink) {
    let ask = |pid: Pid, request: &PeerRequest| -> Option<PeerAnswer> {
        let message = serde_json::to_vec(request).ok()?;
        match peers::request(filemar_core::APP_NAME, pid, &message) {
            Ok(answer) => serde_json::from_slice(&answer).ok(),
            Err(_) => {
                peers::forget(&dir, pid);
                None
            }
        }
    };
    let event = |e: PeerEvent| sink(e);
    while let Ok(first) = rx.recv() {
        let jobs: Vec<Job> = std::iter::once(first).chain(rx.try_iter()).collect();
        let jobs = latest_hovers(jobs);
        for job in jobs {
            match job {
                Job::Refresh => {
                    let mut all = Vec::new();
                    for pid in peers::peer_ids(&dir) {
                        if let Some(PeerAnswer::Windows(windows)) = ask(pid, &PeerRequest::Windows) {
                            // Two processes may show windows of the same saved session: the process id keeps ids apart.
                            all.extend(windows.into_iter().map(|w| PeerWindow {
                                pid,
                                id: WindowRef::peer(pid, *w.id.id()),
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
                Job::Send { pid, request: request @ PeerRequest::Give(_) } => {
                    if ask(pid, &request).is_some() {
                        event(PeerEvent::Delivered);
                    } else if let PeerRequest::Give(gift) = request {
                        event(PeerEvent::Undelivered(gift.bundle));
                    }
                }
                Job::Send { pid, request } => {
                    ask(pid, &request);
                }
            }
        }
    }
}
