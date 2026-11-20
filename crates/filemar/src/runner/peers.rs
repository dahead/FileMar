//! Tabs between filemar processes (single instance off, or a second filemar with its own config): every process
//! is a peer ([`filemar_platform::peers`]) that answers [`PeerRequest`]s about its windows. The other processes'
//! windows show up in "Move to window" menus (refreshed when a window gets the focus), and a tab dragged over one
//! of them shows the gap there and lands in it, like between windows of one process (`peer_answers.rs`). Requests
//! go out on one worker thread, so the UI never waits for another process.

use super::{Inbound, Inbox};
use crate::windows::TabBundle;
use filemar_platform::peers::{self, PeerServer};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::time::Duration;

/// How long a request waits for the UI thread of the asked process.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(3);

/// How long the exit waits for each other process to take the news that this one quits.
const LEAVE_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Debug, Serialize, Deserialize)]
pub enum PeerRequest {
    /// The visible windows, most recently focused last.
    Windows,
    /// The asking process started, quit, or opened or closed a window: ask for the windows again.
    Changed,
    /// Dragged tabs (`count`) hover at screen point `at` (logical pixels); `None`: they left.
    Hover { at: Option<(f32, f32)>, count: usize },
    /// Tabs for the window under screen point `at`, or for window `window` (a menu, or a drop at its x `x`); a new
    /// window if there is none.
    Give {
        bundle: TabBundle,
        window: Option<String>,
        at: Option<(f32, f32)>,
        #[serde(default)]
        x: Option<f32>,
    },
    /// Tabs `ids` of this process' window `window` were dropped on window `to` of process `from` at its x `x` (a
    /// drag the system carried, Wayland): they go there.
    Take { window: String, ids: Vec<u64>, from: u32, to: String, x: f32 },
    /// A change of a group of this process' window `window`, from the settings of another process; window ids in
    /// `cmd` are already this process' ones.
    Group { window: String, cmd: crate::prefs::groups::GroupCmd },
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub enum PeerAnswer {
    #[default]
    Done,
    Windows(Vec<PeerWindow>),
}

/// A window of another process.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PeerWindow {
    pub pid: u32,
    /// `<pid>/<session id>` of the window (its own process sends the bare session id).
    pub id: String,
    pub title: String,
    /// The window on screen (logical pixels: x, y, width, height); `None` where the system does not tell.
    pub rect: Option<[i32; 4]>,
    /// Number of tabs.
    #[serde(default)]
    pub tabs: usize,
    /// Tab groups in tab bar order (the settings' tab groups page).
    #[serde(default)]
    pub groups: Vec<crate::windows::GroupInfo>,
}

impl PeerWindow {
    pub fn contains(&self, (px, py): (f32, f32)) -> bool {
        self.rect
            .is_some_and(|[x, y, w, h]| px >= x as f32 && py >= y as f32 && px < (x + w) as f32 && py < (y + h) as f32)
    }
}

/// Results of the worker for the UI thread.
pub enum PeerEvent {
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
        pid: u32,
        request: PeerRequest,
    },
}

/// This process as a peer: the server for the others' requests and the worker for its own.
pub struct Peers {
    _server: PeerServer,
    jobs: Sender<Job>,
    /// The other processes' windows, refreshed when a window gets the focus or a peer announces a change.
    pub windows: Vec<PeerWindow>,
    /// The peer that shows the gap for a tab drag of this process.
    pub hover: Option<u32>,
    /// Tabs given to other processes that have not arrived or come back yet: the process does not quit before.
    pub giving: usize,
}

