//! The general calls through the runtime, with filemar's side played by the test: every blocking call becomes a
//! query whose reply reaches the plugin, every action and file operation kind is checked and sent, and the fields
//! of progress and selection events arrive.

use super::api_tests::{Live, actions, logs};
use super::*;
use crate::protocol::{
    Action, CommandInfo, Event, FolderPart, FromHost, Invocation, ListRef, Query, Reply, SelectionInfo, TrashItem,
};
use filemar_plugin_api::abi::{self, FmHostApi, FmPluginApi};
use filemar_plugin_api::{
    ArchiveFormat, Attributes, Conflict, Error, Event as SdkEvent, Events, FavoriteKind, Field, FileOperation, Host,
    JobShow, ListRef as SdkListRef, OperationOptions, Plugin, PreviewPlace, Search, SearchScope, SelectIn,
    TerminalPlace, TrashId, Value, WindowAction,
};
use std::path::Path;

struct V05 {
    host: Host,
}

/// Runs `f`, logging `name` and its outcome.
fn note<T: std::fmt::Debug>(out: &mut Vec<String>, name: &str, result: Result<T, Error>) {
    out.push(match result {
        Ok(v) => format!("{name}={v:?}"),
        Err(e) => format!("{name}!{}", e.0.0),
    });
}

impl Plugin for V05 {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: Error| e.to_string();
        host.register_field(&Field { id: "hash", title: "Hash", sort: true, group: true, ..Field::default() })
            .map_err(e)?;
        host.subscribe(Events::JOB_PROGRESS | Events::SELECTION).map_err(e)?;
        Ok(V05 { host })
    }

    fn invoke(&mut self, invocation: &filemar_plugin_api::Invocation<'_>) -> Result<(), String> {
        let (h, mut out) = (self.host, Vec::new());
        let tab = SdkListRef::tab(7);
        match invocation.command() {
            "queries" => {
                note(&mut out, "selection", h.selection(&tab).map(|s| (s.tab, s.pane, s.paths, s.focused, s.active)));
                note(&mut out, "selections", h.selections().map(|s| s.len()));
                note(
                    &mut out,
                    "commands",
                    h.commands().map(|c| (c[0].id.clone(), c[0].shortcut.clone(), c[0].enabled)),
                );
                note(&mut out, "trash", h.trash().map(|t| (t[0].id.clone(), t[0].original_path.clone(), t[0].size)));
                note(&mut out, "select", h.select_items(&SelectIn::default(), &["/x/a", "/x/b"], None));
                note(&mut out, "group", h.tab_group_new(&tab, "G"));
                note(&mut out, "close", h.window_action(Some("w2"), WindowAction::Close));
                note(&mut out, "run", h.run_command(None, "NewTab"));
                note(&mut out, "undo", h.undo(None));
                note(&mut out, "redo", h.redo(Some("w")));
                note(&mut out, "send", h.terminal_send(&tab, "ls\r"));
                note(&mut out, "favorite", h.set_favorite("/x", FavoriteKind::Pinned, false));
            }
            "refused" => {
                // Refused by the host without asking filemar.
                note(&mut out, "pattern", h.select_pattern(&SelectIn::default(), " "));
                note(&mut out, "group", h.group_rename(None, 0, "G"));
                note(&mut out, "run", h.run_command(None, ""));
                note(&mut out, "cells", h.set_item_values("/x", "no space", &[("/x/a", Value::from("t"))]));
            }
            "ops" => ops(h, &mut out),
            other => return Err(format!("unknown {other}")),
        }
        h.info(&out.join(" "));
        Ok(())
    }

    fn event(&mut self, event: &SdkEvent<'_>) {
        match event {
            SdkEvent::JobProgress { job, fraction, done, total, item } => {
                self.host.info(&format!("progress {job} {fraction:?} {done}/{total} {item}"));
            }
            SdkEvent::Selection { tab, pane, focused, count, paths, .. } => {
                self.host.info(&format!("selection {tab} {pane:?} {focused:?} {count}/{}", paths.len()));
            }
            _ => {}
        }
    }
}

