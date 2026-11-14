//! 26.8: a root whose nodes the user changes – `ops` with the scheme `memops` and the separator `/`, held in memory.
//! Every operation is logged to `events.txt` (`activated <ids> <target>`, `renamed`, `created`, `trashed`,
//! `deleted`, `copied`, `moved`, `paused`, `resumed`, `cancelled`), and every change reaches filemar through
//! `nodes_changed`:
//!
//! - node types: `ops-root` (the root: searchable, with a trash, creates shelves and cards), `shelf` (a container
//!   that can also be renamed, deleted, copied and moved), `card` (renamed, deleted, copied, moved), `tool`
//!   (activated by the plugin) and `fixed` (nothing can be done with it);
//! - the top: the shelves `a` (with the cards `a1` and `match-a`) and `b` (empty), the cards `c1` and `slow`, the
//!   tool `run` and the fixed node `keep`;
//! - a name that is taken in its container is refused ("An item with this name already exists.");
//! - deleting `slow` takes a while and reports progress on another thread: it waits while paused and stops when
//!   cancelled;
//! - the command `opsopen` opens the tool `run` with the host's `open`, which activates it;
//! - a search finds the nodes below a container whose ids contain the query, in two batches, each with its chain.

use crate::fs::log;
use filemar_plugin_api::{
    ActivateRequest, Address, Answer, Children, ChildrenRequest, Command, CreateRequest, DeleteRequest, Error, Event,
    Host, Invocation, Node, NodeChanges, NodeType, Profile, RenameRequest, ResolveRequest, Root, SearchRequest,
    StatRequest, TransferRequest,
};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

pub const ROOT: &str = "ops";
const TAKEN: &str = "An item with this name already exists.";

/// The nodes: (address chain, node type).
static TREE: Mutex<Vec<(Vec<String>, String)>> = Mutex::new(Vec::new());
/// The running delete of `slow`, and whether it is paused or cancelled.
static SLOW_JOB: AtomicU64 = AtomicU64::new(0);
static PAUSED: AtomicBool = AtomicBool::new(false);
static CANCELLED: AtomicBool = AtomicBool::new(false);

fn tree() -> std::sync::MutexGuard<'static, Vec<(Vec<String>, String)>> {
    TREE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn register(host: &Host) -> Result<(), Error> {
    let edits = NodeType { can_rename: true, can_delete: true, can_copy: true, can_move: true, ..NodeType::default() };
    let creates = &["shelf", "card"];
    let root = NodeType { container: true, can_search: true, has_trash: true, creates, ..NodeType::default() };
    host.register_node_type(&NodeType { id: "ops-root", label: "Desk", ..root })?;
    let shelf = NodeType { can_rename: true, can_delete: true, can_copy: true, can_move: true, ..root };
    host.register_node_type(&NodeType { id: "shelf", label: "Shelf", ..shelf })?;
    host.register_node_type(&NodeType { id: "card", label: "Card", ..edits })?;
    host.register_node_type(&NodeType { id: "tool", label: "Tool", can_activate: true, ..NodeType::default() })?;
    host.register_node_type(&NodeType { id: "fixed", label: "Fixed", ..NodeType::default() })?;
    host.register_profile(&Profile {
        id: "ops-plain",
        type_column: true,
        commands: filemar_plugin_api::files::COMMANDS,
        counts: true,
        ..Profile::default()
    })?;
    host.register_command(&Command { id: "opsopen", title: "VFS open node", ..Command::default() })?;
    let top = [("a", "shelf"), ("a/a1", "card"), ("a/match-a", "card"), ("b", "shelf")];
    let top = top.into_iter().chain([("c1", "card"), ("slow", "card"), ("run", "tool"), ("keep", "fixed")]);
    *tree() = top.map(|(path, t)| (path.split('/').map(str::to_owned).collect(), t.to_owned())).collect();
    host.register_root(&Root {
        id: ROOT,
        title: "Desk",
        scheme: "memops",
        separator: "/",
        node_type: "ops-root",
        profile: "ops-plain",
        ..Root::default()
    })
}

fn path(host: &Host, chain: &[String]) -> String {
    host.node_path(&Address { root: ROOT.to_owned(), chain: chain.to_vec() }).unwrap_or_default()
}

fn node(chain: &[String], node_type: &str) -> Node {
    Node::new(node_type, chain.last().cloned().unwrap_or_default())
}

