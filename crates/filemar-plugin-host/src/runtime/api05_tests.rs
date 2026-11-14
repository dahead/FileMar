//! API 0.5 through the runtime, with filemar's side played by the test: every new blocking call becomes a query
//! whose reply reaches the plugin, every new action and file operation kind is checked and sent, and the new
//! event, provider and contribution fields arrive.

use super::api_tests::{Live, actions, logs};
use super::*;
use crate::protocol::{
    Action, CommandInfo, Contribution, Event, FromHost, Invocation, ListRef, ProvideRequest, Provided, Query, Reply,
    SelectionInfo, TrashItem,
};
use filemar_plugin_api::abi::{self, FmHostApi, FmPluginApi};
use filemar_plugin_api::{
    ArchiveFormat, Attributes, Column, Conflict, Error, Event as SdkEvent, Events, FavoriteKind, FileOperation,
    FolderData, Host, ListColumn, ListRef as SdkListRef, OperationId, OperationOptions, Plugin, PreviewPlace,
    ProgressFlags, ProvideReason, ProvideRequest as SdkRequest, Provided as SdkProvided, Search, SearchScope, Select,
    TabAction, TerminalPlace, TrashId, View, VirtualFolder, WindowAction,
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
        host.register_column(&Column { id: "hash", title: "Hash", sort: true, group: true, ..Column::default() })
            .map_err(e)?;
        let folder = VirtualFolder {
            id: "dupes",
            title: "Duplicates",
            editable: true,
            sort: Some((ListColumn::Plugin("hash"), true)),
            group_by: "hash",
            view: Some(View::Details),
            ..VirtualFolder::default()
        };
        host.register_virtual_folder(&folder).map_err(e)?;
        let bad = VirtualFolder { id: "bad", sort: Some((ListColumn::Plugin("no space"), false)), ..folder };
        if host.register_virtual_folder(&bad).is_ok() {
            return Err("a malformed sort column was accepted".into());
        }
        host.subscribe(Events::OPERATION_PROGRESS | Events::SELECTION).map_err(e)?;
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
                note(&mut out, "select", h.select(&Select::paths(&["/x/a", "/x/b"])));
                note(&mut out, "group", h.tab_action(&tab, &TabAction::NewGroup("G")));
                note(&mut out, "close", h.window_action(Some("w2"), WindowAction::Close));
                note(&mut out, "run", h.run_command(None, "NewTab"));
                note(&mut out, "undo", h.undo(None));
                note(&mut out, "redo", h.redo(Some("w")));
                note(&mut out, "cancel", h.cancel_operation(OperationId(5)));
                note(&mut out, "send", h.terminal_send(&tab, "ls\r"));
                note(&mut out, "favorite", h.set_favorite("/x", FavoriteKind::Pinned, false));
            }
            "refused" => {
                // Refused by the host without asking filemar.
                note(
                    &mut out,
                    "pattern",
                    h.select(&Select { items: filemar_plugin_api::SelectItems::Pattern(" "), ..Select::paths(&[]) }),
                );
                note(&mut out, "group", h.tab_action(&tab, &TabAction::ToGroup(0)));
                note(&mut out, "run", h.run_command(None, ""));
                note(
                    &mut out,
                    "cells",
                    h.set_folder_data(&FolderData {
                        folder: "/x",
                        marks: &[],
                        cells: &[("a", "no space", "t")],
                        status: "",
                    }),
                );
            }
            "ops" => ops(h, &mut out),
            other => return Err(format!("unknown {other}")),
        }
        h.info(&out.join(" "));
        Ok(())
    }

    fn event(&mut self, event: &SdkEvent<'_>) {
        match event {
            SdkEvent::OperationProgress { id, fraction, done_bytes, total_bytes, item } => {
                self.host.info(&format!("progress {} {fraction:?} {done_bytes}/{total_bytes} {item}", id.0));
            }
            SdkEvent::Selection { tab, pane, focused, count, paths, .. } => {
                self.host.info(&format!("selection {tab} {pane:?} {focused:?} {count}/{}", paths.len()));
            }
            _ => {}
        }
    }

    fn provide(&mut self, request: &SdkRequest<'_>) -> Option<SdkProvided> {
        let first = request.reason == Some(ProvideReason::First);
        let selected = if first { vec!["/x/a".to_owned()] } else { Vec::new() };
        Some(SdkProvided::Items { paths: vec!["/x/a".into(), "/x/b".into()], status: String::new(), selected })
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
        note(out, "op", h.file_operation(op, if i == 0 { &options } else { &plain }).map(drop));
    }
    let refused = [
        FileOperation::CopyAs { pairs: &[] },
        FileOperation::Rename { source: "/a", name: "x/y" },
        FileOperation::Symlink { sources: &["/a"], target: "/t", names: &["n1", "n2"] },
        FileOperation::NewFile { path: "" },
    ];
    for op in &refused {
        note(out, "refused", h.file_operation(op, &plain).map(drop));
    }
    let search = Search { list: SdkListRef::tab(7), folder: Some("/x"), query: "*.rs", scope: SearchScope::Subfolders };
    note(out, "search", h.start_search(&search));
    note(out, "properties", h.show_properties(&["/a"]));
    note(out, "open_with", h.open_with("/a"));
    note(out, "terminal", h.open_terminal(None, TerminalPlace::Panel));
    note(out, "preview", h.show_preview("/a", PreviewPlace::QuickLook));
    h.progress_start("P", ProgressFlags::STATUS_BAR | ProgressFlags::CANCELLABLE);
    note(
        out,
        "cells",
        h.set_folder_data(&FolderData { folder: "/x", marks: &[], cells: &[("a", "hash", "h1")], status: "" }),
    );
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
            kind: abi::TAB_NEW_GROUP,
            text: "G".into(),
            ..Default::default()
        }),
        Query::WindowAction { window: "w2".into(), kind: abi::WINDOW_CLOSE },
        Query::RunCommand { window: String::new(), id: "NewTab".into() },
        Query::Undo(String::new()),
        Query::Redo("w".into()),
        Query::CancelOperation(5),
        Query::TerminalSend { list: tab, text: "ls\r".into() },
        Query::Favorite { path: "/x".into(), kind: abi::FAVORITE_PINNED, on: false },
    ];
    assert_eq!(queries, expected);
    let log = [
        "selection=(7, Tab, [\"/x/a\"], Some(\"/x/a\"), true) selections=2",
        "commands=(\"NewTab\", \"ctrl-t\", true) trash=(TrashId(\"hex:00\"), \"/x/gone\", 3) select=2 group=42",
        "close!3 run=() undo=() redo!4 cancel=() send=() favorite=()",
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
    assert!(!seen.iter().any(|m| matches!(m, FromHost::FolderData { .. })));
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
    let cells =
        seen.iter().find_map(|m| if let FromHost::FolderData { data, .. } = m { Some(&data.cells) } else { None });
    let cell = crate::protocol::Cell { name: "a".into(), column: "hash".into(), text: "h1".into() };
    assert_eq!(cells, Some(&vec![cell]));
}

