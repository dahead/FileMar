//! 26.2 / 26.3 / 26.5: an in-memory hierarchy of files, the root `mem` with the scheme `memfs` and the separator
//! `/`, whose children filemar keeps (`cache`). Its nodes are files and folders of the SDK's file set, with a
//! field "Kind" of the plugin's own. Every request is logged to `events.txt` in the plugin's storage folder –
//! `asked <chain joined by |>` for children, `described <chain>` for descriptions –, and so are a cancelled read
//! of `slow`, released containers and the message's button:
//!
//! - the top: `docs`, `slow`, `offline`, `dup`, `big`, `odd`, `flat`, `watch`, `data`, `tape` (folders),
//!   `readme.txt` (12 bytes, dated), `nosize` (no size, no times), `.hidden` (hidden); the profile `plain`: Size,
//!   Date modified and "Kind", shown as details;
//! - `docs` (titled "Documents", status "3 documents", `b.md` selected on a visit; the profile `docs`: as `plain`
//!   plus "Target", a field of the kind path): `a.txt` (described with the address `mem:docs>a.txt`), `b.md` and
//!   `real`, a folder that stands for the storage folder;
//! - `slow`: described and listed later from threads: 3 nodes after 300 ms, progress (3 of 5, "s3"), 2 more
//!   after another 300 ms;
//! - `offline`: the message "Not connected" with the button of the command `connect`;
//! - `dup`: names the id `x` twice; `big`: 100,000 files; `odd`: folders with the ids "", ".", ".." and "a/b",
//!   each titled `in "<id>"` with one file;
//! - `flat` (profile `flat`: Location and Kind; sorted by the label, descending): `top.txt` as a child, `deep.txt`
//!   in the chain `docs`, and the folder `x` in the chain `odd`, `a/b`, whose children are `found`;
//! - `watch` (profile `watch`: no fields; status "v1"): `w1`, `w2`;
//! - typed addresses: `memfs://a/b` from the top, else relative to the shown container (`..` up, `.` stays).
//!
//! Commands: `touch` changes the top through `nodes_changed` (adds `new.txt`, `readme.txt` grows to 99 bytes,
//! `nosize` goes); `held` writes the held containers to `held.txt`; `describe` changes the description of `watch`
//! (titled "Watched", status "v2", `w2` selected); `reprofile` registers the profile `watch` again with Size;
//! `where` writes what the focused item's path names to `address.txt` (`<root>:<chain joined by |>`, or `real`).

use filemar_plugin_api::files::{self, FILE, FOLDER as DIR, MODIFIED, SIZE};
use filemar_plugin_api::{
    Address, Answer, Children, ChildrenRequest, Command, DescribeRequest, Description, Event, Field, FieldKind, Host,
    Invocation, Node, NodeChanges, Profile, ResolveRequest, Root, Value, View,
};
use std::io::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub const ROOT: &str = "mem";
const EVENTS: &str = "events.txt";
const HELD: &str = "held.txt";
const ADDRESS: &str = "address.txt";

/// The job of the running read of `slow` (0: none).
static SLOW_JOB: AtomicU64 = AtomicU64::new(0);

pub fn register(host: &Host) -> Result<(), filemar_plugin_api::Error> {
    files::register(host, files::Contents::default(), files::Edits::default())?;
    host.register_field(&Field { id: "kind", title: "Kind", sort: true, ..Field::default() })?;
    host.register_field(&Field { id: "target", title: "Target", kind: FieldKind::Path, ..Field::default() })?;
    let commands = [
        ("connect", "Connect"),
        ("touch", "VFS touch"),
        ("held", "VFS held"),
        ("describe", "VFS describe"),
        ("reprofile", "VFS reprofile"),
        ("where", "VFS where"),
        ("hostread", "VFS host read"),
    ];
    for (id, title) in commands {
        host.register_command(&Command { id, title, ..Command::default() })?;
    }
    let plain = [SIZE, MODIFIED, "kind"];
    host.register_profile(&Profile {
        id: "plain",
        fields: &plain,
        view: Some(View::Details),
        commands: filemar_plugin_api::files::COMMANDS,
        counts: true,
        ..Profile::default()
    })?;
    host.register_profile(&Profile {
        id: "docs",
        fields: &[SIZE, MODIFIED, "kind", "target"],
        commands: filemar_plugin_api::files::COMMANDS,
        counts: true,
        ..Profile::default()
    })?;
    host.register_profile(&Profile {
        id: "flat",
        fields: &["kind"],
        sort: filemar_plugin_api::abi::SORT_BY_LABEL,
        descending: true,
        location_column: true,
        commands: filemar_plugin_api::files::COMMANDS,
        counts: true,
        ..Profile::default()
    })?;
    host.register_profile(&Profile {
        id: "watch",
        commands: filemar_plugin_api::files::COMMANDS,
        counts: true,
        ..Profile::default()
    })?;
    host.register_root(&Root {
        id: ROOT,
        title: "Memory",
        scheme: "memfs",
        separator: "/",
        node_type: DIR,
        profile: "plain",
        cache: true,
        ..Root::default()
    })
}

