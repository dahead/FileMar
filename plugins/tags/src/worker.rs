//! The plugin's thread for everything that touches files: reading the tags of a shown folder's items (their marks
//! go to filemar as the folder's data, the index learns them), and setting, renaming and deleting tags in files.
//! Folder requests that pile up are merged, and the jobs of a round read their folders once at its end – not the
//! watcher's echo of their own writes ([`crate::reread`]); dropping the worker joins the thread (the host table is
//! invalid after the plugin is dropped).

use crate::attrs;
use crate::reread::{Echoes, Reread};
use crate::shared::Shared;
use crate::store::{Seen, Store};
use filemar_plugin_api::JobShow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::Instant;

/// Above this many files a job shows its progress in the status bar.
const PROGRESS_FROM: usize = 200;

pub enum Job {
    /// Read the tags of a folder's items (`changed`: the folder watcher saw its items change; `names`: the items
    /// that changed, empty: all).
    Folder { folder: String, changed: bool, names: Vec<String> },
    /// Add `tag` to the items that lack it – or, when every item has it, remove it from all.
    Toggle { paths: Vec<String>, tag: String },
    /// Rename a tag in the files that have it.
    Rename { old: String, new: String },
    /// Remove a tag from the files that have it and forget it.
    Delete(String),
    /// Read the folders shown lately again (a tag's look changed).
    Republish,
    /// Look at the indexed items with this tag (`None`: all of them): a tag's items were listed.
    Verify(Option<String>),
    /// Read the tags of these items and show "Tags …" for them.
    Pick(Vec<String>),
}

pub struct Worker {
    tx: Option<mpsc::Sender<Job>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub fn start(shared: Arc<Shared>) -> Result<Worker, String> {
        let (tx, rx) = mpsc::channel::<Job>();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::Builder::new()
            .name("tags".into())
            .spawn(move || run(&shared, &rx, &flag))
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

fn run(shared: &Shared, rx: &mpsc::Receiver<Job>, stop: &AtomicBool) {
    let mut echoes = Echoes::default();
    while let Ok(job) = rx.recv() {
        let mut jobs = vec![job];
        jobs.extend(rx.try_iter());
        let mut reread = Reread::default();
        let mut verify: Vec<Option<String>> = Vec::new();
        for job in jobs {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            match job {
                // Merged: each folder once, after the other jobs of this round.
                Job::Folder { folder, changed, names } => {
                    if !(changed && echoes.is_echo(&folder, Instant::now())) {
                        reread.items(folder, names);
                    }
                }
                Job::Toggle { paths, tag } => crate::jobs::toggle(shared, &paths, &tag, stop, &mut reread),
                Job::Rename { old, new } => crate::jobs::rename(shared, &old, &new, stop, &mut reread),
                Job::Delete(tag) => crate::jobs::delete(shared, &tag, stop, &mut reread),
                // Merged like the folders: each tag once ("all" covers every tag).
                Job::Verify(tag) => {
                    if !verify.contains(&tag) {
                        verify.push(tag);
                    }
                }
                Job::Pick(paths) => crate::dialogs::pick(shared, paths),
                Job::Republish => shared.recent().into_iter().for_each(|f| reread.folder(f)),
            }
        }
        for folder in &reread.folders {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            publish_folder(shared, folder, stop);
        }
        for (folder, names) in &reread.names {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            publish_names(shared, folder, names, stop);
        }
        echoes.wrote(reread.written, Instant::now());
        let all = verify.contains(&None);
        for tag in verify.iter().filter(|tag| !all || tag.is_none()) {
            crate::views::verify(shared, tag.as_deref(), stop);
        }
    }
}

/// Reads the tags of `folder`'s items, hands their marks to filemar and updates the index. A folder without
/// tagged items gets no data (the "Tags" column and chip only show where tags are).
pub fn publish_folder(shared: &Shared, folder: &str, stop: &AtomicBool) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    let mut found: Vec<(String, Vec<String>)> = Vec::new();
    // Items whose attribute cannot be read keep what the index knows of them.
    let mut unread: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let path = entry.path();
        match attrs::read(&path) {
            Ok(tags) if tags.is_empty() => {}
            Ok(tags) => found.push((path.to_string_lossy().into_owned(), tags)),
            Err(_) => unread.push(path.to_string_lossy().into_owned()),
        }
    }
    let tags: Vec<&String> = found.iter().flat_map(|(_, tags)| tags).collect();
    publish(shared, folder, tags, |store| store.reconcile_folder(Path::new(folder), &found, &unread));
}

