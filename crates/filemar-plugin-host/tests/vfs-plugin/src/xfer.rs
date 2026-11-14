//! 26.9: a root that takes copies – `xfer` with the scheme `memxfer` and the separator `/`, held in memory – for
//! copy and move between real folders and nodes. Its containers (`xfer-dir`) create containers and files
//! (`xfer-file`: read, write, seek, delete); the profile `xfer-plain` shows "Length", "Changed" and "Created", fields of
//! the kinds that copies carry over. Logged to `events.txt`:
//!
//! - `xfer created <chain>` for a container made with `create`;
//! - `xfer resumed <chain> <offset>` for a node written on from an offset;
//! - `xfer finished <chain> <bytes> changed=<seconds> created=<seconds>` when a node is committed, with the
//!   times its last write carried (`-` for none);
//! - `xfer discarded <chain>` and `xfer deleted <chains joined by ,>`.
//!
//! The top: `docs` with `a.txt` ("alpha\n", changed 1,600,000,000, created 1,500,000,000), `odd` (labeled
//! "x/y.txt", a name no file can have) and `part.bin` (the first MiB of [`crate::stream::byte`]). A node whose id
//! ends with `.sink` takes bytes and drops them (throughput).
//!
//! 26.10: the types have the roles of files and folders. `open` holds `note.txt` ("note\n", changed
//! 1,600,000,000), opened in other programs and written back, and `ro.txt` of the type `xfer-ro`, which can be read
//! but not written.

use crate::fs::log;
use filemar_plugin_api::{
    Address, Answer, Bytes, Children, ChildrenRequest, CreateRequest, DeleteRequest, Error, Field, FieldKind, Host,
    Node, NodeType, Profile, ReadRequest, Role, Root, StatRequest, Value, View, WriteRequest,
};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

pub const ROOT: &str = "xfer";
const DIR: &str = "xfer-dir";
const FILE: &str = "xfer-file";
const READ_ONLY: &str = "xfer-ro";
const MIB: usize = 1 << 20;

#[derive(Clone, Default)]
struct Held {
    container: bool,
    label: String,
    read_only: bool,
    bytes: Vec<u8>,
    changed: Option<i64>,
    created: Option<i64>,
}