/// Appends a line to `events.txt`.
pub fn log(host: &Host, line: &str) {
    let path = host.storage_dir().join(EVENTS);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

/// The path of the node `chain` of the root.
pub fn path(host: &Host, chain: &[&str]) -> String {
    let address = Address { root: ROOT.to_owned(), chain: chain.iter().map(|id| (*id).to_owned()).collect() };
    host.node_path(&address).unwrap_or_default()
}

pub fn invoke(host: &Host, invocation: &Invocation<'_>) -> bool {
    match invocation.command() {
        "connect" => log(host, "connected"),
        "hostread" => crate::stream::host_read(host),
        "touch" => touch(host),
        "held" => {
            let held = host.held_nodes().unwrap_or_default();
            let _ = std::fs::write(host.storage_dir().join(HELD), held.join("\n"));
        }
        "describe" => describe_watch(host),
        "reprofile" => {
            let _ = host.register_profile(&Profile {
                id: "watch",
                fields: &[SIZE],
                commands: filemar_plugin_api::files::COMMANDS,
                counts: true,
                ..Profile::default()
            });
        }
        "where" => {
            let text = match invocation.focused().and_then(|path| host.node_address(path)) {
                Some(address) => format!("{}:{}", address.root, address.chain.join("|")),
                None => "real".to_owned(),
            };
            let _ = std::fs::write(host.storage_dir().join(ADDRESS), text);
        }
        _ => return false,
    }
    true
}

pub fn event(host: &Host, event: &Event<'_>) {
    match event {
        Event::JobCancelled { job } if *job == SLOW_JOB.load(Ordering::Relaxed) => log(host, "cancelled slow"),
        Event::JobCancelled { job } => crate::stream::cancelled(host, *job),
        Event::NodeReleased { path } => log(host, &format!("released {path}")),
        _ => {}
    }
}

/// A file with the values of the profile `plain`: size, date modified, kind.
fn file(id: &str, size: Option<u64>, kind: &str) -> Node {
    let dated = size.map_or(Value::None, |_| files::time(1_700_000_000));
    Node::new(FILE, id).with([size.map_or(Value::None, files::size), dated, kind.into()])
}

/// A folder with the values of the profile `plain`.
fn folder(id: &str, label: &str) -> Node {
    Node { label: label.into(), ..Node::new(DIR, id).with([Value::None, Value::None, "folder".into()]) }
}

fn top() -> Vec<Node> {
    let folders = ["docs", "slow", "offline", "dup", "big", "odd", "flat", "watch", "data", "tape"];
    let mut v: Vec<Node> = folders.iter().map(|id| folder(id, "")).collect();
    v.push(file("readme.txt", Some(12), "text"));
    v.push(file("nosize", None, "unknown"));
    v.push(Node { hidden: true, ..file(".hidden", Some(1), "text") });
    v
}

fn ids(chain: &[String]) -> Vec<&str> {
    chain.iter().map(String::as_str).collect()
}

/// What a node says about itself.
pub fn describe(host: &Host, request: &DescribeRequest) -> Answer<Description> {
    let chain = ids(&request.node.chain);
    log(host, &format!("described {}", chain.join("|")));
    let titled = |title: &str| Description { title: title.into(), ..Description::default() };
    Answer::Now(match chain.as_slice() {
        ["docs"] => Description {
            status: "3 documents".into(),
            profile: "docs".into(),
            selected: vec![path(host, &["docs", "b.md"])],
            ..titled("Documents")
        },
        ["docs", "a.txt"] => Description { address: "mem:docs>a.txt".into(), ..Description::default() },
        ["slow"] => {
            // A description may come later too.
            let (host, job) = (*host, request.job);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                let _ = host.answer_description(job, &titled("Slow"));
            });
            return Answer::Later;
        }
        ["odd", id] => titled(&format!("in {id:?}")),
        ["flat"] => Description { profile: "flat".into(), ..Description::default() },
        ["watch"] => Description { profile: "watch".into(), status: "v1".into(), ..Description::default() },
        // Nothing: every field at its default.
        other => {
            Description { profile: crate::stream::profile(other).unwrap_or_default().into(), ..Description::default() }
        }
    })
}