/// Every file operation kind once, and some the host refuses.
fn ops(h: Host, out: &mut Vec<String>) {
    let plain = OperationOptions::default();
    let options = OperationOptions { conflict: Conflict::KeepBoth, select: true, list: SdkListRef::tab(7) };
    let attributes = Attributes { readonly: Some(true), modified: Some(9), ..Attributes::default() };
    let pairs = [("/a", "b"), ("/b", "a")];
    let valid = [
        FileOperation::Copy { sources: &["/a"], target: "/t" },
        FileOperation::CopyAs { pairs: &[("/a", "/t/a2")] },
        FileOperation::RenameMany { pairs: &pairs },
        FileOperation::Compress {
            sources: &["/a"],
            archive: "/t/a.tar.zst",
            format: ArchiveFormat::TarZst,
            level: Some(3),
        },
        FileOperation::Extract { archives: &["/t/a.zip"], target: "/t/x" },
        FileOperation::NewFolder { path: "/t/new" },
        FileOperation::Link { sources: &["/a"], target: "/t", names: &[] },
        FileOperation::Restore { items: &[TrashId("hex:00".into())] },
        FileOperation::EmptyTrash,
        FileOperation::SetAttributes { sources: &["/a"], attributes },
    ];
    for (i, op) in valid.iter().enumerate() {
        note(out, "op", h.operation(op, if i == 0 { &options } else { &plain }).map(drop));
    }
    let refused = [
        FileOperation::CopyAs { pairs: &[] },
        FileOperation::Rename { source: "/a", name: "x/y" },
        FileOperation::Symlink { sources: &["/a"], target: "/t", names: &["n1", "n2"] },
        FileOperation::NewFile { path: "" },
    ];
    for op in &refused {
        note(out, "refused", h.operation(op, &plain).map(drop));
    }
    let search = Search { list: SdkListRef::tab(7), folder: Some("/x"), query: "*.rs", scope: SearchScope::Subfolders };
    note(out, "search", h.start_search(&search));
    note(out, "properties", h.show_properties(&["/a"]));
    note(out, "open_with", h.open_with("/a"));
    note(out, "terminal", h.open_terminal(None, TerminalPlace::Panel));
    note(out, "preview", h.show_preview("/a", PreviewPlace::QuickLook));
    let _ = h.job_start("P", JobShow { cancellable: true, status_bar: true });
    note(out, "cells", h.set_item_values("/x", "hash", &[("/x/a", Value::from("h1"))]));
}

unsafe extern "C" fn v05_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<V05>(host) }
}

pub(super) fn linked(path: &Path) -> Option<Module> {
    (path == Path::new("v05")).then(|| Module::linked(v05_init))
}

fn start(live: &Live, storage: &Path) -> Vec<FromHost> {
    live.send(&super::tests::load(1, "v05", storage));
    live.until(|m| matches!(m, FromHost::Loaded { .. }))
}

/// Invokes `command` and answers its queries with `answer` until it is done; the queries and every message.
pub(super) fn run(
    live: &Live,
    call: u64,
    command: &str,
    answer: impl Fn(&Query) -> Reply,
) -> (Vec<Query>, Vec<FromHost>) {
    let invocation = Invocation { command: command.into(), ..Invocation::default() };
    live.send(&ToHost::Invoke { call, plugin: 1, invocation });
    let (mut queries, mut seen) = (Vec::new(), Vec::new());
    loop {
        let got = live.until(|m| matches!(m, FromHost::Query { .. } | FromHost::Done { .. }));
        seen.extend(got.iter().cloned());
        match got.last() {
            Some(FromHost::Query { query, request, .. }) => {
                live.send(&ToHost::Reply { query: *query, reply: answer(request) });
                queries.push(request.clone());
            }
            _ => return (queries, seen),
        }
    }
}

fn filemar(query: &Query) -> Reply {
    let selection = SelectionInfo {
        window: "w".into(),
        tab: 7,
        pane: abi::PANE_TAB,
        folder: "/x".into(),
        paths: vec!["/x/a".into()],
        focused: "/x/a".into(),
        active: true,
    };
    match query {
        Query::Selection(_) => Reply::Selections(vec![selection]),
        Query::Selections => Reply::Selections(vec![selection.clone(), selection]),
        Query::Commands => Reply::Commands(vec![CommandInfo {
            id: "NewTab".into(),
            title: "New tab".into(),
            shortcut: "ctrl-t".into(),
            enabled: true,
        }]),
        Query::Trash => Reply::Trash(vec![TrashItem {
            id: "hex:00".into(),
            original_path: "/x/gone".into(),
            size: 3,
            ..TrashItem::default()
        }]),
        Query::Select(_) => Reply::ok(2),
        Query::TabAction(_) => Reply::ok(42),
        Query::WindowAction { .. } => Reply::NOT_FOUND,
        Query::Redo(_) => Reply::UNSUPPORTED,
        _ => Reply::ok(0),
    }
}

#[test]
fn blocking_calls_ask_filemar_and_report_its_outcome() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, storage.path());
    let (queries, seen) = run(&live, 3, "queries", filemar);
    let tab = ListRef { tab: 7, pane: abi::PANE_TAB, ..ListRef::default() };
    let expected = [
        Query::Selection(tab.clone()),
        Query::Selections,
        Query::Commands,
        Query::Trash,
        Query::Select(crate::protocol::Select {
            paths: vec!["/x/a".into(), "/x/b".into()],
            ..crate::protocol::Select::default()
        }),
        Query::TabAction(crate::protocol::TabAction {
            list: tab.clone(),
            kind: crate::protocol::kinds::TAB_NEW_GROUP,
            text: "G".into(),
            ..Default::default()
        }),
        Query::WindowAction { window: "w2".into(), kind: abi::WINDOW_CLOSE },
        Query::RunCommand { window: String::new(), id: "NewTab".into() },
        Query::Undo(String::new()),
        Query::Redo("w".into()),
        Query::TerminalSend { list: tab, text: "ls\r".into() },
        Query::Favorite { path: "/x".into(), kind: abi::FAVORITE_PINNED, on: false },
    ];
    assert_eq!(queries, expected);
    let log = [
        "selection=(7, Tab, [\"/x/a\"], Some(\"/x/a\"), true) selections=2",
        "commands=(\"NewTab\", \"ctrl-t\", true) trash=(TrashId(\"hex:00\"), \"/x/gone\", 3) select=2 group=42",
        "close!3 run=() undo=() redo!4 send=() favorite=()",
    ]
    .join(" ");
    assert_eq!(logs(&seen), [log.as_str()]);
}

