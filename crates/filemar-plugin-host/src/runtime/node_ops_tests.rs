//! API 0.9's operations on nodes through the runtime: the capabilities and creatable types of a node type reach
//! filemar; activate, search, rename, delete, create and transfer reach the plugin with their nodes, texts and
//! modes, and each takes the answer of its kind only.

use super::tests::{exchange, load};
use super::*;
use crate::protocol::{Address, Answer, Ask, AskWhat, Contribution};
use filemar_plugin_api::abi::{
    ACTIVATE_NEW_TAB, CAN_ACTIVATE, CAN_COPY, CAN_DELETE, CAN_MOVE, CAN_RENAME, CAN_SEARCH, FmHostApi, FmPluginApi,
    FmStatus, HAS_TRASH,
};
use filemar_plugin_api::{
    ActivateRequest, Answer as SdkAnswer, CreateRequest, DeleteRequest, Error, Host, Node, NodeType, Plugin,
    Profile as SdkProfile, RenameRequest, Root, SearchRequest, TransferRequest,
};
use std::path::Path;

struct Ops {
    host: Host,
}

fn chains(nodes: &[Address]) -> Vec<String> {
    nodes.iter().map(|n| n.chain.join("/")).collect()
}

impl Plugin for Ops {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: Error| e.to_string();
        let row = NodeType {
            id: "row",
            label: "Row",
            can_activate: true,
            can_rename: true,
            can_delete: true,
            can_copy: true,
            can_move: true,
            ..Default::default()
        };
        host.register_node_type(&row).map_err(e)?;
        let table = NodeType {
            id: "table",
            label: "Table",
            container: true,
            can_search: true,
            has_trash: true,
            creates: &["row", "table"],
            ..Default::default()
        };
        host.register_node_type(&table).map_err(e)?;
        let bad = NodeType { id: "bad", creates: &["no spaces"], ..Default::default() };
        if host.register_node_type(&bad) != Err(Error(FmStatus::INVALID_ARGUMENT)) {
            return Err("a malformed creatable type was taken".into());
        }
        host.register_profile(&SdkProfile { id: "plain", ..Default::default() }).map_err(e)?;
        let root = Root {
            id: "db",
            title: "DB",
            scheme: "ops",
            separator: ".",
            node_type: "table",
            profile: "plain",
            ..Default::default()
        };
        host.register_root(&root).map_err(e)?;
        Ok(Ops { host })
    }

    fn activate(&mut self, request: &ActivateRequest) -> SdkAnswer<()> {
        self.host.info(&format!("activate {:?} {:?}", chains(&request.nodes), request.target));
        SdkAnswer::Now(())
    }

    fn search(&mut self, request: &SearchRequest<'_>) -> SdkAnswer<Vec<Node>> {
        let (host, job) = (&self.host, request.job);
        let first = Node { chain: vec!["deep".into()], ..Node::new("row", request.query) };
        let wrong = host.answer_done(job);
        let sent = host.answer_nodes(job, &[first], false).and_then(|()| host.answer_nodes(job, &[], true));
        if wrong != Err(Error(FmStatus::INVALID_ARGUMENT)) || sent != Ok(()) {
            host.error(&format!("search: {wrong:?} {sent:?}"));
        }
        SdkAnswer::Later
    }

    fn rename(&mut self, request: &RenameRequest<'_>) -> SdkAnswer<Address> {
        if request.name == "taken" {
            return SdkAnswer::Error("That name is taken.".into());
        }
        let mut node = request.node.clone();
        node.chain.pop();
        SdkAnswer::Now(node.child(request.name))
    }

    fn delete(&mut self, request: &DeleteRequest) -> SdkAnswer<()> {
        self.host.info(&format!("delete {:?} trash {}", chains(&request.nodes), request.trash));
        // An operation that ends without a result takes no node.
        let wrong = self.host.answer_address(request.job, &request.nodes[0]);
        if wrong != Err(Error(FmStatus::INVALID_ARGUMENT)) {
            self.host.error(&format!("delete: {wrong:?}"));
        }
        SdkAnswer::Now(())
    }

    fn create(&mut self, request: &CreateRequest<'_>) -> SdkAnswer<Address> {
        self.host.info(&format!("create {} in {:?}", request.node_type, request.container.chain));
        SdkAnswer::Now(request.container.clone().child(request.name))
    }

    fn transfer(&mut self, request: &TransferRequest) -> SdkAnswer<()> {
        let (sources, target) = (chains(&request.sources), request.target.chain.join("/"));
        self.host.info(&format!("transfer {sources:?} to {target} moving {}", request.moving));
        SdkAnswer::Now(())
    }
}

