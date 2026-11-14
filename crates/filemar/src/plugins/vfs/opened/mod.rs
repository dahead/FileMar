//! Nodes opened in other programs (API 0.9): a node whose type has the role of a file (`ROLE_FILE`) is fetched
//! through its stream into filemar's copy of it ([`super::cache`]), copied into a folder of its own in this
//! process' temporary folder under its label made valid for the file system, dated by its time of last change, and
//! opened there with a program. While filemar runs it watches the copy ([`watch`]): saved in the program, the copy
//! is written back to the node – after a question ([`ui`]) when the node changed in its plugin meanwhile. A node
//! whose type does not let filemar write it is opened read-only and not watched.
//!
//! Opening the same node again opens the same copy while the node is unchanged or the copy holds changes that are
//! not written back yet. Everything here but [`ui`] blocks: call it from workers.

pub mod ui;
mod watch;

use super::stream::StreamError;
use crate::plugins::waits::{SHOW_AFTER, Wait};
use filemar_core::file_ops::nodes::NodeMeta;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_platform::{ParentWindow, Platform};
use filemar_plugin_api::abi::{CAN_READ, CAN_WRITE, ROLE_FILE};
use filemar_plugin_host::client::JobProgress;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// One opened node and its local copy.
struct Opened {
    node: PathBuf,
    local: PathBuf,
    plugin: String,
    node_type: String,
    label: String,
    /// The version of the node (`Stat::version`) the copy agrees with.
    version: Option<u64>,
    /// The copy's size and time of last change when it last agreed with the node.
    stamp: Option<Stamp>,
    /// The user is asked whether the copy replaces the node, which changed meanwhile.
    asking: bool,
}

/// What tells that a local file changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: SystemTime,
}

fn stamp_of(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(Stamp { len: meta.len(), modified: meta.modified().ok()? })
}

static OPENED: Mutex<Vec<Opened>> = Mutex::new(Vec::new());

fn opened() -> MutexGuard<'static, Vec<Opened>> {
    OPENED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The program a local copy opens with.
#[derive(Clone, Copy, Debug)]
pub enum Program {
    /// The one the system opens its kind of file with.
    Default,
    /// The system's "Open with" dialog asks the user.
    Choose,
}

/// What opens a local copy instead of a program (the self-test).
type Launch = fn(&Path, Program);
static LAUNCH_INSTEAD: Mutex<Option<Launch>> = Mutex::new(None);

/// Lets `launch` take the place of the programs (`None`: the programs again).
pub fn launch_instead(launch: Option<Launch>) {
    *LAUNCH_INSTEAD.lock().unwrap_or_else(PoisonError::into_inner) = launch;
}

/// Opens the node `node` with `program`. The error says why it did not open; empty when the user gave the
/// fetching up.
pub fn open(node: &Path, program: Program, platform: &dyn Platform) -> Result<(), String> {
    let local = local_copy(node, &|| false)?;
    launch(&local, program, platform)
}

/// Opens the local copy `local` with `program`.
pub fn launch(local: &Path, program: Program, platform: &dyn Platform) -> Result<(), String> {
    if let Some(instead) = *LAUNCH_INSTEAD.lock().unwrap_or_else(PoisonError::into_inner) {
        instead(local, program);
        return Ok(());
    }
    let name = local.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let result = match program {
        Program::Default => platform.open(local, ParentWindow::default()),
        Program::Choose => platform.open_with(local, None, ParentWindow::default()),
    };
    result.map_err(|e| tf!("Cannot open “{}”: {}", name, e))
}

/// The local copy of the node `node`, fetched where filemar has none that fits; `stop` ends the fetching.
pub fn local_copy(node: &Path, stop: &dyn Fn() -> bool) -> Result<PathBuf, String> {
    let (meta, stat, caps) = super::transfers::stated(node, stop).map_err(|e| e.text())?;
    let plugin = filemar_core::virtual_folder::vfs_level(node).map(|l| l.plugin.to_owned()).unwrap_or_default();
    let node_type = stat.node_type().to_owned();
    if super::types::get(&plugin, &node_type).is_none_or(|t| t.role != ROLE_FILE) {
        return Err(t("Its plugin does not open this item.").to_owned());
    }
    if caps & CAN_READ == 0 {
        return Err(StreamError::Unsupported { reading: true }.text());
    }
    let version = stat.version();
    if let Some(local) = reuse(node, version) {
        return Ok(local);
    }
    let fetched = fetch(node, &plugin, &meta, stop)?;
    let writable = caps & CAN_WRITE != 0;
    let local = place(&fetched.file(), &meta, writable).map_err(|e| tf!("Cannot open “{}”: {}", meta.label, e))?;
    drop(fetched);
    let (stamp, label) = (stamp_of(&local), meta.label);
    let dir = local.parent().map(Path::to_path_buf);
    forget(node);
    let (node, local_copy) = (node.to_owned(), local.clone());
    opened().push(Opened { node, local: local_copy, plugin, node_type, label, version, stamp, asking: false });
    if let (true, Some(dir)) = (writable, dir) {
        watch::add(&dir);
    }
    Ok(local)
}

/// The copy of `node` filemar has, if it fits: the node is as it was (`version`), or the copy holds changes not
/// written back. A copy that does not fit is forgotten.
fn reuse(node: &Path, version: Option<u64>) -> Option<PathBuf> {
    let list = opened();
    let known = list.iter().find(|o| o.node == node)?;
    let changed_here = stamp_of(&known.local).is_some_and(|now| Some(now) != known.stamp);
    let same = version.is_some() && version == known.version && known.local.is_file();
    let local = known.local.clone();
    drop(list);
    if changed_here || same {
        return Some(local);
    }
    forget(node);
    None
}

