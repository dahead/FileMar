//! Tests of the SDK's API 0.5 wrappers: what they hand to the host (raw structs) and what they make of the host's
//! answers (sinks, events, provider requests).

use super::general::commands_sink;
use super::ops::trash_sink;
use super::select::selections_sink;
use crate::abi::{self, FmCommandInfo, FmEvent, FmListRef, FmSelectionInfo, FmStr, FmStrList, FmTrashItem};
use crate::{
    ArchiveFormat, Attributes, CommandInfo, Conflict, Event, FileOperation, FolderData, FolderReason, ListColumn,
    ListRef, OperationId, OperationOptions, Pane, Select, SelectItems, SelectMode, SelectionInfo, TabAction, TrashId,
    TrashItem, View,
};

fn texts(list: FmStrList) -> Vec<String> {
    // SAFETY: the lists in these tests point to live strings.
    unsafe { list.as_slice().iter().map(|s| s.as_str().unwrap().to_owned()).collect() }
}

fn text(s: FmStr) -> String {
    // SAFETY: as `texts`.
    unsafe { s.as_str() }.unwrap().to_owned()
}

fn list_ref(r: FmListRef) -> (usize, String, u64, u32) {
    (r.size, text(r.window), r.tab, r.pane)
}

/// The raw fields of an operation: kind, sources, target, targets, conflict, flags, format, level.
type RawOp = (u32, Vec<String>, String, Vec<String>, u32, u32, u32, u32);

fn raw_op(op: &FileOperation<'_>, options: &OperationOptions<'_>) -> RawOp {
    op.with_raw(options, |r| {
        assert_eq!(r.size, size_of::<abi::FmFileOperation>());
        (r.kind, texts(r.sources), text(r.target), texts(r.targets), r.conflict, r.flags, r.format, r.level)
    })
}

#[test]
fn list_refs_name_the_list() {
    let active = ListRef::ACTIVE.raw();
    assert_eq!(list_ref(active), (size_of::<FmListRef>(), String::new(), 0, abi::PANE_ACTIVE));
    assert_eq!(list_ref(ListRef::tab(7).raw()), (size_of::<FmListRef>(), String::new(), 7, abi::PANE_TAB));
    assert_eq!(list_ref(ListRef::second("w1").raw()), (size_of::<FmListRef>(), "w1".into(), 0, abi::PANE_SECOND));
}

#[test]
fn every_operation_kind_fills_its_fields() {
    let o = OperationOptions::default();
    let s = &["/a/x", "/a/y"][..];
    let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let none = Vec::<String>::new();
    let def = abi::ARCHIVE_LEVEL_DEFAULT;
    let copy = FileOperation::Copy { sources: s, target: "/b" };
    assert_eq!(raw_op(&copy, &o), (abi::OP_COPY, v(s), "/b".into(), none.clone(), 0, 0, 0, def));
    let pairs = &[("/a/x", "/a/x2"), ("/a/y", "/b/y")][..];
    let copy_as = raw_op(&FileOperation::CopyAs { pairs }, &o);
    assert_eq!((copy_as.0, copy_as.1, copy_as.3), (abi::OP_COPY_AS, v(s), v(&["/a/x2", "/b/y"])));
    let many = raw_op(&FileOperation::RenameMany { pairs }, &o);
    assert_eq!((many.0, many.3.len()), (abi::OP_RENAME_MANY, 2));
    let rename = raw_op(&FileOperation::Rename { source: "/a/x", name: "z" }, &o);
    assert_eq!((rename.0, rename.1, rename.2), (abi::OP_RENAME, v(&["/a/x"]), "z".into()));
    let zip =
        FileOperation::Compress { sources: s, archive: "/a.tar.xz", format: ArchiveFormat::TarXz, level: Some(3) };
    let zip = raw_op(&zip, &o);
    assert_eq!((zip.0, zip.2, zip.6, zip.7), (abi::OP_COMPRESS, "/a.tar.xz".into(), abi::ARCHIVE_TAR_XZ, 3));
    let zip = FileOperation::Compress { sources: s, archive: "/a.zip", format: ArchiveFormat::Zip, level: None };
    assert_eq!(raw_op(&zip, &o).7, def);
    assert_eq!(raw_op(&FileOperation::Extract { archives: s, target: "/t" }, &o).0, abi::OP_EXTRACT);
    let folder = raw_op(&FileOperation::NewFolder { path: "/a/new" }, &o);
    assert_eq!((folder.0, folder.1, folder.2), (abi::OP_NEW_FOLDER, none.clone(), "/a/new".into()));
    assert_eq!(raw_op(&FileOperation::NewFile { path: "/a/f" }, &o).0, abi::OP_NEW_FILE);
    let link = raw_op(&FileOperation::Link { sources: s, target: "/l", names: &["x.lnk", "y.lnk"] }, &o);
    assert_eq!((link.0, link.3), (abi::OP_LINK, v(&["x.lnk", "y.lnk"])));
    assert_eq!(raw_op(&FileOperation::Symlink { sources: s, target: "/l", names: &[] }, &o).0, abi::OP_SYMLINK);
    let ids = [TrashId("hex:0041".into())];
    let restore = raw_op(&FileOperation::Restore { items: &ids }, &o);
    assert_eq!((restore.0, restore.1), (abi::OP_RESTORE, v(&["hex:0041"])));
    let empty = raw_op(&FileOperation::EmptyTrash, &o);
    assert_eq!((empty.0, empty.1), (abi::OP_EMPTY_TRASH, none));
    assert_eq!(raw_op(&FileOperation::Trash { sources: s }, &o).0, abi::OP_TRASH);
    assert_eq!(raw_op(&FileOperation::Delete { sources: s }, &o).0, abi::OP_DELETE);
    assert_eq!(raw_op(&FileOperation::Move { sources: s, target: "/b" }, &o).0, abi::OP_MOVE);
}