/// The type of the node `chain`; the root's for none.
fn type_of(chain: &[String]) -> Option<String> {
    if chain.is_empty() {
        return Some("ops-root".to_owned());
    }
    tree().iter().find(|(c, _)| c == chain).map(|(_, t)| t.clone())
}

pub fn children(request: &ChildrenRequest) -> Answer<Children> {
    let chain = &request.node.chain;
    if type_of(chain).is_none() {
        return Answer::Error("No such shelf".into());
    }
    let nodes = tree()
        .iter()
        .filter(|(c, _)| c.len() == chain.len() + 1 && c.starts_with(chain))
        .map(|(c, t)| node(c, t))
        .collect();
    Answer::Now(Children::Nodes(nodes))
}

pub fn stat(request: &StatRequest) -> Answer<Node> {
    match type_of(&request.node.chain) {
        Some(t) => Answer::Now(node(&request.node.chain, &t)),
        None => Answer::Error("No such item".into()),
    }
}

/// `memops://a/b`, or relative to the shown container.
pub fn resolve(request: &ResolveRequest<'_>) -> Answer<Address> {
    let (mut chain, rest) = match request.text.strip_prefix("memops://") {
        Some(rest) => (Vec::new(), rest),
        None => (request.base.chain.clone(), request.text),
    };
    chain.extend(rest.split('/').filter(|p| !p.is_empty()).map(str::to_owned));
    match type_of(&chain) {
        Some(_) => Answer::Now(Address { root: ROOT.to_owned(), chain }),
        None => Answer::Error("No such item".into()),
    }
}

pub fn activate(host: &Host, request: &ActivateRequest) -> Answer<()> {
    let ids: Vec<String> = request.nodes.iter().map(|n| n.chain.join("/")).collect();
    log(host, &format!("activated {} {:?}", ids.join(","), request.target));
    Answer::Now(())
}

/// Says `added` and `removed` (chains) to filemar, each in its container.
fn changed(host: &Host, added: &[(Vec<String>, String)], removed: &[Vec<String>]) {
    let mut containers: Vec<Vec<String>> = added.iter().map(|(c, _)| c[..c.len() - 1].to_vec()).collect();
    containers.extend(removed.iter().map(|c| c[..c.len() - 1].to_vec()));
    containers.sort();
    containers.dedup();
    for container in containers {
        let inside = |c: &Vec<String>| c.len() == container.len() + 1 && c.starts_with(&container);
        let new: Vec<Node> = added.iter().filter(|(c, _)| inside(c)).map(|(c, t)| node(c, t)).collect();
        let gone: Vec<String> = removed.iter().filter(|c| inside(c)).map(|c| path(host, c)).collect();
        let gone: Vec<&str> = gone.iter().map(String::as_str).collect();
        let changes = NodeChanges { added: &new, changed: &[], removed: &gone };
        if let Err(e) = host.nodes_changed(&path(host, &container), &changes) {
            log(host, &format!("changes failed: {e}"));
        }
    }
}

/// Moves the node `from` with everything below it to `to`, or copies it there; the new top node.
fn place(from: &[String], to: Vec<String>, moving: bool) -> Vec<(Vec<String>, String)> {
    let mut tree = tree();
    let below: Vec<(Vec<String>, String)> = tree.iter().filter(|(c, _)| c.starts_with(from)).cloned().collect();
    if moving {
        tree.retain(|(c, _)| !c.starts_with(from));
    }
    let placed: Vec<(Vec<String>, String)> = below
        .into_iter()
        .map(|(c, t)| {
            let mut chain = to.clone();
            chain.extend_from_slice(&c[from.len()..]);
            (chain, t)
        })
        .collect();
    tree.extend(placed.iter().cloned());
    placed.into_iter().filter(|(c, _)| c.len() == to.len()).collect()
}

fn taken(chain: &[String]) -> bool {
    tree().iter().any(|(c, _)| c == chain)
}

pub fn rename(host: &Host, request: &RenameRequest<'_>) -> Answer<Address> {
    let from = request.node.chain.clone();
    let mut to = from.clone();
    to.pop();
    to.push(request.name.to_owned());
    if taken(&to) {
        return Answer::Error(TAKEN.into());
    }
    let added = place(&from, to.clone(), true);
    log(host, &format!("renamed {} {}", from.join("/"), to.join("/")));
    changed(host, &added, &[from]);
    Answer::Now(Address { root: ROOT.to_owned(), chain: to })
}