#[test]
fn malformed_requests_are_refused_without_asking() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, storage.path());
    let (queries, seen) = run(&live, 4, "refused", filemar);
    assert!(queries.is_empty(), "{queries:?}");
    assert_eq!(logs(&seen), ["pattern!1 group!1 run!1 cells!1"]);
    assert!(!seen.iter().any(|m| matches!(m, FromHost::FolderPart { .. })));
}

#[test]
fn operations_and_actions_carry_every_field() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, storage.path());
    let (queries, seen) = run(&live, 5, "ops", filemar);
    assert!(queries.is_empty(), "{queries:?}");
    let ok = ["op=()"; 10].join(" ");
    let refused = "refused!1 refused!1 refused!1 refused!1";
    let rest = "search=() properties=() open_with=() terminal=() preview=() cells=()";
    assert_eq!(logs(&seen), [format!("{ok} {refused} {rest}")]);
    let acts = actions(&seen);
    let ops: Vec<&crate::protocol::FileOperation> =
        acts.iter().filter_map(|a| if let Action::FileOperation(op) = a { Some(op) } else { None }).collect();
    let kinds: Vec<u32> = ops.iter().map(|op| op.kind).collect();
    use crate::protocol::kinds::*;
    use abi::*;
    let expected = [
        OP_COPY,
        OP_COPY_AS,
        OP_RENAME_MANY,
        OP_COMPRESS,
        OP_EXTRACT,
        OP_NEW_FOLDER,
        OP_LINK,
        OP_RESTORE,
        OP_EMPTY_TRASH,
        OP_SET_ATTRIBUTES,
    ];
    assert_eq!(kinds, expected);
    assert!(ops.iter().all(|op| op.id != 0));
    let copy = ops[0];
    assert_eq!(
        (copy.conflict, copy.flags, copy.list.tab, copy.list.pane),
        (CONFLICT_KEEP_BOTH, OPF_SELECT, 7, PANE_TAB)
    );
    assert_eq!(ops[2].targets, ["b", "a"]);
    assert_eq!((ops[3].format, ops[3].level, ops[3].target.as_str()), (ARCHIVE_TAR_ZST, 3, "/t/a.tar.zst"));
    assert_eq!(ops[7].sources, ["hex:00"]);
    let a = ops[9].attributes;
    assert_eq!((a.set, a.clear, a.modified, a.accessed), (ATTR_READONLY, 0, 9, ATTR_TIME_KEEP));
    let others: Vec<&&Action> = acts.iter().filter(|a| !matches!(a, Action::FileOperation(_))).collect();
    assert!(
        matches!(others[0], Action::StartSearch(s) if s.folder == "/x" && s.query == "*.rs" && s.scope == SEARCH_SUBFOLDERS && s.list.tab == 7)
    );
    assert!(matches!(others[1], Action::ShowProperties(p) if p == &["/a"]));
    assert!(matches!(others[2], Action::OpenWith(p) if p == "/a"));
    assert!(matches!(others[3], Action::OpenTerminal { folder, place: TERMINAL_PANEL } if folder.is_empty()));
    assert!(matches!(others[4], Action::ShowPreview { path, place: PREVIEW_QUICK_LOOK } if path == "/a"));
    assert!(
        matches!(others[5], Action::ProgressStart { flags, .. } if *flags == PROGRESS_STATUS_BAR | PROGRESS_CANCELLABLE)
    );
    let values = seen.iter().find_map(|m| match m {
        FromHost::FolderPart { part: FolderPart::Values { field, values }, .. } => Some((field.as_str(), values)),
        _ => None,
    });
    assert_eq!(values, Some(("hash", &vec![("a".to_owned(), "h1".to_owned())])));
}

#[test]
fn progress_and_selection_events_arrive_with_their_fields() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, storage.path());
    let progress = |fraction| Event::JobProgress { job: 3, fraction, item: "a".into(), done: 1, total: 4 };
    let selection = Event::Selection {
        window: "w".into(),
        tab: 7,
        pane: abi::PANE_SECOND,
        folder: "/x".into(),
        // More than the API hands over: the count alone.
        count: 20_000,
        paths: vec!["/x/a".into(); abi::EVENT_PATHS_MAX + 1],
        focused: "/x/b".into(),
    };
    for (call, event) in (10..).zip([progress(0.25), progress(f64::NAN), selection]) {
        live.send(&ToHost::Event { call, plugin: 1, event });
    }
    let answered = live.until(|m| matches!(m, FromHost::Done { call: 12, .. }));
    let expected =
        ["progress 3 Some(0.25) 1/4 a", "progress 3 None 1/4 a", "selection 7 Second Some(\"/x/b\") 20000/0"];
    assert_eq!(logs(&answered), expected);
}