#[test]
fn options_and_attributes_reach_the_raw_operation() {
    let options = OperationOptions { conflict: Conflict::KeepBoth, select: true, list: ListRef::tab(9) };
    let attributes =
        Attributes { readonly: Some(true), hidden: Some(false), modified: Some(86_400), ..Default::default() };
    let op = FileOperation::SetAttributes { sources: &["/a"], attributes };
    op.with_raw(&options, |r| {
        assert_eq!((r.kind, r.conflict, r.flags), (abi::OP_SET_ATTRIBUTES, abi::CONFLICT_KEEP_BOTH, abi::OPF_SELECT));
        assert_eq!((r.list.tab, r.list.pane), (9, abi::PANE_TAB));
        let a = r.attributes;
        assert_eq!((a.set, a.clear), (abi::ATTR_READONLY, abi::ATTR_HIDDEN));
        assert_eq!((a.modified, a.accessed, a.created), (86_400, abi::ATTR_TIME_KEEP, abi::ATTR_TIME_KEEP));
    });
    assert_eq!(Attributes::default().raw(), abi::FmAttributes::KEEP);
}

#[test]
fn tab_actions_carry_group_text_and_value() {
    let tab = ListRef::tab(4);
    let raw = |a: TabAction<'_>| a.with_raw(&tab, |r| (r.kind, r.group, text(r.text), r.value, r.list.tab));
    let sort = TabAction::SetSort { column: ListColumn::Plugin("hash"), descending: true };
    assert_eq!(raw(sort), (abi::TAB_SET_SORT, 0, "plugin:hash".into(), abi::SORT_DESCENDING, 4));
    let sort = TabAction::SetSort { column: ListColumn::Size, descending: false };
    assert_eq!(raw(sort), (abi::TAB_SET_SORT, 0, "size".into(), abi::SORT_ASCENDING, 4));
    assert_eq!(raw(TabAction::SetGroupBy(None)), (abi::TAB_SET_GROUP_BY, 0, String::new(), 0, 4));
    assert_eq!(raw(TabAction::SetGroupBy(Some(ListColumn::Modified))).2, "modified");
    assert_eq!(raw(TabAction::NewGroup("Work")), (abi::TAB_NEW_GROUP, 0, "Work".into(), 0, 4));
    assert_eq!(raw(TabAction::RenameGroup { group: 5, name: "B" }), (abi::TAB_RENAME_GROUP, 5, "B".into(), 0, 4));
    assert_eq!(raw(TabAction::ToGroup(6)).1, 6);
    assert_eq!(raw(TabAction::SetView(View::Tiles)).3, abi::VIEW_TILES);
    assert_eq!(raw(TabAction::SetFilter("*.rs")).2, "*.rs");
    assert_eq!(raw(TabAction::Close).0, abi::TAB_CLOSE);
}