/// Reads the tags of the items `names` of `folder` only (the folder watcher named what changed), updates the
/// index and hands the folder's marks to filemar.
pub fn publish_names(shared: &Shared, folder: &str, names: &[String], stop: &AtomicBool) {
    let mut seen = Vec::with_capacity(names.len());
    for name in names {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let path = Path::new(folder).join(name);
        seen.push((path.to_string_lossy().into_owned(), crate::store::look(&path)));
    }
    let tags: Vec<&String> = seen.iter().flat_map(|(_, s)| if let Seen::Tags(t) = s { &t[..] } else { &[] }).collect();
    publish(shared, folder, tags, |store| store.learn(seen.clone()));
}

/// Defines the tags found in files, applies `update` to the index (true: it changed), saves what changed and hands
/// the marks of `folder`'s indexed items to filemar.
fn publish(shared: &Shared, folder: &str, found: Vec<&String>, update: impl FnOnce(&mut Store) -> bool) {
    let marks: Vec<(String, String)> = {
        let mut store = shared.store();
        let new = store.define_found(found);
        for tag in &new {
            shared.register_tag(tag);
        }
        let changed = update(&mut store);
        if !new.is_empty() {
            let _ = store.save_tags();
        }
        if changed || !new.is_empty() {
            let _ = store.save_index();
            shared.publish_sidebar(&store);
        }
        let mark = |name: &str| store.tag(name).map(|t| t.mark_id());
        // filemar names an item by its full path.
        store
            .folder_entries(folder)
            .flat_map(|(path, _, tags)| tags.iter().filter_map(move |t| Some((path.clone(), mark(t)?))))
            .collect()
    };
    if marks.is_empty() {
        let _ = shared.host.clear_folder_data(Some(folder));
        return;
    }
    let pairs: Vec<(&str, &str)> = marks.iter().map(|(n, m)| (n.as_str(), m.as_str())).collect();
    if let Err(e) = shared.host.set_item_marks(folder, &pairs) {
        shared.host.warn(&format!("cannot hand over the tags of {folder}: {e}"));
    }
}

/// The folders of `paths`, each once.
pub fn parents(paths: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for parent in paths.iter().filter_map(|p| Path::new(p).parent()).map(|p| p.to_string_lossy().into_owned()) {
        if !out.contains(&parent) {
            out.push(parent);
        }
    }
    out
}

/// Runs `each` for every path, with a progress in the status bar when there are many; stops when the user cancels it.
pub fn for_each_path(shared: &Shared, title: &str, paths: &[String], stop: &AtomicBool, mut each: impl FnMut(&Path)) {
    let show = JobShow { cancellable: true, status_bar: true };
    let job = if paths.len() >= PROGRESS_FROM { shared.host.job_start(title, show).unwrap_or(0) } else { 0 };
    shared.set_job(job);
    for (i, path) in paths.iter().enumerate() {
        if stop.load(Ordering::Relaxed) || shared.cancelled() {
            break;
        }
        each(&PathBuf::from(path));
        if job != 0 && i % 50 == 0 {
            let (done, total) = (i as u64, paths.len() as u64);
            let _ = shared.host.job_progress(job, Some(done as f64 / total as f64), done, total, path);
        }
    }
    shared.set_job(0);
    if job != 0 {
        let _ = shared.host.job_end(job);
    }
}