#[test]
fn new_event_provider_and_contribution_fields_arrive() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    let sent = start(&live, storage.path());
    let folder = sent.iter().find_map(|m| match m {
        FromHost::Contribute { contribution: Contribution::VirtualFolder(v), .. } => Some(v),
        _ => None,
    });
    let folder = folder.expect("the virtual folder");
    assert_eq!(
        (folder.flags, folder.sort.as_str(), folder.sort_order, folder.group_by.as_str(), folder.view),
        (abi::VIRTUAL_EDITABLE, "plugin:hash", abi::SORT_DESCENDING, "hash", abi::VIEW_DETAILS)
    );

    let progress =
        |fraction| Event::OperationProgress { id: 3, fraction, text: "a".into(), done_bytes: 1, total_bytes: 4 };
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

    for (call, reason) in [(20, abi::PROVIDE_FIRST), (21, abi::PROVIDE_REFRESH)] {
        let request = ProvideRequest {
            provider: "dupes".into(),
            kind: abi::PROVIDER_FOLDER,
            path: "::Plugin:v05/dupes".into(),
            reason,
            ..ProvideRequest::default()
        };
        live.send(&ToHost::Provide { call, plugin: 1, request });
        let sent = live.until(|m| matches!(m, FromHost::Provided { .. }));
        let Some(FromHost::Provided { data: Some(Provided::Items { paths, selected, .. }), .. }) = sent.last() else {
            panic!("{sent:?}")
        };
        assert_eq!(paths.len(), 2);
        let want: &[&str] = if reason == abi::PROVIDE_FIRST { &["/x/a"] } else { &[] };
        assert_eq!(selected, want);
    }
}