#[test]
fn select_requests_fill_mode_items_and_focus() {
    let paths = ["/v/a", "/v/b"];
    let select = Select { focus: Some("/v/b"), mode: SelectMode::Toggle, ..Select::paths(&paths) };
    select.with_raw(|r| {
        assert_eq!(
            (r.mode, r.what, texts(r.paths), text(r.focus)),
            (abi::SELECT_TOGGLE, abi::SELECT_PATHS, vec!["/v/a".to_string(), "/v/b".into()], "/v/b".into())
        );
        assert_eq!((text(r.folder), r.list.pane), (String::new(), abi::PANE_ACTIVE));
    });
    let pattern = Select { items: SelectItems::Pattern("*.jpg;*.png"), folder: Some("/v"), ..Select::paths(&[]) };
    pattern.with_raw(|r| {
        assert_eq!((r.what, text(r.pattern), text(r.folder)), (abi::SELECT_PATTERN, "*.jpg;*.png".into(), "/v".into()))
    });
    for (items, what) in [
        (SelectItems::All, abi::SELECT_ALL),
        (SelectItems::None, abi::SELECT_NONE),
        (SelectItems::Invert, abi::SELECT_INVERT),
    ] {
        Select { items, ..Select::paths(&[]) }.with_raw(|r| assert_eq!((r.what, r.paths.len), (what, 0)));
    }
}

#[test]
fn folder_data_hands_over_marks_and_cells() {
    let marks = [("a.txt", "dup")];
    let cells = [("a.txt", "hash", "9f2c"), ("b.txt", "hash", "77aa")];
    let data = FolderData { folder: "/f", marks: &marks, cells: &cells, status: "2 groups" };
    data.with_raw(|r| {
        assert_eq!((texts(r.names), texts(r.marks)), (vec!["a.txt".to_string()], vec!["dup".to_string()]));
        assert_eq!(texts(r.cell_names), ["a.txt", "b.txt"]);
        assert_eq!(texts(r.cell_columns), ["hash", "hash"]);
        assert_eq!(texts(r.cell_texts), ["9f2c", "77aa"]);
    });
}

#[test]
fn sinks_copy_selections_trash_and_commands() {
    let paths = [FmStr::new("/d/a"), FmStr::new("/d/b")];
    let raw = [FmSelectionInfo {
        size: size_of::<FmSelectionInfo>(),
        window: FmStr::new("w"),
        tab: 3,
        pane: abi::PANE_SECOND,
        folder: FmStr::new("/d"),
        paths: FmStrList::new(&paths),
        focused: FmStr::EMPTY,
        active: 1,
    }];
    let mut out: Option<Vec<SelectionInfo>> = None;
    // SAFETY: `out` is the type the sink writes; `raw` lives for the call.
    unsafe { selections_sink((&raw mut out).cast(), raw.as_ptr(), raw.len()) };
    let expected = SelectionInfo {
        window: "w".into(),
        tab: 3,
        pane: Pane::Second,
        folder: "/d".into(),
        paths: vec!["/d/a".into(), "/d/b".into()],
        focused: None,
        active: true,
    };
    assert_eq!(out, Some(vec![expected]));

    let trash = [FmTrashItem {
        size: size_of::<FmTrashItem>(),
        id: FmStr::new("t1"),
        original_path: FmStr::new("/x"),
        deleted: 5,
        bytes: 6,
        directory: 1,
    }];
    let mut items: Option<Vec<TrashItem>> = None;
    // SAFETY: as above.
    unsafe { trash_sink((&raw mut items).cast(), trash.as_ptr(), trash.len()) };
    let item = TrashItem { id: TrashId("t1".into()), original_path: "/x".into(), deleted: 5, size: 6, is_dir: true };
    assert_eq!(items, Some(vec![item]));

    let commands = [FmCommandInfo {
        size: size_of::<FmCommandInfo>(),
        id: FmStr::new("NewTab"),
        title: FmStr::new("New tab"),
        shortcut: FmStr::new("ctrl-t"),
        enabled: 1,
    }];
    let mut out: Option<Vec<CommandInfo>> = None;
    // SAFETY: as above.
    unsafe { commands_sink((&raw mut out).cast(), commands.as_ptr(), commands.len()) };
    let command =
        CommandInfo { id: "NewTab".into(), title: "New tab".into(), shortcut: "ctrl-t".into(), enabled: true };
    assert_eq!(out, Some(vec![command]));
    // Elements of an older layout (smaller than this version's) are refused: the call fails.
    let mut old = commands;
    old[0].size = size_of::<FmCommandInfo>() - 8;
    let mut out: Option<Vec<CommandInfo>> = None;
    // SAFETY: as above.
    unsafe { commands_sink((&raw mut out).cast(), old.as_ptr(), old.len()) };
    assert_eq!(out, None);
}

