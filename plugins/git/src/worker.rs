//! The plugin's thread: runs `git status` for the folders the lists show and hands the result to filemar as the
//! folder's data. Requests that pile up while git runs are merged (each folder once, newest last); dropping the
//! worker stops a running git and joins the thread, as the host table is invalid after the plugin is dropped.

use crate::safe;
use crate::status::{self, FolderStatus};
use filemar_plugin_api::Host;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// A git that runs longer is stopped (the folder then shows no Git state).
const GIT_TIMEOUT: Duration = Duration::from_secs(30);
/// How often a running git is checked for the end, the time limit and a stop.
const POLL: Duration = Duration::from_millis(5);
/// After [`safe::BEFORE_STATUS`] and the filter overrides.
const STATUS_ARGS: [&str; 8] =
    ["status", "--porcelain=v1", "-z", "-b", "--ignored", "--ignore-submodules=all", "--", "."];

pub struct Worker {
    tx: Option<mpsc::Sender<String>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub fn start(host: Host) -> Result<Worker, String> {
        let (tx, rx) = mpsc::channel::<String>();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::Builder::new()
            .name("git-status".into())
            .spawn(move || run(host, &rx, &flag))
            .map_err(|e| e.to_string())?;
        Ok(Worker { tx: Some(tx), stop, thread: Some(thread) })
    }

    /// Reads the Git state of `folder` (a full path) soon.
    pub fn request(&self, folder: &str) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(folder.to_owned());
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.tx = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(host: Host, rx: &mpsc::Receiver<String>, stop: &AtomicBool) {
    let mut queue = Vec::new();
    while let Ok(folder) = rx.recv() {
        queue.push(folder);
        queue.extend(rx.try_iter());
        dedup_keep_last(&mut queue);
        for folder in queue.drain(..) {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            publish(host, &folder, stop);
        }
    }
}

/// Keeps each entry once, at the place of its last occurrence.
fn dedup_keep_last(queue: &mut Vec<String>) {
    let mut i = 0;
    while i < queue.len() {
        if queue[i + 1..].contains(&queue[i]) {
            queue.remove(i);
        } else {
            i += 1;
        }
    }
}

fn publish(host: Host, folder: &str, stop: &AtomicBool) {
    let Some(status) = read_status(Path::new(folder), stop) else {
        // Not (or no longer) in a repository, git missing or stopped: no Git state for the folder.
        let _ = host.clear_folder_data(Some(folder));
        return;
    };
    let mut items = status.items.clone();
    if let Some(state) = status.all {
        // git names only the untracked or ignored folder around this one: its state is every item's.
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        for name in entries.filter_map(|e| e.file_name().into_string().ok()) {
            items.entry(name).or_insert(state);
        }
    }
    // filemar names an item by its full path.
    let base = Path::new(folder);
    let paths: Vec<(String, &str)> =
        items.iter().map(|(name, state)| (base.join(name).to_string_lossy().into_owned(), state.id())).collect();
    let marks: Vec<(&str, &str)> = paths.iter().map(|(path, mark)| (path.as_str(), *mark)).collect();
    let text = status_text(host, &status);
    if let Err(e) = host.set_item_marks(folder, &marks).and_then(|()| host.set_folder_status(folder, &text)) {
        host.warn(&format!("cannot hand over the Git state of {folder}: {e}"));
    }
}

/// "Git: main (ahead 1)" in filemar's language.
fn status_text(host: Host, status: &FolderStatus) -> String {
    if status.branch.is_empty() {
        return host.translate("Git: detached HEAD");
    }
    let mut text = host.translate("Git: {}").replacen("{}", &status.branch, 1);
    if !status.tracking.is_empty() {
        text.push_str(" (");
        text.push_str(&status.tracking);
        text.push(')');
    }
    text
}

fn read_status(folder: &Path, stop: &AtomicBool) -> Option<FolderStatus> {
    let root = status::find_root(folder, &|p| p.symlink_metadata().is_ok())?;
    let relative = folder.strip_prefix(&root).ok()?;
    let mut prefix = String::new();
    for part in relative.components() {
        prefix.push_str(&part.as_os_str().to_string_lossy());
        prefix.push('/');
    }
    // The repository may be of unknown origin: see `safe` for what keeps its configuration from starting programs.
    let filters = run_git(folder, &safe::LIST_FILTERS, &[0, 1], stop)?;
    let overrides = safe::filter_overrides(&filters)?;
    let mut args = safe::BEFORE_STATUS.to_vec();
    args.extend(overrides.iter().map(String::as_str));
    args.extend(STATUS_ARGS);
    let output = run_git(folder, &args, &[0], stop)?;
    Some(status::parse_status(&output, &prefix, cfg!(windows)))
}

/// Runs git in `dir` and returns its output, or `None` when it failed (an exit code not in `accepted`), took too
/// long or the worker stops.
fn run_git(dir: &Path, args: &[&str], accepted: &[i32], stop: &AtomicBool) -> Option<Vec<u8>> {
    let mut command = Command::new("git");
    command
        .args(args)
        .current_dir(dir)
        .envs(safe::ENV)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    hide_window(&mut command);
    let mut child = command.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        stdout.read_to_end(&mut out).map(|_| out)
    });
    let started = Instant::now();
    let succeeded = loop {
        match child.try_wait() {
            Ok(Some(exit)) => break exit.code().is_some_and(|code| accepted.contains(&code)),
            Ok(None) if !stop.load(Ordering::Relaxed) && started.elapsed() < GIT_TIMEOUT => std::thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let output = reader.join().ok()?.ok()?;
    succeeded.then_some(output)
}

/// git is a console program: on Windows it must not open a console window.
#[cfg(windows)]
fn hide_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_window(_: &mut Command) {}

#[cfg(test)]
mod hostile_repo_tests;

#[cfg(test)]
mod tests {
    use super::dedup_keep_last;

    #[test]
    fn repeated_requests_run_once_at_their_last_place() {
        let mut queue: Vec<String> = ["/a", "/b", "/a", "/c", "/b"].map(String::from).to_vec();
        dedup_keep_last(&mut queue);
        assert_eq!(queue, ["/a", "/c", "/b"]);
    }
}
