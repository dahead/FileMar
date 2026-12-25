//! Network comfort: a background monitor that re-reads the network drives / mounts and checks every one in
//! parallel with a time limit, so an unreachable server never blocks anything. It runs at start, every 90 seconds,
//! when the network changes (`Network::watch_network`), when volumes come or go (`Places::watch_volumes`) and
//! on request (after mapping, disconnecting, mounting or ejecting); remembered drives whose server answers again
//! are reconnected. The sidebar and This PC show unreachable entries grayed out with a red mark. Each round also
//! re-reads the local drives and the volumes that can be mounted, so plugged-in sticks appear in the sidebar, and
//! the cloud folders when the sync clients' configuration changed (`Places::cloud_stamp`).

use crate::action_error::{Action, ActionError};
use filemar_fs::path::LocalPath;
use filemar_platform::{Interaction, Location, LocationGroup, LocationKind, NetworkSource};
use gpui::{App, Global};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PROBE_TIMEOUT: Duration = Duration::from_millis(2500);
const INTERVAL: Duration = Duration::from_secs(90);
/// Wait after a network change before checking (new addresses and routes need a moment).
const SETTLE: Duration = Duration::from_secs(1);

/// What can be done with a network location, by what the system knows of it.
#[derive(Clone, Debug)]
pub(crate) enum NetworkAction {
    /// Connect a remembered drive to its source again.
    Reconnect(NetworkSource),
    /// Disconnect a drive or unmount a mount.
    Disconnect,
}

impl NetworkAction {
    /// The action's name in a menu.
    pub(crate) fn label(&self) -> &'static str {
        match self {
            NetworkAction::Reconnect(_) => filemar_i18n::t("common.reconnect"),
            NetworkAction::Disconnect => filemar_i18n::t("common.disconnect"),
        }
    }
}

/// What the last check found of a network location; `reachable`: it answered within the time limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NetState {
    /// A connected drive or a mount.
    Connected { reachable: bool },
    /// A drive the system remembers without a connection: its share was asked.
    Remembered { reachable: bool },
}

impl NetState {
    /// The state of `location` before it answered.
    fn unanswered(location: &Location) -> NetState {
        match location.kind {
            LocationKind::NetworkDrive { connected: false } => NetState::Remembered { reachable: false },
            _ => NetState::Connected { reachable: false },
        }
    }

    pub(crate) fn reachable(self) -> bool {
        match self {
            NetState::Connected { reachable } | NetState::Remembered { reachable } => reachable,
        }
    }

    pub(crate) fn connected(self) -> bool {
        matches!(self, NetState::Connected { .. })
    }

    /// The same state after the location answered or stayed silent.
    fn answered(self, reachable: bool) -> NetState {
        match self {
            NetState::Connected { .. } => NetState::Connected { reachable },
            NetState::Remembered { .. } => NetState::Remembered { reachable },
        }
    }
}

/// The answer of one probe.
struct Probed {
    location: LocalPath,
    reachable: bool,
}

/// The network locations as last read, with their states.
#[derive(Default)]
pub(crate) struct NetSnapshot {
    /// The first check is done (until then the sidebar shows the locations read at start).
    pub(crate) ready: bool,
    pub(crate) locations: Vec<Location>,
    pub(crate) states: HashMap<LocalPath, NetState>,
    /// The local drives and volumes, as last read.
    pub(crate) drives: Vec<Location>,
    /// Volumes that are present but not mounted (Linux).
    pub(crate) volumes: Vec<filemar_platform::Volume>,
    /// The sync clients' folders, as last read (read again only when their configuration changed).
    pub(crate) cloud: Vec<Location>,
    /// Counts the rounds that found other cloud folders.
    pub(crate) cloud_version: u64,
    /// The rsync pairs' local folders that are not there.
    pub(crate) missing_folders: Vec<PathBuf>,
    /// Counts the rounds that found other drives or network locations (lists of "This PC" read again).
    pub(crate) drives_changed: u64,
    /// Counts the snapshots: views compare it to see a new one (never the address, which a new snapshot can reuse).
    pub(crate) version: u64,
}

pub(crate) struct NetworkMonitor {
    snapshot: Arc<Mutex<Arc<NetSnapshot>>>,
    wake: Sender<()>,
    repaint: filemar_ui_base::worker::Repaint,
    /// An error of a reconnect / disconnect for the status bar.
    failure: Arc<Mutex<Option<ActionError>>>,
    /// The next round reads the cloud folders even when their configuration did not change.
    cloud_wanted: Arc<std::sync::atomic::AtomicBool>,
    /// The rsync pairs' local folders, looked at each round.
    pair_folders: Arc<Mutex<Vec<PathBuf>>>,
}

impl Global for NetworkMonitor {}

