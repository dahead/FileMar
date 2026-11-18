//! Network comfort: a background monitor that re-reads the network drives / mounts and checks every one in
//! parallel with a time limit, so an unreachable server never blocks anything. It runs at start, every 90 seconds,
//! when the network changes (`Platform::watch_network`), when volumes come or go (`Platform::watch_volumes`) and
//! on request (after mapping, disconnecting, mounting or ejecting); remembered drives whose server answers again
//! are reconnected. The sidebar and This PC show unreachable entries grayed out with a red mark. Each round also
//! re-reads the local drives and the volumes that can be mounted, so plugged-in sticks appear in the sidebar, and
//! the cloud folders when the sync clients' configuration changed (`Platform::cloud_stamp`).

use filemar_platform::{Location, LocationGroup, LocationKind, Platform};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PROBE_TIMEOUT: Duration = Duration::from_millis(2500);
const INTERVAL: Duration = Duration::from_secs(90);
/// Wait after a network change before checking (new addresses and routes need a moment).
const SETTLE: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetState {
    /// The share answered within the time limit.
    pub reachable: bool,
    /// Connected (a remembered drive may exist without a connection).
    pub connected: bool,
}

/// The network locations as last read, with their states.
#[derive(Default)]
pub struct NetSnapshot {
    /// The first check is done (until then the sidebar shows the locations read at start).
    pub ready: bool,
    pub locations: Vec<Location>,
    pub states: HashMap<PathBuf, NetState>,
    /// The local drives and volumes, as last read.
    pub drives: Vec<Location>,
    /// Volumes that are present but not mounted (Linux).
    pub volumes: Vec<filemar_platform::Volume>,
    /// The sync clients' folders, as last read (read again only when their configuration changed).
    pub cloud: Vec<Location>,
    /// Counts the rounds that found other cloud folders.
    pub cloud_version: u64,
    /// The rsync pairs' local folders that are not there.
    pub missing_folders: Vec<PathBuf>,
    /// Counts the rounds that found other drives or network locations (lists of "This PC" read again).
    pub drives_changed: u64,
    /// Counts the snapshots: views compare it to see a new one (never the address, which a new snapshot can reuse).
    pub version: u64,
}

pub struct NetworkMonitor {
    snapshot: Arc<Mutex<Arc<NetSnapshot>>>,
    wake: Sender<()>,
    repaint: crate::shared::Repaint,
    /// An error of a reconnect / disconnect for the status bar.
    message: Arc<Mutex<Option<String>>>,
    /// Locations the self-test reports as unreachable whatever their probe says.
    offline: Arc<Mutex<HashSet<PathBuf>>>,
    /// The next round reads the cloud folders even when their configuration did not change.
    cloud_wanted: Arc<std::sync::atomic::AtomicBool>,
    /// The rsync pairs' local folders, looked at each round.
    pair_folders: Arc<Mutex<Vec<PathBuf>>>,
}

impl NetworkMonitor {
    pub fn start(platform: &'static dyn Platform, repaint: crate::shared::Repaint) -> Self {
        let snapshot: Arc<Mutex<Arc<NetSnapshot>>> = Arc::default();
        let offline: Arc<Mutex<HashSet<PathBuf>>> = Arc::default();
        let (wake, rx) = channel();
        // A network change (Wi-Fi joined, VPN up, cable plugged) checks again at once, once the addresses settled.
        let changed = wake.clone();
        platform.watch_network(Box::new(move || {
            std::thread::sleep(SETTLE);
            let _ = changed.send(());
        }));
        let volumes = wake.clone();
        platform.watch_volumes(Box::new(move || {
            let _ = volumes.send(());
        }));
        let (shared, ctxs, off) = (snapshot.clone(), repaint.clone(), offline.clone());
        let cloud_wanted: Arc<std::sync::atomic::AtomicBool> = Arc::default();
        let pair_folders: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
        let (wanted, folders) = (cloud_wanted.clone(), pair_folders.clone());
        let _ = std::thread::Builder::new()
            .name("network-monitor".into())
            .spawn(move || run(platform, &shared, &ctxs, &off, (&wanted, &folders), &rx));
        Self { snapshot, wake, repaint, message: Arc::default(), offline, cloud_wanted, pair_folders }
    }

    /// Reconnects (`Some(remote)`) or disconnects the drive or mount at `path` on a worker, then checks again.
    pub fn connect(&self, platform: &'static dyn Platform, path: PathBuf, remote: Option<String>) {
        let (wake, message, repaint) = (self.wake.clone(), self.message.clone(), self.repaint.clone());
        let _ = std::thread::Builder::new().name("network-connect".into()).spawn(move || {
            let result = match &remote {
                Some(remote) => platform.reconnect_network(&path, remote, true),
                None => platform.disconnect_network(&path),
            };
            if let Err(e) = result {
                let name = path.to_string_lossy();
                *lock(&message) = Some(match remote {
                    Some(_) => filemar_core::tf!("network.cannot_connect", name, e),
                    None => filemar_core::tf!("network.cannot_disconnect", name, e),
                });
                repaint();
            }
            let _ = wake.send(());
        });
    }

    /// A message for the status bar, once.
    pub fn take_message(&self) -> Option<String> {
        lock(&self.message).take()
    }

