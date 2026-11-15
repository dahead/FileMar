//! The plugin's thread: reads the media facts of the folders filemar shows and hands them over as cell texts. The
//! newest request goes first; a folder being read gives way when another one is asked for (what it read so far is
//! kept, so it continues quickly later). A large folder's cells go to filemar in parts while it is read. Dropping
//! the worker stops and joins the thread (the host table is invalid after the plugin is dropped).

use crate::scan::{self, Cache, Cells};
use filemar_plugin_api::{Host, Value};
use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Cells read so far go to filemar this often while a folder is read.
const PART_INTERVAL: Duration = Duration::from_millis(300);
/// New requests are looked for after this many media files.
const CHECK_EVERY: usize = 32;

/// Read `folder` again: the items `names` only, or (`None`) all of them.
pub struct Job {
    pub folder: String,
    pub names: Option<Vec<String>>,
}

pub struct Worker {
    tx: Option<mpsc::Sender<Job>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub fn start(host: Host) -> Result<Worker, String> {
        let (tx, rx) = mpsc::channel::<Job>();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::Builder::new()
            .name("media-columns".into())
            .spawn(move || Reader { host, rx, stop: flag, cache: Cache::default(), sent: HashSet::new() }.run())
            .map_err(|e| e.to_string())?;
        Ok(Worker { tx: Some(tx), stop, thread: Some(thread) })
    }

    pub fn send(&self, job: Job) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(job);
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

struct Reader {
    host: Host,
    rx: mpsc::Receiver<Job>,
    stop: Arc<AtomicBool>,
    cache: Cache,
    /// Folders filemar has cells for.
    sent: HashSet<String>,
}

/// Puts `job` first; a request for a folder already waiting merges with it (reading all items wins).
fn merge(pending: &mut VecDeque<Job>, mut job: Job) {
    if let Some(i) = pending.iter().position(|j| j.folder == job.folder) {
        let old = pending.remove(i).map(|j| j.names);
        job.names = match (old.flatten(), job.names) {
            (Some(mut a), Some(b)) => {
                a.extend(b.into_iter().filter(|n| !a.contains(n)).collect::<Vec<_>>());
                Some(a)
            }
            _ => None,
        };
    }
    pending.push_front(job);
}

impl Reader {
    fn run(mut self) {
        let mut pending: VecDeque<Job> = VecDeque::new();
        loop {
            if pending.is_empty() {
                match self.rx.recv() {
                    Ok(job) => merge(&mut pending, job),
                    Err(_) => return,
                }
            }
            while let Ok(job) = self.rx.try_recv() {
                merge(&mut pending, job);
            }
            let Some(job) = pending.pop_front() else { continue };
            if self.stop.load(Ordering::Relaxed) {
                return;
            }
            let mut cells = self.cache.take(&job.folder);
            // Names alone only for a folder read before; its other cells are still right.
            let done = match job.names {
                Some(names) if self.sent.contains(&job.folder) || !cells.is_empty() => {
                    for name in &names {
                        scan::update(&mut cells, Path::new(&job.folder), name, None);
                    }
                    true
                }
                _ => self.read_folder(&job.folder, &mut cells, &mut pending),
            };
            if done {
                self.publish(&job.folder, &cells);
            } else if !self.stop.load(Ordering::Relaxed) && !pending.iter().any(|j| j.folder == job.folder) {
                // Gave way to a newer request: continue after it.
                pending.push_back(Job { folder: job.folder.clone(), names: None });
            }
            self.cache.put(job.folder, cells);
        }
    }

    /// Reads every media file of `folder` into `cells`; false when it stopped early because a newer request came
    /// (it is added to `pending`) or the plugin unloads.
    fn read_folder(&mut self, folder: &str, cells: &mut Cells, pending: &mut VecDeque<Job>) -> bool {
        let Ok(entries) = std::fs::read_dir(folder) else {
            cells.clear();
            return true;
        };
        let mut seen: HashSet<String> = HashSet::new();
        let mut last_part = Instant::now();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if scan::media_extension(name).is_none() {
                continue;
            }
            scan::update(cells, Path::new(folder), name, entry.metadata().ok());
            seen.insert(name.to_owned());
            if seen.len().is_multiple_of(CHECK_EVERY) {
                if self.stop.load(Ordering::Relaxed) {
                    return false;
                }
                if let Ok(job) = self.rx.try_recv() {
                    merge(pending, job);
                    while let Ok(job) = self.rx.try_recv() {
                        merge(pending, job);
                    }
                    return false;
                }
                if last_part.elapsed() >= PART_INTERVAL {
                    self.publish(folder, cells);
                    last_part = Instant::now();
                }
            }
        }
        cells.retain(|name, _| seen.contains(name));
        true
    }

    /// Hands the cells of `folder` to filemar; a folder without media facts gets no data (the columns only show
    /// where there are facts), and loses what it had.
    fn publish(&mut self, folder: &str, cells: &Cells) {
        let [dimensions, durations] = scan::values(Path::new(folder), cells);
        if dimensions.is_empty() && durations.is_empty() {
            if self.sent.remove(folder) {
                let _ = self.host.clear_folder_data(Some(folder));
            }
            return;
        }
        let sent = self
            .host
            .set_item_values(folder, crate::DIMENSIONS, &borrow(&dimensions))
            .and_then(|()| self.host.set_item_values(folder, crate::DURATION, &borrow(&durations)));
        match sent {
            Ok(()) => {
                self.sent.insert(folder.to_owned());
            }
            Err(e) => self.host.warn(&format!("cannot hand over the media facts of {folder}: {e}")),
        }
    }
}

/// `(full path, text)` pairs as the values of a field.
fn borrow<'a>(texts: &'a [(String, &str)]) -> Vec<(&'a str, Value)> {
    texts.iter().map(|(path, text)| (path.as_str(), Value::from(*text))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(folder: &str, names: Option<&[&str]>) -> Job {
        Job { folder: folder.into(), names: names.map(|n| n.iter().map(|s| s.to_string()).collect()) }
    }

    #[test]
    fn newest_first_and_merged() {
        let mut pending = VecDeque::new();
        merge(&mut pending, job("/a", Some(&["x"])));
        merge(&mut pending, job("/b", None));
        merge(&mut pending, job("/a", Some(&["y", "x"])));
        assert_eq!(pending.iter().map(|j| j.folder.as_str()).collect::<Vec<_>>(), ["/a", "/b"]);
        assert_eq!(pending[0].names, Some(vec!["x".to_string(), "y".to_string()]));
        merge(&mut pending, job("/b", Some(&["z"])));
        assert_eq!(pending[0].names, None);
    }
}