impl NetworkMonitor {
    /// The process's monitor (set at the start).
    pub(crate) fn get(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub(crate) fn start(repaint: filemar_ui_base::worker::Repaint) -> Self {
        let platform = filemar_platform::current();
        let snapshot: Arc<Mutex<Arc<NetSnapshot>>> = Arc::default();
        let (wake, rx) = channel();
        // A network change (Wi-Fi joined, VPN up, cable plugged) checks again at once, once the addresses settled.
        let changed = wake.clone();
        platform.network().watch_network(Box::new(move || {
            std::thread::sleep(SETTLE);
            let _ = changed.send(());
        }));
        let volumes = wake.clone();
        platform.places().watch_volumes(Box::new(move || {
            let _ = volumes.send(());
        }));
        let (shared, ctxs) = (snapshot.clone(), repaint.clone());
        let cloud_wanted: Arc<std::sync::atomic::AtomicBool> = Arc::default();
        let pair_folders: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
        let (wanted, folders) = (cloud_wanted.clone(), pair_folders.clone());
        let monitor =
            filemar_ui_base::worker::service("network-monitor", move || run(&shared, &ctxs, (&wanted, &folders), &rx));
        if let Err(e) = monitor {
            filemar_ui_base::trace::log(&format!("filemar: cannot start the network-monitor thread: {e}"));
        }
        Self { snapshot, wake, repaint, failure: Arc::default(), cloud_wanted, pair_folders }
    }

    /// What the menu of the network location at `path` offers: to connect a remembered drive again, else to
    /// disconnect it. None for a path that is no network location, and for a remembered drive whose source the
    /// system does not name.
    pub(crate) fn action_at(&self, path: &LocalPath) -> Option<NetworkAction> {
        let snapshot = self.snapshot();
        let location = snapshot.locations.iter().find(|l| l.path == *path)?;
        match location.kind {
            LocationKind::NetworkDrive { connected: false } => location.network.clone().map(NetworkAction::Reconnect),
            _ => Some(NetworkAction::Disconnect),
        }
    }

    /// Carries out `action` on the network location at `path`.
    pub(crate) fn act(&self, path: LocalPath, action: NetworkAction) {
        match action {
            NetworkAction::Reconnect(source) => self.reconnect(path, source),
            NetworkAction::Disconnect => self.disconnect(path),
        }
    }

    /// Connects the remembered drive at `path` to its `source` again on a worker (the system may ask for a
    /// password), then checks again.
    pub(crate) fn reconnect(&self, path: LocalPath, source: NetworkSource) {
        let op = move |network: &dyn filemar_platform::Network| network.reconnect_network(&source, Interaction::MayAsk);
        self.run_op(path, op, Action::Connect);
    }

    /// Disconnects the drive or unmounts the mount at `path` on a worker, then checks again.
    pub(crate) fn disconnect(&self, path: LocalPath) {
        let target = path.clone();
        self.run_op(path, move |network| network.disconnect_network(&target), Action::Disconnect);
    }

    /// Runs `op` on a worker; its error, as the `action` on `path`, goes to the status bar.
    fn run_op(
        &self,
        path: LocalPath,
        op: impl FnOnce(&dyn filemar_platform::Network) -> std::io::Result<()> + Send + 'static,
        action: fn(LocalPath) -> Action,
    ) {
        let platform = filemar_platform::current();
        let (wake, failure, repaint) = (self.wake.clone(), self.failure.clone(), self.repaint.clone());
        filemar_ui_base::worker::spawn("network-connect", move || {
            if let Err(e) = op(platform.network()) {
                *lock(&failure) = Some(action(path).failed(e));
                repaint();
            }
            let _ = wake.send(());
        });
    }

    /// A failed reconnect or disconnect for the status bar, once.
    pub(crate) fn take_failure(&self) -> Option<ActionError> {
        lock(&self.failure).take()
    }

    pub(crate) fn snapshot(&self) -> Arc<NetSnapshot> {
        lock(&self.snapshot).clone()
    }

    /// Repaints every window (for workers that publish new state).
    pub(crate) fn repaint(&self) -> filemar_ui_base::worker::Repaint {
        self.repaint.clone()
    }

    /// A handle that reads the newest snapshot without the monitor (for views that keep it).
    pub(crate) fn handle(&self) -> NetHandle {
        NetHandle(self.snapshot.clone())
    }

    /// The rsync pairs' local folders to look at; checks again now when they changed.
    pub(crate) fn set_pair_folders(&self, folders: Vec<PathBuf>) {
        let mut current = lock(&self.pair_folders);
        if *current != folders {
            *current = folders;
            drop(current);
            self.check_now();
        }
    }

    /// Reads the cloud folders again now (the Cloud section's "Refresh").
    pub(crate) fn refresh_cloud(&self) {
        self.cloud_wanted.store(true, std::sync::atomic::Ordering::Relaxed);
        self.check_now();
    }

    /// Checks again now (after mapping, reconnecting or disconnecting a drive).
    pub(crate) fn check_now(&self) {
        let _ = self.wake.send(());
    }

    /// Known to be unreachable.
    pub(crate) fn unreachable(&self, path: &LocalPath) -> bool {
        self.snapshot().states.get(path).is_some_and(|s| !s.reachable())
    }
}

/// See [`NetworkMonitor::handle`].
#[derive(Clone)]
pub(crate) struct NetHandle(Arc<Mutex<Arc<NetSnapshot>>>);

impl NetHandle {
    pub(crate) fn snapshot(&self) -> Arc<NetSnapshot> {
        lock(&self.0).clone()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn run(
    snapshot: &Mutex<Arc<NetSnapshot>>,
    repaint: &filemar_ui_base::worker::Repaint,
    (cloud_wanted, pair_folders): (&std::sync::atomic::AtomicBool, &Mutex<Vec<PathBuf>>),
    wake: &Receiver<()>,
) {
    let platform = filemar_platform::current();
    // Probes that did not answer in time keep running; a location is not probed again until its probe returns.
    let in_flight: Arc<Mutex<HashSet<LocalPath>>> = Arc::default();
    let mut cloud_stamp = None;
    loop {
        let stamp = platform.places().cloud_stamp();
        let forced = cloud_wanted.swap(false, std::sync::atomic::Ordering::Relaxed);
        let cloud = (forced || cloud_stamp != Some(stamp)).then(|| platform.places().cloud_sources().folders());
        cloud_stamp = Some(stamp);
        let (locations, drives): (Vec<Location>, Vec<Location>) = platform
            .places()
            .drive_locations()
            .into_iter()
            .filter(|l| matches!(l.group, LocationGroup::Network | LocationGroup::Drives))
            .partition(|l| l.group == LocationGroup::Network);
        let volumes = platform.volumes().map(|v| v.mountable_volumes()).unwrap_or_default();
        let folders = lock(pair_folders).clone();
        let missing_folders: Vec<PathBuf> = folders.into_iter().filter(|f| !f.is_dir()).collect();
        let states = probe_all(&locations, &in_flight);
        let changed = {
            let mut current = lock(snapshot);
            let other_drives = current.locations != locations || current.drives != drives;
            let cloud = cloud.unwrap_or_else(|| current.cloud.clone());
            let other_cloud = !current.ready || current.cloud != cloud;
            let changed = other_drives
                || other_cloud
                || current.states != states
                || current.volumes != volumes
                || current.missing_folders != missing_folders;
            *current = Arc::new(NetSnapshot {
                ready: true,
                locations,
                states,
                drives,
                volumes,
                cloud,
                cloud_version: current.cloud_version + u64::from(other_cloud),
                missing_folders,
                drives_changed: current.drives_changed + u64::from(other_drives),
                version: current.version + 1,
            });
            changed
        };
        if changed {
            repaint();
        }
        match wake.recv_timeout(INTERVAL) {
            Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
        }
        // Several requests at once need one round.
        while wake.try_recv().is_ok() {}
    }
}

/// Checks all `locations` in parallel; remembered drives that answer are reconnected.
fn probe_all(locations: &[Location], in_flight: &Arc<Mutex<HashSet<LocalPath>>>) -> HashMap<LocalPath, NetState> {
    let platform = filemar_platform::current();
    let (tx, rx) = channel::<Probed>();
    let mut pending = 0;
    let mut states = HashMap::new();
    for loc in locations {
        let state = NetState::unanswered(loc);
        // A remembered drive has no mount to look at: its share is checked instead.
        let target = match (&loc.network, state) {
            (Some(source), NetState::Remembered { .. }) => source.probe_path().unwrap_or_else(|| loc.path.clone()),
            _ => loc.path.clone(),
        };
        let location = loc.path.clone();
        states.insert(location.clone(), state);
        if !lock(in_flight).insert(location.clone()) {
            continue;
        }
        pending += 1;
        let (tx, flight) = (tx.clone(), in_flight.clone());
        let spawned = filemar_ui_base::worker::start("network-probe", move || {
            let reachable = std::fs::metadata(&target).is_ok();
            lock(&flight).remove(&location);
            let _ = tx.send(Probed { location, reachable });
        });
        if spawned.is_err() {
            lock(in_flight).remove(&loc.path);
            pending -= 1;
        }
    }
    drop(tx);
    let deadline = Instant::now() + PROBE_TIMEOUT;
    while pending > 0 {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else { break };
        let Ok(probed) = rx.recv_timeout(left) else { break };
        pending -= 1;
        if let Some(state) = states.get_mut(&probed.location) {
            *state = state.answered(probed.reachable);
        }
    }
    for loc in locations {
        let Some(state) = states.get_mut(&loc.path) else { continue };
        if *state == (NetState::Remembered { reachable: true })
            && let Some(source) = &loc.network
            && platform.network().reconnect_network(source, Interaction::Silent).is_ok()
        {
            *state = NetState::Connected { reachable: true };
        }
    }
    states
}
