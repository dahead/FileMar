//! API 0.9's streams through the runtime: a node type's capabilities reach filemar; one node, a read and a write
//! reach the plugin with their node, offset, length, bytes and flags and their answers come back – also a read
//! answered with the wrong kind first –; a plugin reads a real file with `read`, and one of its own nodes from its
//! own call fails at once.

use super::tests::{exchange, load};
use super::*;
use crate::protocol::{Answer, Ask, AskWhat, Contribution, OwnedValue, Value};
use filemar_plugin_api::abi::{CAN_READ, CAN_SEEK, FmHostApi, FmPluginApi, FmStatus, WRITE_CREATE, WRITE_FINISH};
use filemar_plugin_api::{
    Address, Answer as SdkAnswer, Bytes, Error, Host, Node, NodeType, Plugin, Profile as SdkProfile, ReadRequest, Root,
    StatRequest, WriteRequest,
};
use std::path::Path;

struct Streams {
    host: Host,
}

impl Plugin for Streams {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: Error| e.to_string();
        host.register_node_type(&NodeType { id: "box", label: "Box", container: true, ..Default::default() })
            .map_err(e)?;
        let blob = NodeType { id: "blob", label: "Blob", can_read: true, can_seek: true, ..Default::default() };
        host.register_node_type(&blob).map_err(e)?;
        host.register_profile(&SdkProfile { id: "plain", ..Default::default() }).map_err(e)?;
        let root = Root {
            id: "fs",
            title: "FS",
            scheme: "streams",
            separator: "/",
            node_type: "box",
            profile: "plain",
            ..Default::default()
        };
        host.register_root(&root).map_err(e)?;
        let file = host.storage_dir().join("real.bin");
        std::fs::write(&file, b"0123456789").map_err(|e| e.to_string())?;
        let file = file.to_string_lossy();
        let read = (host.read(&file, 2, 4), host.read(&file, 6, 100));
        let want = (Bytes { bytes: b"2345".to_vec(), end: false }, Bytes { bytes: b"6789".to_vec(), end: true });
        if read != (Ok(want.0), Ok(want.1)) {
            return Err(format!("a real file: {read:?}"));
        }
        if host.read(&format!("{file}.none"), 0, 1) != Err(Error(FmStatus::NOT_FOUND)) {
            return Err("a missing file was read".into());
        }
        if host.read("relative.bin", 0, 1) != Err(Error(FmStatus::INVALID_ARGUMENT)) {
            return Err("a relative path was read".into());
        }
        let own = host.node_path(&Address::root("fs").child("e")).map_err(e)?;
        if host.read(&own, 0, 1) != Err(Error(FmStatus::DEADLOCK)) {
            return Err("an own node was read from the plugin's call".into());
        }
        Ok(Streams { host })
    }

    fn stat(&mut self, _: &StatRequest) -> SdkAnswer<Node> {
        SdkAnswer::Now(Node::new("blob", "e").with([3.into()]))
    }

    fn read(&mut self, request: &ReadRequest) -> SdkAnswer<Bytes> {
        if request.offset == 0 {
            let said = format!("{:?} {} {}", request.node.chain, request.offset, request.length);
            return SdkAnswer::Now(Bytes { bytes: said.into_bytes(), end: false });
        }
        let early = self.host.answer_done(request.job);
        let late = self.host.answer_bytes(request.job, &Bytes { bytes: vec![9; 3], end: true });
        if early != Err(Error(FmStatus::INVALID_ARGUMENT)) || late != Ok(()) {
            self.host.error(&format!("{early:?} {late:?}"));
        }
        SdkAnswer::Later
    }

    fn write(&mut self, request: &WriteRequest<'_>) -> SdkAnswer<()> {
        if request.bytes != b"abc" {
            return SdkAnswer::Error("unexpected".into());
        }
        let flags = request.flags;
        self.host.info(&format!("{:?} {} {:?} {:?}", request.node.chain, request.offset, flags, request.values));
        SdkAnswer::Now(())
    }
}

unsafe extern "C" fn streams_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Streams>(host) }
}

/// The linked test plugin of this file, by library name.
pub(super) fn linked(path: &Path) -> Option<Module> {
    (path == Path::new("streams")).then(|| Module::linked(streams_init))
}

#[test]
fn stream_requests_reach_the_plugin_and_their_answers_filemar() {
    let storage = tempfile::tempdir().unwrap();
    let mut spec = load(1, "streams", storage.path());
    if let ToHost::Load(spec) = &mut spec {
        spec.api_minor = filemar_plugin_api::abi::API_MINOR;
    }
    let ask = |call, what| ToHost::Ask {
        call,
        plugin: 1,
        ask: Ask { node: crate::protocol::Address::root("fs").child("e"), what },
    };
    let values = vec![OwnedValue::None, OwnedValue::Number(1_600_000_000), OwnedValue::Text("t".into())];
    let write = AskWhat::Write { offset: 5, bytes: b"abc".to_vec().into(), flags: WRITE_CREATE | WRITE_FINISH, values };
    let requests = [
        spec,
        ask(3, AskWhat::Stat),
        ask(4, AskWhat::Read { offset: 0, length: 64 }),
        ask(5, AskWhat::Read { offset: 7, length: 64 }),
        ask(6, write),
    ];
    let sent = exchange(&requests);
    assert!(sent.contains(&FromHost::Loaded { plugin: 1, result: Ok(()) }), "{sent:?}");
    let capabilities = sent.iter().find_map(|m| match m {
        FromHost::Contribute { contribution: Contribution::NodeType(t), .. } if t.id == "blob" => Some(t.capabilities),
        _ => None,
    });
    assert_eq!(capabilities, Some(CAN_READ | CAN_SEEK));
    let answer = |call| {
        sent.iter().find_map(|m| match m {
            FromHost::JobAnswer { job, answer, done: true, .. } if *job == call => Some(answer.clone()),
            _ => None,
        })
    };
    assert!(
        matches!(answer(3), Some(Answer::Nodes(n)) if n.len() == 1 && n.value(0, 0) == Value::Number(3)),
        "{:?}",
        answer(3)
    );
    let said = "[\"e\"] 0 64";
    assert_eq!(answer(4), Some(Answer::Bytes { bytes: said.as_bytes().to_vec().into(), end: false }));
    assert_eq!(answer(5), Some(Answer::Bytes { bytes: vec![9; 3].into(), end: true }));
    assert_eq!(answer(6), Some(Answer::Done));
    let written = "[\"e\"] 5 WriteFlags { create: true, truncate: false, finish: true, discard: false } \
                   [None, Number(1600000000), Text(\"t\")]";
    assert!(sent.iter().any(|m| matches!(m, FromHost::Log { text, .. } if text == written)), "{sent:?}");
    for call in 3..=6 {
        assert!(sent.contains(&FromHost::Asked { call, taken: true }), "{call}: {sent:?}");
    }
}