fn event(kind: u32) -> FmEvent {
    FmEvent {
        size: size_of::<FmEvent>(),
        kind,
        reason: 0,
        folder: FmStr::EMPTY,
        window: FmStr::EMPTY,
        tab: 0,
        id: 0,
        value: 0,
        choice: 0,
        text: FmStr::EMPTY,
        name: FmStr::EMPTY,
        paths: FmStrList::EMPTY,
        pane: 0,
        fraction: 0.0,
        done_bytes: 0,
        total_bytes: 0,
    }
}

#[test]
fn a_dialogs_answer_is_read_with_its_values() {
    let (ids, values) = ([FmStr::new("host"), FmStr::new("port")], [FmStr::new("example.com"), FmStr::new("22")]);
    let raw = abi::FmDialogEvent {
        size: size_of::<abi::FmDialogEvent>(),
        dialog: 4,
        button: 0,
        ids: FmStrList::new(&ids),
        values: FmStrList::new(&values),
    };
    // SAFETY: `raw` and the lists it points to live for the call.
    let e = unsafe { Event::from_kind(abi::EVENT_DIALOG, (&raw const raw).cast()) }.unwrap();
    assert_eq!((e.value("port"), e.value("user")), (Some("22"), None));
    let Event::Dialog { id, button, values, .. } = e else { panic!("{e:?}") };
    assert_eq!((id.0, button, values), (4, Some(0), vec![("host", "example.com"), ("port", "22")]));
}

#[test]
fn an_event_of_an_unknown_kind_or_a_struct_too_small_is_skipped() {
    let raw = abi::FmJobEvent { size: size_of::<abi::FmJobEvent>(), job: 7 };
    let ptr = (&raw const raw).cast();
    // SAFETY: `raw` lives for the calls; a struct too small is refused before its fields are read.
    unsafe {
        assert_eq!(Event::from_kind(abi::EVENT_JOB_PAUSED, ptr), Some(Event::JobPaused { job: 7 }));
        assert_eq!(Event::from_kind(1 << 30, ptr), None);
        let small = abi::FmJobEvent { size: size_of::<usize>(), job: 7 };
        assert_eq!(Event::from_kind(abi::EVENT_JOB_PAUSED, (&raw const small).cast()), None);
        assert_eq!(Event::from_kind(abi::EVENT_JOB_PAUSED, std::ptr::null()), None);
    }
}

#[test]
fn selection_and_progress_events_are_read() {
    let paths = [FmStr::new("/d/a")];
    let raw = FmEvent {
        window: FmStr::new("w"),
        tab: 8,
        pane: abi::PANE_TAB,
        folder: FmStr::new("/d"),
        paths: FmStrList::new(&paths),
        value: 1,
        text: FmStr::new("/d/a"),
        ..event(abi::EVENT_SELECTION)
    };
    // SAFETY: `raw` and its strings live for the test.
    let selection = unsafe { Event::from_raw(&raw) };
    let expected = Event::Selection {
        window: "w",
        tab: 8,
        pane: Pane::Tab,
        folder: "/d",
        count: 1,
        paths: vec!["/d/a"],
        focused: Some("/d/a"),
    };
    assert_eq!(selection, Some(expected));

    let names = [FmStr::new("a.txt"), FmStr::new("b.txt")];
    let raw = FmEvent {
        reason: abi::FOLDER_CHANGED,
        folder: FmStr::new("/d"),
        paths: FmStrList::new(&names),
        ..event(abi::EVENT_FOLDER)
    };
    // SAFETY: as above.
    let folder = unsafe { Event::from_raw(&raw) };
    let expected = Event::Folder { folder: "/d", reason: FolderReason::Changed, names: vec!["a.txt", "b.txt"] };
    assert_eq!(folder, Some(expected));

    let raw = FmEvent {
        id: 4,
        fraction: 0.5,
        done_bytes: 10,
        total_bytes: 20,
        text: FmStr::new("/x"),
        ..event(abi::EVENT_OPERATION_PROGRESS)
    };
    // SAFETY: as above.
    let progress = unsafe { Event::from_raw(&raw) };
    let expected = Event::OperationProgress {
        id: OperationId(4),
        fraction: Some(0.5),
        done_bytes: 10,
        total_bytes: 20,
        item: "/x",
    };
    assert_eq!(progress, Some(expected));
    let unknown = FmEvent { fraction: -1.0, ..raw };
    // SAFETY: as above.
    assert!(matches!(unsafe { Event::from_raw(&unknown) }, Some(Event::OperationProgress { fraction: None, .. })));
}

