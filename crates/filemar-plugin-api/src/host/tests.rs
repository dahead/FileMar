//! Tests of the SDK's wrappers: what they hand to the host (raw structs) and what they make of the host's answers
//! (sinks, events).

use super::general::commands_sink;
use super::ops::trash_sink;
use super::select::selections_sink;
use crate::abi::{self, FmCommandInfo, FmListRef, FmSelectionInfo, FmStr, FmStrList, FmTrashItem};
use crate::{Attributes, CommandInfo, Event, FolderReason, ListRef, Pane, SelectionInfo, TrashId, TrashItem};

fn text(s: FmStr) -> String {
    // SAFETY: as `texts`.
    unsafe { s.as_str() }.unwrap().to_owned()
}

fn list_ref(r: FmListRef) -> (usize, String, u64, u32) {
    (r.size, text(r.window), r.tab, r.pane)
}

#[test]
fn list_refs_name_the_list() {
    let active = ListRef::ACTIVE.raw();
    assert_eq!(list_ref(active), (size_of::<FmListRef>(), String::new(), 0, abi::PANE_ACTIVE));
    assert_eq!(list_ref(ListRef::tab(7).raw()), (size_of::<FmListRef>(), String::new(), 7, abi::PANE_TAB));
    assert_eq!(list_ref(ListRef::second("w1").raw()), (size_of::<FmListRef>(), "w1".into(), 0, abi::PANE_SECOND));
}

#[test]
fn attributes_set_and_clear_their_flags_and_keep_unnamed_times() {
    let attributes =
        Attributes { readonly: Some(true), hidden: Some(false), modified: Some(86_400), ..Default::default() };
    let a = attributes.raw();
    assert_eq!((a.set, a.clear), (abi::ATTR_READONLY, abi::ATTR_HIDDEN));
    assert_eq!((a.modified, a.accessed, a.created), (86_400, abi::ATTR_TIME_KEEP, abi::ATTR_TIME_KEEP));
    assert_eq!(Attributes::default().raw(), abi::FmAttributes::KEEP);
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
fn selection_folder_and_job_progress_events_are_read() {
    let paths = [FmStr::new("/d/a")];
    let raw = abi::FmSelectionEvent {
        size: size_of::<abi::FmSelectionEvent>(),
        window: FmStr::new("w"),
        tab: 8,
        pane: abi::PANE_TAB,
        folder: FmStr::new("/d"),
        count: 1,
        paths: FmStrList::new(&paths),
        focused: FmStr::new("/d/a"),
    };
    // SAFETY: `raw` and its strings live for the test.
    let selection = unsafe { Event::from_kind(abi::EVENT_SELECTION, (&raw const raw).cast()) };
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
    let raw = abi::FmFolderEvent {
        size: size_of::<abi::FmFolderEvent>(),
        folder: FmStr::new("/d"),
        reason: abi::FOLDER_CHANGED,
        names: FmStrList::new(&names),
    };
    // SAFETY: as above.
    let folder = unsafe { Event::from_kind(abi::EVENT_FOLDER, (&raw const raw).cast()) };
    let expected = Event::Folder { folder: "/d", reason: FolderReason::Changed, names: vec!["a.txt", "b.txt"] };
    assert_eq!(folder, Some(expected));

    let raw = abi::FmJobProgressEvent {
        size: size_of::<abi::FmJobProgressEvent>(),
        job: 4,
        fraction: 0.5,
        done: 10,
        total: 20,
        item: FmStr::new("/x"),
    };
    // SAFETY: as above.
    let progress = unsafe { Event::from_kind(abi::EVENT_JOB_PROGRESS, (&raw const raw).cast()) };
    let expected = Event::JobProgress { job: 4, fraction: Some(0.5), done: 10, total: 20, item: "/x" };
    assert_eq!(progress, Some(expected));
    let unknown = abi::FmJobProgressEvent { fraction: -1.0, ..raw };
    // SAFETY: as above.
    let unknown = unsafe { Event::from_kind(abi::EVENT_JOB_PROGRESS, (&raw const unknown).cast()) };
    assert!(matches!(unknown, Some(Event::JobProgress { fraction: None, .. })));
}