/// The nodes by chain, and the writes not yet committed.
static TREE: Mutex<BTreeMap<Vec<String>, Held>> = Mutex::new(BTreeMap::new());
static STAGED: Mutex<BTreeMap<Vec<String>, Vec<u8>>> = Mutex::new(BTreeMap::new());

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn chain(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

pub fn register(host: &Host) -> Result<(), Error> {
    let creates = &[DIR, FILE];
    let dir = NodeType { container: true, role: Role::Folder, can_delete: true, creates, ..NodeType::default() };
    host.register_node_type(&NodeType { id: "xfer-root", label: "Transfers", ..dir })?;
    host.register_node_type(&NodeType { id: DIR, label: "Folder", ..dir })?;
    let file = NodeType { role: Role::File, can_read: true, can_write: true, can_seek: true, ..NodeType::default() };
    host.register_node_type(&NodeType { id: FILE, label: "File", can_delete: true, ..file })?;
    host.register_node_type(&NodeType { id: READ_ONLY, label: "Read-only file", can_write: false, ..file })?;
    let field = |id, title, kind| Field { id, title, kind, sort: true, ..Field::default() };
    host.register_field(&field("xfer-length", "Length", FieldKind::Length))?;
    host.register_field(&field("xfer-changed", "Changed", FieldKind::Changed))?;
    host.register_field(&field("xfer-created", "Created", FieldKind::Created))?;
    let fields = &["xfer-length", "xfer-changed", "xfer-created"];
    host.register_profile(&Profile {
        id: "xfer-plain",
        fields,
        view: Some(View::Details),
        commands: filemar_plugin_api::files::COMMANDS,
        counts: true,
        ..Profile::default()
    })?;
    let mut tree = lock(&TREE);
    tree.clear();
    tree.insert(chain(&["docs"]), Held { container: true, ..Held::default() });
    let alpha = Held {
        bytes: b"alpha\n".to_vec(),
        changed: Some(1_600_000_000),
        created: Some(1_500_000_000),
        ..Held::default()
    };
    tree.insert(chain(&["docs", "a.txt"]), alpha);
    tree.insert(chain(&["docs", "odd"]), Held { label: "x/y.txt".into(), bytes: b"odd\n".to_vec(), ..Held::default() });
    let part = (0..MIB as u64).map(crate::stream::byte).collect();
    tree.insert(chain(&["docs", "part.bin"]), Held { bytes: part, ..Held::default() });
    tree.insert(chain(&["open"]), Held { container: true, ..Held::default() });
    let note = Held { bytes: b"note\n".to_vec(), changed: Some(1_600_000_000), ..Held::default() };
    tree.insert(chain(&["open", "note.txt"]), note);
    let ro = Held { read_only: true, bytes: b"read only\n".to_vec(), ..Held::default() };
    tree.insert(chain(&["open", "ro.txt"]), ro);
    drop(tree);
    host.register_root(&Root {
        id: ROOT,
        title: "Transfers",
        scheme: "memxfer",
        separator: "/",
        node_type: "xfer-root",
        profile: "xfer-plain",
        ..Root::default()
    })
}

fn node(path: &[String], held: &Held) -> Node {
    let id = path.last().cloned().unwrap_or_default();
    let node_type = match (held.container, held.read_only) {
        (true, _) => DIR,
        (false, true) => READ_ONLY,
        (false, false) => FILE,
    };
    let length = if held.container { Value::None } else { Value::Number(held.bytes.len() as i64) };
    let time = |t: Option<i64>| t.map_or(Value::None, Value::Number);
    let label = if held.label.is_empty() { id.clone() } else { held.label.clone() };
    Node { label, ..Node::new(node_type, id) }.with([length, time(held.changed), time(held.created)])
}

pub fn children(request: &ChildrenRequest) -> Answer<Children> {
    let at = &request.node.chain;
    let tree = lock(&TREE);
    if !at.is_empty() && !tree.get(at).is_some_and(|h| h.container) {
        return Answer::Error("No such folder".into());
    }
    let inside = |c: &Vec<String>| c.len() == at.len() + 1 && c.starts_with(at);
    Answer::Now(Children::Nodes(tree.iter().filter(|(c, _)| inside(c)).map(|(c, h)| node(c, h)).collect()))
}

pub fn stat(request: &StatRequest) -> Answer<Node> {
    let at = &request.node.chain;
    if at.is_empty() {
        return Answer::Now(Node::new("xfer-root", ""));
    }
    lock(&TREE).get(at).map_or_else(|| Answer::Error("No such item".into()), |h| Answer::Now(node(at, h)))
}

pub fn read(request: &ReadRequest) -> Answer<Bytes> {
    let tree = lock(&TREE);
    let Some(held) = tree.get(&request.node.chain).filter(|h| !h.container) else {
        return Answer::Error("No such file".into());
    };
    let start = (request.offset as usize).min(held.bytes.len());
    let stop = start.saturating_add(request.length as usize).min(held.bytes.len());
    Answer::Now(Bytes { bytes: held.bytes[start..stop].to_vec(), end: stop == held.bytes.len() })
}

pub fn write(host: &Host, request: &WriteRequest<'_>) -> Answer<()> {
    let at = request.node.chain.clone();
    let name = at.join("/");
    let flags = request.flags;
    if flags.discard {
        lock(&STAGED).remove(&at);
        log(host, &format!("xfer discarded {name}"));
        return Answer::Now(());
    }
    let parent_ok = at.len() == 1 || lock(&TREE).get(&at[..at.len() - 1]).is_some_and(|h| h.container);
    if at.is_empty() || !parent_ok {
        return Answer::Error("No such folder".into());
    }
    let sink = name.ends_with(".sink");
    let mut staged = lock(&STAGED);
    if !staged.contains_key(&at) {
        let held = lock(&TREE).get(&at).map(|h| h.bytes.clone());
        if held.is_none() && !flags.create {
            return Answer::Error("No such file".into());
        }
        if !flags.truncate && request.offset > 0 {
            log(host, &format!("xfer resumed {name} {}", request.offset));
        }
        staged.insert(at.clone(), if flags.truncate || sink { Vec::new() } else { held.unwrap_or_default() });
    }
    let Some(bytes) = staged.get_mut(&at) else { return Answer::Error("No such file".into()) };
    if !sink {
        let (start, stop) = (request.offset as usize, request.offset as usize + request.bytes.len());
        if bytes.len() < stop {
            bytes.resize(stop, 0);
        }
        bytes[start..stop].copy_from_slice(request.bytes);
    }
    if !flags.finish {
        return Answer::Now(());
    }
    let bytes = staged.remove(&at).unwrap_or_default();
    let number = |i: usize| match request.values.get(i) {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    };
    let (changed, created) = (number(1), number(2));
    let shown = |t: Option<i64>| t.map_or_else(|| "-".to_owned(), |t| t.to_string());
    let length = if sink { request.offset as usize + request.bytes.len() } else { bytes.len() };
    log(host, &format!("xfer finished {name} {length} changed={} created={}", shown(changed), shown(created)));
    if !sink {
        let mut tree = lock(&TREE);
        let label = tree.get(&at).map(|h| h.label.clone()).unwrap_or_default();
        tree.insert(at, Held { label, bytes, changed, created, ..Held::default() });
    }
    Answer::Now(())
}

pub fn create(host: &Host, request: &CreateRequest<'_>) -> Answer<Address> {
    let mut at = request.container.chain.clone();
    at.push(request.name.to_owned());
    let mut tree = lock(&TREE);
    if tree.contains_key(&at) {
        return Answer::Error("An item with this name already exists.".into());
    }
    let container = request.node_type == DIR;
    tree.insert(at.clone(), Held { container, ..Held::default() });
    log(host, &format!("xfer created {}", at.join("/")));
    Answer::Now(Address { root: ROOT.to_owned(), chain: at })
}

pub fn delete(host: &Host, request: &DeleteRequest) -> Answer<()> {
    let gone: Vec<Vec<String>> = request.nodes.iter().map(|n| n.chain.clone()).collect();
    lock(&TREE).retain(|c, _| !gone.iter().any(|g| c.starts_with(g)));
    let names: Vec<String> = gone.iter().map(|c| c.join("/")).collect();
    log(host, &format!("xfer deleted {}", names.join(",")));
    Answer::Now(())
}