#[test]
fn virtual_folder_requests_and_answers_carry_reason_and_selection() {
    use crate::abi::{FmProvideRequest, FmProvided};
    use crate::provide::{ProvideRequest, Provided, hand_over};
    use crate::{ProvideReason, ProviderKind};

    let raw = FmProvideRequest {
        size: size_of::<FmProvideRequest>(),
        provider: FmStr::new("dupes"),
        kind: abi::PROVIDER_FOLDER,
        path: FmStr::new("::Plugin:dupes/dupes/1"),
        extension: FmStr::EMPTY,
        pixels: 0,
        paths: FmStrList::EMPTY,
        argument: FmStr::new("1"),
        reason: abi::PROVIDE_FIRST,
        text: FmStr::EMPTY,
    };
    // SAFETY: `raw` and its strings live for the test.
    let request = unsafe { ProvideRequest::from_raw(&raw) }.unwrap();
    assert_eq!(
        (request.kind, request.argument, request.reason),
        (ProviderKind::Folder, "1", Some(ProvideReason::First))
    );
    let refresh = FmProvideRequest { reason: abi::PROVIDE_REFRESH, ..raw };
    // SAFETY: as above.
    assert_eq!(unsafe { ProvideRequest::from_raw(&refresh) }.unwrap().reason, Some(ProvideReason::Refresh));

    unsafe extern "C" fn sink(user: *mut std::ffi::c_void, data: *const FmProvided) {
        // SAFETY: `user` is the test's tuple; `data` is valid for the call.
        unsafe {
            let d = *data;
            *user.cast::<(u32, Vec<String>, Vec<String>, String)>() =
                (d.kind, texts(d.items), texts(d.selected), text(d.caption));
        }
    }
    let items = Provided::Items {
        paths: vec!["/a".into(), "/b".into()],
        status: "2 duplicates".into(),
        selected: vec!["/b".into()],
    };
    let mut out: (u32, Vec<String>, Vec<String>, String) = Default::default();
    // SAFETY: `sink` matches what `out` is.
    unsafe { hand_over(&items, (&raw mut out).cast(), sink) };
    assert_eq!(out, (abi::DATA_ITEMS, vec!["/a".into(), "/b".into()], vec!["/b".into()], "2 duplicates".into()));
}

#[test]
fn viewer_requests_and_answers_carry_the_text() {
    use crate::abi::{FmProvideRequest, FmProvided};
    use crate::provide::{ProvideRequest, Provided, hand_over};
    use crate::{ProvideReason, ProviderKind};

    let raw = FmProvideRequest {
        size: size_of::<FmProvideRequest>(),
        provider: FmStr::new("text"),
        kind: abi::PROVIDER_VIEWER,
        path: FmStr::new("/notes.txt"),
        extension: FmStr::new("txt"),
        pixels: 0,
        paths: FmStrList::EMPTY,
        argument: FmStr::EMPTY,
        reason: abi::PROVIDE_SAVE,
        text: FmStr::new("new text"),
    };
    // SAFETY: `raw` and its strings live for the test.
    let request = unsafe { ProvideRequest::from_raw(&raw) }.unwrap();
    assert_eq!(
        (request.kind, request.reason, request.text),
        (ProviderKind::Viewer, Some(ProvideReason::Save), "new text")
    );

    unsafe extern "C" fn sink(user: *mut std::ffi::c_void, data: *const FmProvided) {
        // SAFETY: `user` is the test's tuple; `data` is valid for the call.
        unsafe {
            let d = *data;
            *user.cast::<(u32, String, u32, String)>() = (d.kind, text(d.text), d.flags, text(d.caption));
        }
    }
    let answers = [
        (
            Provided::Text { text: "a\nb".into(), editable: true, caption: "UTF-8".into() },
            (abi::DATA_TEXT, "a\nb".into(), abi::TEXT_EDITABLE, "UTF-8".into()),
        ),
        (Provided::Saved, (abi::DATA_SAVED, String::new(), 0, String::new())),
        (Provided::Error("Disk full".into()), (abi::DATA_ERROR, String::new(), 0, "Disk full".into())),
    ];
    for (answer, expected) in answers {
        let mut out: (u32, String, u32, String) = Default::default();
        // SAFETY: `sink` matches what `out` is.
        unsafe { hand_over(&answer, (&raw mut out).cast(), sink) };
        assert_eq!(out, expected);
    }
}
