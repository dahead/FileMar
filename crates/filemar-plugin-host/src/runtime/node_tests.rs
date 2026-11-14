//! API 0.9's nodes through the runtime: node types, fields and profiles (also registered again), a root that needs
//! them, paths of nodes made and read, calls that refuse nodes until their part of 0.9 is there, and jobs – which
//! answers each request takes, progress, an answer after the last one, and a request the plugin refuses.

use super::tests::{exchange, load};
use super::*;
use crate::protocol::{Answer, Ask, AskWhat, Contribution, Description, JobProgress, Profile};
use filemar_plugin_api::abi::{FmHostApi, FmPluginApi, FmStatus, SORT_BY_LABEL};
use filemar_plugin_api::{
    Address, Answer as SdkAnswer, Children, ChildrenRequest, Command, DescribeRequest, Description as SdkDescription,
    Error, Field, FieldKind, Host, Node, NodeType, Plugin, Profile as SdkProfile, Root,
};
use std::path::Path;

struct Nodes {
    host: Host,
}

/// `Err` naming `what` unless `got` is `want`.
fn expect(what: &str, got: Result<(), Error>, want: Result<(), FmStatus>) -> Result<(), String> {
    if got == want.map_err(Error) { Ok(()) } else { Err(format!("{what}: {got:?}")) }
}

impl Plugin for Nodes {
    fn load(host: Host) -> Result<Self, String> {
        let ok = Ok(());
        expect("command", host.register_command(&Command { id: "taken", title: "T", ..Default::default() }), ok)?;
        let node_type = |id, container| NodeType { id, label: "L", container, ..NodeType::default() };
        expect("table", host.register_node_type(&node_type("table", true)), ok)?;
        expect("row", host.register_node_type(&node_type("row", true)), ok)?;
        expect("row again", host.register_node_type(&node_type("row", false)), ok)?;
        expect(
            "a type under a command's id",
            host.register_node_type(&node_type("taken", false)),
            Err(FmStatus::DUPLICATE_ID),
        )?;
        let iconed = NodeType { icon: "nope", ..node_type("iconed", false) };
        expect("a type with an unknown icon", host.register_node_type(&iconed), Err(FmStatus::NOT_FOUND))?;
        let field = |id, kind| Field { id, title: "F", kind, ..Field::default() };
        expect("kind", host.register_field(&field("kind", FieldKind::Text)), ok)?;
        expect("rows", host.register_field(&field("rows", FieldKind::Number)), ok)?;
        expect(
            "a field named like the label",
            host.register_field(&field(SORT_BY_LABEL, FieldKind::Text)),
            Err(FmStatus::INVALID_ARGUMENT),
        )?;
        let profile = |id, fields, sort| SdkProfile { id, fields, sort, ..SdkProfile::default() };
        expect("profile", host.register_profile(&profile("rows-of", &["kind"], SORT_BY_LABEL)), ok)?;
        expect("again", host.register_profile(&profile("rows-of", &["kind", "rows"], "rows")), ok)?;
        expect("an id of a command", host.register_profile(&profile("taken", &[], "")), Err(FmStatus::DUPLICATE_ID))?;
        expect("an unknown field", host.register_profile(&profile("bad", &["nope"], "")), Err(FmStatus::NOT_FOUND))?;
        let unsorted = host.register_profile(&profile("bad", &["kind"], "rows"));
        expect("a sort field that is not listed", unsorted, Err(FmStatus::INVALID_ARGUMENT))?;
        let root = Root {
            id: "fs",
            title: "FS",
            scheme: "nodes",
            separator: "/",
            node_type: "table",
            profile: "rows-of",
            ..Root::default()
        };
        expect("an unknown profile", host.register_root(&Root { profile: "nope", ..root }), Err(FmStatus::NOT_FOUND))?;
        expect("an unknown type", host.register_root(&Root { node_type: "nope", ..root }), Err(FmStatus::NOT_FOUND))?;
        let leaf = host.register_root(&Root { node_type: "row", ..root });
        expect("a type that is no container", leaf, Err(FmStatus::INVALID_ARGUMENT))?;
        expect("root", host.register_root(&root), ok)?;
        let address = Address { root: "fs".into(), chain: vec!["a/b".into(), String::new(), "..".into()] };
        let path = host.node_path(&address).map_err(|e| e.to_string())?;
        if host.node_address(&path) != Some(address) || host.node_address("/real/file").is_some() {
            return Err(format!("address of {path}: {:?}", host.node_address(&path)));
        }
        let elsewhere = host.node_path(&Address::root("nope")).map(|_| ());
        expect("a path in an unknown root", elsewhere, Err(FmStatus::NOT_FOUND))?;
        expect("open of a node", host.open(&path), Err(FmStatus::UNSUPPORTED))?;
        expect("properties of a node", host.show_properties(&[&path]), Err(FmStatus::UNSUPPORTED))?;
        expect("an answer to no job", host.answer_nodes(99, &[], true), Err(FmStatus::NOT_FOUND))?;
        Ok(Nodes { host })
    }