    pub fn snapshot(&self) -> Arc<NetSnapshot> {
        lock(&self.snapshot).clone()
    }

    /// Repaints every window (for workers that publish new state).
    pub fn repaint(&self) -> crate::shared::Repaint {
        self.repaint.clone()
    }

    /// A handle that reads the newest snapshot without the monitor (for views that keep it).
    pub fn handle(&self) -> NetHandle {
        NetHandle(self.snapshot.clone())
    }

    /// The rsync pairs' local folders to look at; checks again now when they changed.
    pub fn set_pair_folders(&self, folders: Vec<PathBuf>) {
        let mut current = lock(&self.pair_folders);
        if *current != folders {
            *current = folders;
            drop(current);
            self.check_now();
        }
    }

    /// Reads the cloud folders again now (the Cloud section's "Refresh").
    pub fn refresh_cloud(&self) {
        self.cloud_wanted.store(true, std::sync::atomic::Ordering::Relaxed);
        self.check_now();
    }

    /// Checks again now (after mapping, reconnecting or disconnecting a drive).
    pub fn check_now(&self) {
        let _ = self.wake.send(());
    }

    /// Self-test: report `path` as unreachable (`true`) or check it normally again; checks again now.
    pub fn simulate_offline(&self, path: &Path, offline: bool) {
        let mut set = lock(&self.offline);
        if offline {
            set.insert(path.to_path_buf());
        } else {
            set.remove(path);
        }
        drop(set);
        self.check_now();
    }

    /// Known to be unreachable.
    pub fn unreachable(&self, path: &Path) -> bool {
        self.snapshot().states.get(path).is_some_and(|s| !s.reachable)
    }
}

/// See [`NetworkMonitor::handle`].
#[derive(Clone)]
pub struct NetHandle(Arc<Mutex<Arc<NetSnapshot>>>);

impl NetHandle {
    pub fn snapshot(&self) -> Arc<NetSnapshot> {
        lock(&self.0).clone()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn run(
    platform: &'static dyn Platform,
    snapshot: &Mutex<Arc<NetSnapshot>>,
    repaint: &crate::shared::Repaint,
    offline: &Mutex<HashSet<PathBuf>>,
    (cloud_wanted, pair_folders): (&std::sync::atomic::AtomicBool, &Mutex<Vec<PathBuf>>),
    wake: &Receiver<()>,
) {
    // Probes that did not answer in time keep running; a location is not probed again until its probe returns.
    let in_flight: Arc<Mutex<HashSet<PathBuf>>> = Arc::default();
    let mut cloud_stamp = None;
    loop {
        let stamp = platform.cloud_stamp();
        let forced = cloud_wanted.swap(false, std::sync::atomic::Ordering::Relaxed);
        let cloud = (forced || cloud_stamp != Some(stamp)).then(|| platform.cloud_locations());
        cloud_stamp = Some(stamp);
        let (locations, drives): (Vec<Location>, Vec<Location>) = platform
            .drive_locations()
            .into_iter()
            .filter(|l| matches!(l.group, LocationGroup::Network | LocationGroup::Drives))
            .partition(|l| l.group == LocationGroup::Network);
        let volumes = platform.mountable_volumes();
        let folders = lock(pair_folders).clone();
        let missing_folders: Vec<PathBuf> = folders.into_iter().filter(|f| !f.is_dir()).collect();
        let mut states = probe_all(platform, &locations, &in_flight);
        for path in lock(offline).iter() {
            if let Some(state) = states.get_mut(path) {
                state.reachable = false;
            }
        }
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
fn probe_all(
    platform: &'static dyn Platform,
    locations: &[Location],
    in_flight: &Arc<Mutex<HashSet<PathBuf>>>,
) -> HashMap<PathBuf, NetState> {
    let (tx, rx) = channel::<(PathBuf, bool)>();
    let mut pending = 0;
    let mut states = HashMap::new();
    for loc in locations {
        let connected = loc.kind != LocationKind::NetworkDrive { connected: false };
        // A remembered drive has no mount to look at: its share is checked instead.
        let target = match (&loc.remote, connected) {
            (Some(remote), false) => PathBuf::from(remote),
            _ => loc.path.clone(),
        };
        states.insert(loc.path.clone(), NetState { reachable: false, connected });
        if !lock(in_flight).insert(loc.path.clone()) {
            continue;
        }
        pending += 1;
        let (tx, key, flight) = (tx.clone(), loc.path.clone(), in_flight.clone());
        let spawned = std::thread::Builder::new().name("network-probe".into()).spawn(move || {
            let ok = std::fs::metadata(&target).is_ok();
            lock(&flight).remove(&key);
            let _ = tx.send((key, ok));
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
        let Ok((path, ok)) = rx.recv_timeout(left) else { break };
        pending -= 1;
        if let Some(state) = states.get_mut(&path) {
            state.reachable = ok;
        }
    }
    for loc in locations {
        let Some(state) = states.get_mut(&loc.path) else { continue };
        if !state.connected
            && state.reachable
            && let Some(remote) = &loc.remote
        {
            state.connected = platform.reconnect_network(&loc.path, remote, false).is_ok();
        }
    }
    states
}