pub fn create(host: &Host, request: &CreateRequest<'_>) -> Answer<Address> {
    let mut chain = request.container.chain.clone();
    chain.push(request.name.to_owned());
    if taken(&chain) {
        return Answer::Error(TAKEN.into());
    }
    let added = vec![(chain.clone(), request.node_type.to_owned())];
    tree().extend(added.iter().cloned());
    log(host, &format!("created {} {}", request.node_type, chain.join("/")));
    changed(host, &added, &[]);
    Answer::Now(Address { root: ROOT.to_owned(), chain })
}

pub fn delete(host: &Host, request: &DeleteRequest) -> Answer<()> {
    let chains: Vec<Vec<String>> = request.nodes.iter().map(|n| n.chain.clone()).collect();
    let word = if request.trash { "trashed" } else { "deleted" };
    let remove = move |host: &Host| {
        tree().retain(|(c, _)| !chains.iter().any(|gone| c.starts_with(gone)));
        let ids: Vec<String> = chains.iter().map(|c| c.join("/")).collect();
        log(host, &format!("{word} {}", ids.join(",")));
        changed(host, &[], &chains);
    };
    if !request.nodes.iter().any(|n| n.chain.last().map(String::as_str) == Some("slow")) {
        remove(host);
        return Answer::Now(());
    }
    // The slow one: progress from another thread, waiting while paused.
    let (host, job) = (*host, request.job);
    SLOW_JOB.store(job, Ordering::Relaxed);
    PAUSED.store(false, Ordering::Relaxed);
    CANCELLED.store(false, Ordering::Relaxed);
    std::thread::spawn(move || {
        let mut step: u32 = 0;
        while step < 20 {
            if CANCELLED.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
            if PAUSED.load(Ordering::Relaxed) {
                continue;
            }
            step += 1;
            let _ = host.job_progress(job, Some(f64::from(step) / 20.0), u64::from(step), 20, "slow");
        }
        remove(&host);
        let _ = host.answer_done(job);
    });
    Answer::Later
}

pub fn transfer(host: &Host, request: &TransferRequest) -> Answer<()> {
    let target = &request.target.chain;
    let mut added = Vec::new();
    let mut removed = Vec::new();
    for source in &request.sources {
        let from = source.chain.clone();
        let mut to = target.clone();
        to.push(from.last().cloned().unwrap_or_default());
        if taken(&to) {
            return Answer::Error(TAKEN.into());
        }
        added.extend(place(&from, to, request.moving));
        if request.moving {
            removed.push(from);
        }
    }
    let ids: Vec<String> = request.sources.iter().map(|s| s.chain.join("/")).collect();
    let word = if request.moving { "moved" } else { "copied" };
    log(host, &format!("{word} {} to {}", ids.join(","), target.join("/")));
    changed(host, &added, &removed);
    Answer::Now(())
}

pub fn search(host: &Host, request: &SearchRequest<'_>) -> Answer<Vec<Node>> {
    let base = &request.node.chain;
    let found: Vec<Node> = tree()
        .iter()
        .filter(|(c, _)| c.len() > base.len() && c.starts_with(base))
        .filter(|(c, _)| c.last().is_some_and(|id| id.contains(request.query)))
        .map(|(c, t)| Node { chain: c[base.len()..c.len() - 1].to_vec(), ..node(c, t) })
        .collect();
    let (host, job) = (*host, request.job);
    std::thread::spawn(move || {
        let (first, rest) = found.split_at(found.len().min(1));
        let _ = host.answer_nodes(job, first, false);
        std::thread::sleep(Duration::from_millis(50));
        let _ = host.answer_nodes(job, rest, true);
    });
    Answer::Later
}

/// The fixture's command of this root; true when `invocation` is it.
pub fn invoke(host: &Host, invocation: &Invocation<'_>) -> bool {
    if invocation.command() != "opsopen" {
        return false;
    }
    if let Err(e) = host.open(&path(host, &["run".to_owned()])) {
        log(host, &format!("open failed: {e}"));
    }
    true
}

/// The events of the slow delete; true when `event` was one.
pub fn event(host: &Host, event: &Event<'_>) -> bool {
    let slow = SLOW_JOB.load(Ordering::Relaxed);
    let (word, flag, on) = match event {
        Event::JobPaused { job } if *job == slow => ("paused", &PAUSED, true),
        Event::JobResumed { job } if *job == slow => ("resumed", &PAUSED, false),
        Event::JobCancelled { job } if *job == slow => ("cancelled", &CANCELLED, true),
        _ => return false,
    };
    flag.store(on, Ordering::Relaxed);
    log(host, &format!("{word} delete"));
    true
}