impl Peers {
    pub fn start(config_dir: PathBuf, inbox: Inbox) -> Option<Peers> {
        let dir = config_dir.join("peers");
        let mut server = PeerServer::start(filemar_core::APP_NAME, &dir)
            .map_err(|e| eprintln!("no tab exchange with other filemar processes: {e}"))
            .ok()?;
        let requests = inbox.clone();
        server.serve(move |message| {
            let answer = match serde_json::from_slice::<PeerRequest>(&message) {
                Ok(request) => {
                    let (tx, rx) = sync_channel(1);
                    let _ = requests.unbounded_send(Inbound::Peer(PeerEvent::Request(request, tx)));
                    rx.recv_timeout(ANSWER_TIMEOUT).unwrap_or_default()
                }
                Err(_) => PeerAnswer::Done,
            };
            serde_json::to_vec(&answer).unwrap_or_default()
        });
        let (jobs, rx) = channel();
        std::thread::Builder::new().name("peer-requests".into()).spawn(move || work(dir, rx, inbox)).ok()?;
        Some(Peers { _server: server, jobs, windows: Vec::new(), hover: None, giving: 0 })
    }

    pub fn refresh(&self) {
        let _ = self.jobs.send(Job::Refresh);
    }

    /// The other processes learn that this process' windows changed.
    pub fn announce(&self) {
        let _ = self.jobs.send(Job::Announce);
    }

    pub fn send(&self, pid: u32, request: PeerRequest) {
        let _ = self.jobs.send(Job::Send { pid, request });
    }

    /// Gives tabs to process `pid` (a [`PeerRequest::Give`]); the worker reports [`PeerEvent::Delivered`] or
    /// [`PeerEvent::Undelivered`].
    pub fn give(&mut self, pid: u32, request: PeerRequest) {
        if self.jobs.send(Job::Send { pid, request }).is_ok() {
            self.giving += 1;
        }
    }

    /// This process quits: its marker goes away and the others learn it (waits briefly for each of them: this runs
    /// on the UI thread, and a hung peer must not hold up the exit).
    pub fn leave(self, config_dir: &std::path::Path) {
        drop(self._server);
        let message = serde_json::to_vec(&PeerRequest::Changed).unwrap_or_default();
        for pid in peers::peer_ids(&config_dir.join("peers")) {
            let _ = peers::request_within(filemar_core::APP_NAME, pid, &message, LEAVE_TIMEOUT);
        }
    }
}

/// The process a job sends a hover to.
fn hover_pid(job: &Job) -> Option<u32> {
    match job {
        Job::Send { pid, request: PeerRequest::Hover { .. } } => Some(*pid),
        _ => None,
    }
}

/// A hover is outdated by a later hover to the same process only: the process the drag left must still get its
/// `Hover { at: None }`, or its gap stays open.
fn latest_hovers(jobs: Vec<Job>) -> Vec<Job> {
    let pids: Vec<Option<u32>> = jobs.iter().map(hover_pid).collect();
    let outdated = |i: usize| pids[i].is_some_and(|pid| pids[i + 1..].contains(&Some(pid)));
    jobs.into_iter().enumerate().filter(|(i, _)| !outdated(*i)).map(|(_, j)| j).collect()
}

fn work(dir: PathBuf, rx: Receiver<Job>, inbox: Inbox) {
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
        let _ = inbox.unbounded_send(Inbound::Peer(e));
    };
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
                Job::Send { pid, request: request @ PeerRequest::Give { .. } } => {
                    if ask(pid, &request).is_some() {
                        event(PeerEvent::Delivered);
                    } else if let PeerRequest::Give { bundle, .. } = request {
                        event(PeerEvent::Undelivered(bundle));
                    }
                }
                Job::Send { pid, request } => {
                    ask(pid, &request);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hover(pid: u32, at: Option<(f32, f32)>) -> Job {
        Job::Send { pid, request: PeerRequest::Hover { at, count: 1 } }
    }

    #[test]
    fn latest_hovers_keeps_the_leave_of_the_process_the_drag_left() {
        let jobs = vec![
            hover(1, Some((1.0, 1.0))),
            hover(1, None),
            Job::Refresh,
            hover(2, Some((2.0, 2.0))),
            hover(2, Some((3.0, 3.0))),
        ];
        let kept: Vec<(Option<u32>, bool)> = latest_hovers(jobs)
            .iter()
            .map(|j| match j {
                Job::Send { pid, request: PeerRequest::Hover { at, .. } } => (Some(*pid), at.is_some()),
                _ => (None, false),
            })
            .collect();
        assert_eq!(kept, vec![(Some(1), false), (None, false), (Some(2), true)]);
    }
}