/// The children of a container.
pub fn children(host: &Host, request: &ChildrenRequest) -> Answer<Children> {
    let chain = ids(&request.node.chain);
    log(host, &format!("asked {}", chain.join("|")));
    let kind = |id: &str, kind: &str| Node::new(FILE, id).with([kind.into()]);
    Answer::Now(Children::Nodes(match chain.as_slice() {
        [] => top(),
        ["docs"] => {
            let real = host.storage_dir().to_string_lossy().into_owned();
            let mut target = folder("real", "");
            target.values.push(real.into());
            vec![file("a.txt", Some(3), "text"), file("b.md", Some(5), "markdown"), target]
        }
        ["slow"] => {
            let (host, job) = (*host, request.job);
            SLOW_JOB.store(job, Ordering::Relaxed);
            std::thread::spawn(move || {
                let batch = |range: std::ops::RangeInclusive<u64>| -> Vec<Node> {
                    range.map(|i| file(&format!("s{i}"), Some(i), "slow")).collect()
                };
                std::thread::sleep(Duration::from_millis(300));
                let _ = host.answer_nodes(job, &batch(1..=3), false);
                let _ = host.job_progress(job, Some(0.6), 3, 5, "s3");
                std::thread::sleep(Duration::from_millis(300));
                let _ = host.answer_nodes(job, &batch(4..=5), true);
            });
            return Answer::Later;
        }
        ["offline"] => {
            return Answer::Now(Children::Message { text: "Not connected".into(), command: "connect".into() });
        }
        ["dup"] => vec![file("x", None, ""), file("y", None, ""), file("x", None, "")],
        ["big"] => (0..100_000).map(|i| file(&format!("item-{i:06}.dat"), Some(i), "big")).collect(),
        ["odd"] => {
            let odd = [("", "(empty)"), (".", "dot"), ("..", "dotdot"), ("a/b", "a/b")];
            odd.iter().map(|(id, label)| folder(id, label)).collect()
        }
        ["odd", _] => vec![file("inside", Some(1), "text")],
        ["flat"] => vec![
            kind("top.txt", "text"),
            Node { chain: vec!["docs".into()], ..kind("deep.txt", "text") },
            Node { chain: vec!["odd".into(), "a/b".into()], ..Node::new(DIR, "x").with(["folder".into()]) },
        ],
        ["flat", "odd", "a/b", "x"] => vec![file("found", Some(1), "text")],
        ["watch"] => vec![Node::new(FILE, "w1").with([files::size(1)]), Node::new(FILE, "w2").with([files::size(2)])],
        other => match crate::stream::children(other) {
            Some(nodes) => nodes,
            None => return Answer::Error("No such folder".into()),
        },
    }))
}

/// A typed address: `memfs://a/b` from the top, else relative to the shown container.
pub fn resolve(request: &ResolveRequest<'_>) -> Answer<Address> {
    let (mut chain, rest): (Vec<String>, &str) = match request.text.strip_prefix("memfs://") {
        Some(rest) => (Vec::new(), rest),
        None => (request.base.chain.clone(), request.text),
    };
    for part in rest.split('/').filter(|p| !p.is_empty()) {
        match part {
            "." => {}
            ".." => {
                if chain.pop().is_none() {
                    return Answer::Error("There is nothing above the top.".into());
                }
            }
            part => chain.push(part.to_owned()),
        }
    }
    Answer::Now(Address { root: ROOT.to_owned(), chain })
}

/// Changes the top in place.
fn touch(host: &Host) {
    let added = [file("new.txt", Some(7), "text")];
    let changed = [file("readme.txt", Some(99), "text")];
    let gone = path(host, &["nosize"]);
    let changes = NodeChanges { added: &added, changed: &changed, removed: &[&gone] };
    if let Err(e) = host.nodes_changed(&path(host, &[]), &changes) {
        log(host, &format!("touch failed: {e}"));
    }
}

/// Describes the container `watch` anew.
fn describe_watch(host: &Host) {
    let description = Description {
        title: "Watched".into(),
        status: "v2".into(),
        profile: "watch".into(),
        selected: vec![path(host, &["watch", "w2"])],
        ..Description::default()
    };
    if let Err(e) = host.description_changed(&path(host, &["watch"]), &description) {
        log(host, &format!("describe failed: {e}"));
    }
}
