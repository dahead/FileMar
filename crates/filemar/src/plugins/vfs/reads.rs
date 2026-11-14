//! Reads of levels of virtual file systems, shared by the lists that ask for the same level while it is read: the
//! first list starts the read ([`ProviderClient::read`]), later ones join it and get every batch delivered so far,
//! then the rest. A read is known by its level only while it runs. When the last list waiting for it leaves, the
//! plugin hears `EVENT_FOLDER_CANCELLED`.

use filemar_plugin_host::client::{CallId, ProvideRequest, ProviderClient, ReadMsg};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

struct Job {
    call: CallId,
    /// Everything delivered so far, for lists that join.
    seen: Vec<Arc<ReadMsg>>,
    waiting: Vec<(u64, Sender<Arc<ReadMsg>>)>,
}

/// Running reads by level path.
static JOBS: Mutex<Option<HashMap<String, Job>>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

fn with<R>(f: impl FnOnce(&mut HashMap<String, Job>) -> R) -> R {
    f(JOBS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new))
}

/// A list waiting for a read; dropping it leaves the read.
pub struct Subscription {
    rx: Receiver<Arc<ReadMsg>>,
    path: String,
    id: u64,
    client: ProviderClient,
}

impl Subscription {
    /// The next message; `Err(Timeout)` when none came within `wait`, `Err(Disconnected)` when the read ended
    /// without its last message (the plugin stopped).
    pub fn next(&self, wait: Duration) -> Result<Arc<ReadMsg>, RecvTimeoutError> {
        self.rx.recv_timeout(wait)
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let cancel = with(|jobs| {
            let job = jobs.get_mut(&self.path)?;
            job.waiting.retain(|(id, _)| *id != self.id);
            if !job.waiting.is_empty() {
                return None;
            }
            jobs.remove(&self.path).map(|job| job.call)
        });
        if let Some(call) = cancel {
            self.client.cancel_read(call, std::mem::take(&mut self.path));
        }
    }
}

/// Reads the level `path` of `plugin` with `request`, or joins the read of it that runs.
pub fn read(client: &ProviderClient, plugin: &str, path: &str, request: ProvideRequest) -> Subscription {
    let (tx, rx) = channel();
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let subscription = Subscription { rx, path: path.to_owned(), id, client: client.clone() };
    let joined = with(|jobs| {
        let job = jobs.get_mut(path)?;
        for msg in &job.seen {
            let _ = tx.send(msg.clone());
        }
        job.waiting.push((id, tx.clone()));
        Some(())
    });
    if joined.is_some() {
        return subscription;
    }
    let (call, answers) = client.read(plugin, request);
    with(|jobs| jobs.insert(path.to_owned(), Job { call, seen: Vec::new(), waiting: vec![(id, tx)] }));
    let path = path.to_owned();
    let spawned = std::thread::Builder::new().name("vfs-read".into()).spawn(move || forward(&path, call, &answers));
    if spawned.is_err() {
        with(|jobs| jobs.remove(subscription.path.as_str()));
    }
    subscription
}

/// Hands the read's messages to every list waiting for it until its last one.
fn forward(path: &str, call: CallId, answers: &Receiver<ReadMsg>) {
    for msg in answers {
        let last = match &msg {
            ReadMsg::Answer(answer) => !matches!(answer, Some(filemar_plugin_host::client::Provided::Pending)),
            ReadMsg::Batch { done, .. } => *done,
        };
        let msg = Arc::new(msg);
        let gone = with(|jobs| {
            let Some(job) = jobs.get_mut(path).filter(|j| j.call == call) else { return true };
            job.waiting.retain(|(_, tx)| tx.send(msg.clone()).is_ok());
            job.seen.push(msg);
            if last {
                jobs.remove(path);
            }
            last
        });
        if gone {
            return;
        }
    }
    // The plugin stopped: lists still waiting see their channel end.
    with(|jobs| {
        if jobs.get(path).is_some_and(|j| j.call == call) {
            jobs.remove(path);
        }
    });
}