unsafe extern "C" fn ops_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Ops>(host) }
}

/// The linked test plugin of this file, by library name.
pub(super) fn linked(path: &Path) -> Option<Module> {
    (path == Path::new("node-ops")).then(|| Module::linked(ops_init))
}

#[test]
fn operations_reach_the_plugin_and_their_answers_filemar() {
    let storage = tempfile::tempdir().unwrap();
    let mut spec = load(1, "node-ops", storage.path());
    if let ToHost::Load(spec) = &mut spec {
        spec.api_minor = filemar_plugin_api::abi::API_MINOR;
    }
    let node = |ids: &[&str]| ids.iter().fold(Address::root("db"), |a, id| a.child(id));
    let ask = |call, at: &[&str], what| ToHost::Ask { call, plugin: 1, ask: Ask { node: node(at), what } };
    let pair = vec![node(&["t", "a"]), node(&["t", "x", "b"])];
    let requests = [
        spec,
        ask(3, &[], AskWhat::Activate { nodes: pair.clone(), target: ACTIVATE_NEW_TAB }),
        ask(4, &["t"], AskWhat::Search { query: "a%".into() }),
        ask(5, &["t", "a"], AskWhat::Rename { name: "b".into() }),
        ask(6, &["t", "a"], AskWhat::Rename { name: "taken".into() }),
        ask(7, &[], AskWhat::Delete { nodes: pair.clone(), trash: true }),
        ask(8, &["t"], AskWhat::Create { node_type: "row".into(), name: "new".into() }),
        ask(9, &["u"], AskWhat::Transfer { sources: pair, moving: true }),
    ];
    let sent = exchange(&requests);
    assert!(sent.contains(&FromHost::Loaded { plugin: 1, result: Ok(()) }), "{sent:?}");
    assert!(!sent.iter().any(|m| matches!(m, FromHost::Log { level: protocol::LogLevel::Error, text, .. } if !text.contains("answer of job"))), "{sent:?}");
    let types: Vec<(&str, u32, &[String])> = sent
        .iter()
        .filter_map(|m| match m {
            FromHost::Contribute { contribution: Contribution::NodeType(t), .. } => {
                Some((t.id.as_str(), t.capabilities, t.creates.as_slice()))
            }
            _ => None,
        })
        .collect();
    let row = CAN_ACTIVATE | CAN_RENAME | CAN_DELETE | CAN_COPY | CAN_MOVE;
    let creates = ["row".to_owned(), "table".to_owned()];
    assert_eq!(types, [("row", row, &[][..]), ("table", CAN_SEARCH | HAS_TRASH, &creates[..])]);
    let answers = |call| -> Vec<(Answer, bool)> {
        sent.iter()
            .filter_map(|m| match m {
                FromHost::JobAnswer { job, answer, done, .. } if *job == call => Some((answer.clone(), *done)),
                _ => None,
            })
            .collect()
    };
    for call in [3, 7, 9] {
        assert_eq!(answers(call), [(Answer::Done, true)], "{call}");
    }
    let found = answers(4);
    assert!(
        matches!(&found[..], [(Answer::Nodes(first), false), (Answer::Nodes(last), true)]
            if first.id(0) == "a%" && first.chain(0).eq(["deep"]) && last.is_empty()),
        "{found:?}"
    );
    assert_eq!(answers(5), [(Answer::Address(node(&["t", "b"])), true)]);
    assert_eq!(answers(6), [(Answer::Error("That name is taken.".into()), true)]);
    assert_eq!(answers(8), [(Answer::Address(node(&["t", "new"])), true)]);
    let logged = |text: &str| sent.iter().any(|m| matches!(m, FromHost::Log { text: t, .. } if t == text));
    for line in [
        "activate [\"t/a\", \"t/x/b\"] NewTab",
        "delete [\"t/a\", \"t/x/b\"] trash true",
        "create row in [\"t\"]",
        "transfer [\"t/a\", \"t/x/b\"] to u moving true",
    ] {
        assert!(logged(line), "{line}: {sent:?}");
    }
    for call in 3..=9 {
        assert!(sent.contains(&FromHost::Asked { call, taken: true }), "{call}: {sent:?}");
    }
}