    fn describe(&mut self, request: &DescribeRequest) -> SdkAnswer<SdkDescription> {
        let (host, job) = (&self.host, request.job);
        let description = SdkDescription { title: "T".into(), ..SdkDescription::default() };
        let checked =
            expect("nodes for a description", host.answer_nodes(job, &[], true), Err(FmStatus::INVALID_ARGUMENT))
                .and_then(|()| expect("description", host.answer_description(job, &description), Ok(())))
                .and_then(|()| {
                    expect("a second one", host.answer_description(job, &description), Err(FmStatus::NOT_FOUND))
                });
        if let Err(what) = checked {
            host.error(&what);
        }
        SdkAnswer::Later
    }

    fn children(&mut self, request: &ChildrenRequest) -> SdkAnswer<Children> {
        let (host, job) = (&self.host, request.job);
        let batch = [Node::new("row", "x").with(["k".into(), 7.into()])];
        let invalid = Err(FmStatus::INVALID_ARGUMENT);
        let description = SdkDescription::default();
        let checked = expect("progress", host.job_progress(job, Some(0.5), 1, 2, "x"), Ok(()))
            .and_then(|()| expect("batch", host.answer_nodes(job, &batch, false), Ok(())))
            .and_then(|()| expect("a description for children", host.answer_description(job, &description), invalid))
            .and_then(|()| {
                expect("a node of no type", host.answer_nodes(job, &[Node::new("nope", "y")], false), invalid)
            })
            .and_then(|()| expect("last batch", host.answer_nodes(job, &batch, true), Ok(())))
            .and_then(|()| {
                expect("progress after the end", host.job_progress(job, None, 0, 0, ""), Err(FmStatus::NOT_FOUND))
            });
        if let Err(what) = checked {
            host.error(&what);
        }
        SdkAnswer::Later
    }
}

unsafe extern "C" fn nodes_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Nodes>(host) }
}

/// The linked test plugins of this file, by library name.
pub(super) fn linked(path: &Path) -> Option<Module> {
    (path == Path::new("nodes")).then(|| Module::linked(nodes_init))
}

#[test]
fn types_profiles_paths_and_jobs_reach_filemar() {
    let storage = tempfile::tempdir().unwrap();
    let mut spec = load(1, "nodes", storage.path());
    if let ToHost::Load(spec) = &mut spec {
        spec.api_minor = filemar_plugin_api::abi::API_MINOR;
    }
    let ask = |call, what| ToHost::Ask {
        call,
        plugin: 1,
        ask: Ask { node: crate::protocol::Address::root("fs").child("a"), what },
    };
    let requests = [
        spec,
        ask(3, AskWhat::Describe),
        ask(4, AskWhat::Children { refresh: false, place: 0 }),
        ask(5, AskWhat::Resolve { text: "x".into() }),
    ];
    let sent = exchange(&requests);
    assert!(sent.contains(&FromHost::Loaded { plugin: 1, result: Ok(()) }), "{sent:?}");
    assert!(!sent.iter().any(|m| matches!(m, FromHost::Log { level: protocol::LogLevel::Error, text, .. } if !text.contains("answer of job"))), "{sent:?}");
    let profiles: Vec<&Profile> = sent
        .iter()
        .filter_map(|m| match m {
            FromHost::Contribute { contribution: Contribution::Profile(p), .. } => Some(p),
            _ => None,
        })
        .collect();
    let fields: Vec<&[String]> = profiles.iter().map(|p| p.fields.as_slice()).collect();
    assert_eq!(fields, [&["kind"][..], &["kind", "rows"][..]], "a profile registered again is sent again");
    let containers: Vec<(&str, u32)> = sent
        .iter()
        .filter_map(|m| match m {
            FromHost::Contribute { contribution: Contribution::NodeType(t), .. } => Some((t.id.as_str(), t.flags)),
            _ => None,
        })
        .collect();
    assert_eq!(containers, [("table", 1), ("row", 1), ("row", 0)]);
    for (call, taken) in [(3, true), (4, true), (5, false)] {
        assert!(sent.contains(&FromHost::Asked { call, taken }), "{call}: {sent:?}");
    }
    let answers: Vec<(u64, bool, bool)> = sent
        .iter()
        .filter_map(|m| match m {
            FromHost::JobAnswer { job, answer, done, .. } => {
                Some((*job, matches!(answer, Answer::Description(_)), *done))
            }
            _ => None,
        })
        .collect();
    assert_eq!(answers, [(3, true, true), (4, false, false), (4, false, true)]);
    let description = Description { title: "T".into(), ..Description::default() };
    let described =
        FromHost::JobAnswer { plugin: 1, job: 3, answer: Answer::Description(Box::new(description)), done: true };
    assert!(sent.contains(&described));
    let batch = sent.iter().find_map(|m| match m {
        FromHost::JobAnswer { job: 4, answer: Answer::Nodes(nodes), .. } => Some(nodes),
        _ => None,
    });
    let batch = batch.expect("a batch of nodes");
    assert_eq!((batch.id(0), batch.node_type(0), batch.is_container(0)), ("x", "row", false));
    assert_eq!((batch.value(0, 0), batch.value(0, 1)), (protocol::Value::Text("k"), protocol::Value::Number(7)));
    let progress = JobProgress { fraction: 0.5, done: 1, total: 2, item: "x".into() };
    assert!(sent.contains(&FromHost::JobProgress { plugin: 1, job: 4, progress }));
}