/// Stops watching the copy of `node` (the folder stays until filemar exits).
fn forget(node: &Path) {
    let mut list = opened();
    if let Some(at) = list.iter().position(|o| o.node == node) {
        let old = list.swap_remove(at);
        drop(list);
        if let Some(dir) = old.local.parent() {
            watch::remove(dir);
        }
    }
}

/// How far a fetch or a write-back is, for its card.
fn progress(bytes: u64, length: Option<u64>, label: &str) -> JobProgress {
    let fraction = length.map_or(-1.0, |l| bytes as f64 / l.max(1) as f64);
    JobProgress { fraction, done: bytes, total: length.unwrap_or(0), item: label.to_owned() }
}

/// Reports to `wait` once the work takes long (a card that flashes up for a short fetch helps nobody).
fn reporter<'a>(wait: &'a Wait, length: Option<u64>, label: &'a str) -> impl Fn(u64) + 'a {
    let started = Instant::now();
    move |bytes| {
        if started.elapsed() >= SHOW_AFTER {
            wait.progress(&progress(bytes, length, label));
        }
    }
}

/// Reads the whole node into filemar's copy of it; a card shows how far it is when that takes long.
fn fetch(
    node: &Path,
    plugin: &str,
    meta: &NodeMeta,
    stop: &dyn Fn() -> bool,
) -> Result<std::sync::Arc<super::cache::Fetched>, String> {
    let wait = Wait::operation(plugin, tf!("Opening “{}”", meta.label));
    let stopped = || stop() || wait.given_up();
    let report = reporter(&wait, meta.length, &meta.label);
    super::cache::fetch_reporting(node, &stopped, &report).map_err(|e| match e {
        StreamError::Stopped => String::new(),
        e => tf!("Cannot open “{}”: {}", meta.label, e.text()),
    })
}

/// Copies `fetched` into a new folder under the node's label made valid, dated by the node's time of last change;
/// read-only where the node cannot be written.
fn place(fetched: &Path, meta: &NodeMeta, writable: bool) -> std::io::Result<PathBuf> {
    let platform = filemar_platform::current();
    let dir = filemar_platform::temp::subfolder("open")?;
    std::fs::create_dir_all(&dir)?;
    let local = dir.join(platform.name_rules().make_valid(&meta.label));
    std::fs::copy(fetched, &local)?;
    let time = |secs: Option<i64>| {
        let secs = u64::try_from(secs?).ok()?;
        SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(secs))
    };
    platform.files().set_times(&local, time(meta.times.changed), time(meta.times.created));
    if !writable {
        let mut permissions = std::fs::metadata(&local)?.permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&local, permissions)?;
    }
    Ok(local)
}

/// The local copy in the folder `dir` changed: written back to its node, unless the node changed meanwhile – then
/// the user is asked ([`ui::Msg::Ask`]).
fn changed(dir: &Path) {
    let mut list = opened();
    let Some(entry) = list.iter_mut().find(|o| o.local.parent() == Some(dir)) else { return };
    let now = stamp_of(&entry.local);
    if entry.asking || now.is_none() || now == entry.stamp {
        return;
    }
    let (node, version, label, plugin) = (entry.node.clone(), entry.version, entry.label.clone(), entry.plugin.clone());
    drop(list);
    let current = match super::stream::stat(&node, &|| false) {
        Ok(stat) => stat.version(),
        Err(e) => return ui::send(ui::Msg::Error(tf!("Cannot save “{}”: {}", label, e.text()))),
    };
    if version.is_some() && current != version {
        set(&node, |o| o.asking = true);
        return ui::send(ui::Msg::Ask { node, label, plugin });
    }
    write_back(&node);
}

/// Changes the record of the copy of `node`.
fn set(node: &Path, f: impl FnOnce(&mut Opened)) {
    if let Some(entry) = opened().iter_mut().find(|o| o.node == node) {
        f(entry);
    }
}

/// The user answered the question about `node`'s copy: it replaces the node (`replace`), or the node stays as it
/// is and this save of the copy is left alone. Blocks: call it from a worker.
pub fn answer(node: &Path, replace: bool) {
    set(node, |o| o.asking = false);
    if replace {
        write_back(node);
    } else {
        set(node, |o| o.stamp = stamp_of(&o.local));
    }
}

/// Writes the local copy of `node` to the node, with a card when it takes long; then the copy agrees with the
/// node's new version.
fn write_back(node: &Path) {
    let Some((local, node_type, label, plugin)) = opened()
        .iter()
        .find(|o| o.node == node)
        .map(|o| (o.local.clone(), o.node_type.clone(), o.label.clone(), o.plugin.clone()))
    else {
        return;
    };
    // The stamp before reading: a save during the write is written in the next round.
    let stamp = stamp_of(&local);
    let wait = Wait::operation(&plugin, tf!("Saving “{}”", label));
    let given_up = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let report = {
        let (inner, given_up) = (reporter(&wait, stamp.map(|s| s.len), &label), given_up.clone());
        let wait = &wait;
        move |bytes| {
            inner(bytes);
            if wait.given_up() {
                given_up.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
    };
    let stop = move || given_up.load(std::sync::atomic::Ordering::Relaxed);
    match super::transfers::write_from(node, &node_type, &local, stop, &report) {
        Ok(()) => {
            let version = super::stream::stat(node, &|| false).ok().and_then(|s| s.version());
            set(node, |o| (o.version, o.stamp) = (version, stamp));
        }
        Err(StreamError::Stopped) => {}
        Err(e) => ui::send(ui::Msg::Error(tf!("Cannot save “{}”: {}", label, e.text()))),
    }
}
