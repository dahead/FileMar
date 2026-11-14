//! Requests to plugins about their nodes ([`Ask`]). The children of a container are read once for all the lists
//! that ask for them while they are read: the first list starts the job ([`ProviderClient::job`]), later ones join
//! it and get every answer delivered so far, then the rest (progress only as it comes). A read is known by its
//! container only while it runs. When the last list waiting for it leaves, the plugin hears `EVENT_JOB_CANCELLED`.
//! [`ask`] runs a job with one answer (a description, an address).

use filemar_plugin_host::client::{Address, Answer, Ask, AskWhat, CallId, JobControl, JobMsg, ProviderClient};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

struct Job {
    call: CallId,
    /// Everything delivered so far, for lists that join.
    seen: Vec<Arc<JobMsg>>,
    waiting: Vec<(u64, Sender<Arc<JobMsg>>)>,
}

/// Running reads by level path.
static JOBS: Mutex<Option<HashMap<String, Job>>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

fn with<R>(f: impl FnOnce(&mut HashMap<String, Job>) -> R) -> R {
    f(JOBS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new))
}

/// A list waiting for a read; dropping it leaves the read.
pub struct Subscription {
    rx: Receiver<Arc<JobMsg>>,
    path: String,
    id: u64,
    client: ProviderClient,
}

impl Subscription {
    /// The next message; `Err(Timeout)` when none came within `wait`, `Err(Disconnected)` when the read ended
    /// without its last message (the plugin stopped).
    pub fn next(&self, wait: Duration) -> Result<Arc<JobMsg>, RecvTimeoutError> {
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
            self.client.control_job(call, JobControl::Cancel);
        }
    }
}

/// The plugin of the node `path` and the request `what` about it; `None` when `path` names no node.
pub fn about(path: &std::path::Path, what: AskWhat) -> Option<(&str, Ask)> {
    let node = filemar_core::virtual_folder::vfs_level(path)?;
    let chain = filemar_core::chain::segment_list(node.argument);
    Some((node.plugin, Ask { node: Address { root: node.folder.to_owned(), chain }, what }))
}

/// What a running read is known by: its container, for another place than a list that place (a plugin may
/// answer each place differently), and for a search its query.
fn read_key(path: &str, ask: &Ask) -> String {
    match &ask.what {
        AskWhat::Children { place, .. } if *place != filemar_plugin_api::abi::PLACE_LIST => format!("{path}\0{place}"),
        AskWhat::Search { query } => format!("{path}\0?{query}"),
        _ => path.to_owned(),
    }
}

/// Reads the children of the container `path` of `plugin` with `ask`, or joins the read of them that runs.
pub fn read(client: &ProviderClient, plugin: &str, path: &str, ask: Ask) -> Subscription {
    let key = read_key(path, &ask);
    let path = key.as_str();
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
    let (call, answers) = client.job(plugin, ask);
    with(|jobs| jobs.insert(path.to_owned(), Job { call, seen: Vec::new(), waiting: vec![(id, tx)] }));
    let path = path.to_owned();
    let spawned = std::thread::Builder::new().name("vfs-read".into()).spawn(move || forward(&path, call, &answers));
    if spawned.is_err() {
        with(|jobs| jobs.remove(subscription.path.as_str()));
    }
    subscription
}

/// Hands the read's messages to every list waiting for it until its last one.
fn forward(path: &str, call: CallId, answers: &Receiver<JobMsg>) {
    for msg in answers {
        let last = match &msg {
            JobMsg::Answer { done, .. } => *done,
            JobMsg::Progress(_) => false,
        };
        let progress = matches!(msg, JobMsg::Progress(_));
        let msg = Arc::new(msg);
        let gone = with(|jobs| {
            let Some(job) = jobs.get_mut(path).filter(|j| j.call == call) else { return true };
            job.waiting.retain(|(_, tx)| tx.send(msg.clone()).is_ok());
            if !progress {
                job.seen.push(msg);
            }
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

/// How often a waiting [`ask`] looks whether its caller left.
const POLL: Duration = Duration::from_millis(50);

/// Runs a job of `plugin` that has one answer and waits for it – as long as the plugin needs (it may show a
/// password form first): call it from a worker. `Ok(None)`: the plugin does not answer such requests; `Err`: it
/// does not run, stopped, or `stop` became true (the plugin hears `EVENT_JOB_CANCELLED`).
pub fn ask(client: &ProviderClient, plugin: &str, ask: Ask, stop: &dyn Fn() -> bool) -> Result<Option<Answer>, ()> {
    let (call, answers) = client.job(plugin, ask);
    // A long wait shows in the status bar, where the user can give it up.
    let waiting = super::super::waits::Wait::new(plugin);
    loop {
        if stop() || waiting.given_up() {
            client.control_job(call, JobControl::Cancel);
            return Err(());
        }
        match answers.recv_timeout(POLL) {
            Ok(JobMsg::Answer { answer, .. }) => return Ok(answer),
            Ok(JobMsg::Progress(progress)) => waiting.progress(&progress),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(()),
        }
    }
}
