//! The real host process with a real plugin library (`tests/fault-plugin`): loading, calls, crashes and hangs.

mod common;

use common::{Harness, quick};
use filemar_plugin_host::client::{
    Answer, Contribution, Event, FileAsk, FolderPart, Heartbeat, HostEvent, JobMsg, ListInfo, LogLevel, LossCause,
    PluginHost, PluginSpec, Query, Reply, SelectionInfo, Text,
};
use std::time::Duration;

/// What `plugin` answers when asked `ask` about a file; `None`: it does not answer.
fn file_answer(host: &PluginHost, plugin: &str, ask: FileAsk) -> Option<Answer> {
    let (_, rx) = host.providers().file_job(plugin, ask);
    let mut last = None;
    while let Ok(message) = rx.recv_timeout(Duration::from_secs(10)) {
        if let JobMsg::Answer { answer, done } = message {
            last = answer;
            if done {
                break;
            }
        }
    }
    last
}

#[test]
fn a_folder_event_brings_the_parts_of_folder_data_from_the_plugin_thread() {
    let h = Harness::new(Heartbeat::default());
    h.host.set_plugins(vec![h.spec("faults", "faults")]);
    let events = h.until_loaded("faults");
    let subscribed = events.iter().any(
        |e| matches!(e, HostEvent::Subscribed { events, .. } if events & filemar_plugin_api::abi::EVENT_FOLDER != 0),
    );
    assert!(subscribed, "{events:#?}");
    let folder = tempfile::tempdir().expect("temp dir");
    for name in ["a.txt", "b.txt", "c.rs"] {
        std::fs::write(folder.path().join(name), "x").expect("write");
    }
    let path = folder.path().to_str().expect("UTF-8 path").to_owned();
    let event =
        Event::Folder { folder: path.clone(), reason: filemar_plugin_api::abi::FOLDER_SHOWN, names: Vec::new() };
    let call = h.host.send_event("faults", event);
    let status = |e: &HostEvent| matches!(e, HostEvent::FolderPart { part: FolderPart::Status(_), .. });
    let events = h.until(status);
    assert!(events.contains(&HostEvent::CallDone { call, ok: true }), "{events:#?}");
    let marks = events.iter().find_map(|e| match e {
        HostEvent::FolderPart { folder, part: FolderPart::Marks(marks), .. } if *folder == path => Some(marks),
        _ => None,
    });
    let mut names: Vec<&str> = marks.expect("marks").iter().map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names, ["a.txt", "b.txt"], "items of a real folder are named by their names");
    let text = HostEvent::FolderPart {
        plugin: "faults".into(),
        folder: path.clone(),
        part: FolderPart::Status("Fault plugin: 2 text files".into()),
    };
    assert_eq!(events.last(), Some(&text));
}

#[test]
fn queries_are_answered_and_requests_about_files_are_answered() {
    let h = Harness::new(Heartbeat::default());
    h.host.set_plugins(vec![h.spec("faults", "faults")]);
    h.until_loaded("faults");
    let call = h.invoke("faults", "query");
    for _ in 0..5 {
        let events = h.until(|e| matches!(e, HostEvent::Query { .. }));
        let Some(HostEvent::Query { query, request, .. }) = events.last() else { unreachable!() };
        let reply = match request {
            Query::List(_) => Reply::List(ListInfo { folder: "/w".into(), selected: vec![0], ..ListInfo::default() }),
            Query::Windows => Reply::Windows(Vec::new()),
            Query::Clipboard => Reply::FAILED,
            Query::Selections => Reply::Selections(vec![SelectionInfo::default()]),
            Query::Select(select) => Reply::ok(select.paths.len() as u64 + 1),
            other => panic!("unexpected {other:?}"),
        };
        h.host.reply(*query, reply);
    }
    let events = h.until(|e| matches!(e, HostEvent::CallDone { call: c, .. } if *c == call));
    assert_eq!(events.last(), Some(&HostEvent::CallDone { call, ok: true }), "{events:#?}");
    let status = events.iter().find_map(|e| if let HostEvent::Status { text, .. } = e { Some(text) } else { None });
    assert_eq!(
        status.map(String::as_str),
        Some("0 items, 1 selected in /w · 0 windows, 0 tabs · clipboard 0 files · light theme · 1 lists, 2 matched")
    );

    let file = h.storage.path().join("a.fault");
    std::fs::write(&file, "one\ntwo\n").expect("write");
    let path = file.to_string_lossy().into_owned();
    let preview = FileAsk::Preview { provider: "fault-preview".into(), path: path.clone() };
    let data = file_answer(&h.host, "faults", preview);
    let Some(Answer::Document { lines, caption, .. }) = data else { panic!("{data:?}") };
    assert_eq!((lines.len(), caption.as_str()), (4, "2 lines"));
    // The file in a tab of its own, then saved.
    let viewer = FileAsk::Viewer { provider: "fault-viewer".into(), path: path.clone(), refresh: false };
    let text = Text { text: "one\ntwo\n".into(), editable: true, caption: "Fault file".into() };
    assert_eq!(file_answer(&h.host, "faults", viewer), Some(Answer::Text(text)));
    let save = FileAsk::Save { provider: "fault-viewer".into(), path, text: "three\n".into() };
    assert_eq!(file_answer(&h.host, "faults", save), Some(Answer::Done));
    assert_eq!(std::fs::read_to_string(&file).expect("read"), "three\n");
    let nobody = FileAsk::Preview { provider: "fault-preview".into(), path: "/a.fault".into() };
    assert!(file_answer(&h.host, "nobody", nobody).is_none());
}

#[test]
fn plugins_hear_about_the_exit_before_the_host_ends() {
    let h = Harness::new(Heartbeat::default());
    h.host.set_plugins(vec![h.spec("faults", "faults")]);
    h.until_loaded("faults");
    let marker = h.storage.path().join("faults").join("exited");
    h.host.broadcast(Event::App(filemar_plugin_api::abi::APP_EXITING));
    let Harness { host, storage, .. } = h;
    host.shutdown(Duration::from_secs(10));
    assert!(marker.exists(), "the plugin did not get the exit event");
    drop(storage);
}

#[test]
fn plugin_registers_and_runs_commands_in_the_host_process() {
    let h = Harness::new(Heartbeat::default());
    h.host.set_plugins(vec![h.spec("faults", "faults")]);
    let events = h.until_loaded("faults");
    let commands = events
        .iter()
        .filter(|e| matches!(e, HostEvent::Contributed { contribution: Contribution::Command { .. }, .. }));
    assert_eq!(commands.count(), 13);
    let menu_items = events
        .iter()
        .filter(|e| matches!(e, HostEvent::Contributed { contribution: Contribution::MenuItem { .. }, .. }));
    assert_eq!(menu_items.count(), 5, "files, folders, the background, optical drives and a node type");
    let places = events.iter().filter(|e| {
        matches!(
            e,
            HostEvent::Contributed {
                contribution: Contribution::SidebarSection { .. } | Contribution::VirtualFolder(_),
                ..
            }
        )
    });
    assert_eq!(places.count(), 3, "a section and two roots");
    let texts = events.iter().find_map(|e| match e {
        HostEvent::Contributed { contribution: Contribution::Profile(p), .. } if p.id == "texts-view" => Some(p),
        _ => None,
    });
    let texts = texts.expect("the profile of the text files");
    assert_eq!((texts.sort.as_str(), texts.group_by.as_str()), ("initial", "fault"));
    assert_eq!(texts.view, filemar_plugin_api::abi::VIEW_DETAILS);

    let call = h.invoke("faults", "ok");
    let events = h.until(|e| matches!(e, HostEvent::CallDone { call: c, .. } if *c == call));
    assert_eq!(events.last(), Some(&HostEvent::CallDone { call, ok: true }));
    let log = HostEvent::Log { plugin: "faults".into(), level: LogLevel::Info, text: "ok".into() };
    assert!(events.contains(&log), "{events:#?}");
    assert!(events.iter().any(|e| matches!(e, HostEvent::Status { error: false, .. })), "{events:#?}");

    let call = h.invoke("faults", "fail");
    let events = h.until(|e| matches!(e, HostEvent::CallDone { call: c, .. } if *c == call));
    assert_eq!(events.last(), Some(&HostEvent::CallDone { call, ok: false }));
    assert!(events.iter().any(|e| matches!(e, HostEvent::Log { level: LogLevel::Error, .. })), "{events:#?}");
}

#[test]
fn emptying_the_list_ends_the_host_and_answers_idle() {
    let h = Harness::new(Heartbeat::default());
    h.host.set_plugins(vec![h.spec("faults", "faults")]);
    h.until_loaded("faults");
    h.host.set_plugins(Vec::new());
    let events = h.until(|e| *e == HostEvent::Idle);
    assert!(events.contains(&HostEvent::Unloaded { plugin: "faults".into() }), "{events:#?}");
}

#[test]
fn crashing_plugin_is_disabled_and_the_others_load_again() {
    let h = Harness::new(Heartbeat::default());
    h.host.set_plugins(vec![h.spec("bad", "bad"), h.spec("good", "good")]);
    h.until(|e| matches!(e, HostEvent::Loaded { .. }));
    h.until(|e| matches!(e, HostEvent::Loaded { .. }));

    let call = h.invoke("bad", "crash");
    let events = h.until_loaded("good");
    assert!(events.contains(&HostEvent::CallDone { call, ok: false }), "{events:#?}");
    assert!(events.iter().any(|e| common::lost(e, LossCause::Crash, &["bad", "good"])), "{events:#?}");
    assert!(events.contains(&HostEvent::Disabled { plugin: "bad".into(), cause: LossCause::Crash }), "{events:#?}");
    assert!(!events.contains(&HostEvent::Loaded { plugin: "bad".into() }), "{events:#?}");
}

#[test]
fn a_hanging_call_is_reported_and_the_user_waits_or_gives_up() {
    let h = Harness::new(quick());
    h.host.set_plugins(vec![h.spec("slow", "slow"), h.spec("good", "good")]);
    // Both load on threads of their own: either may be first.
    h.until(|e| matches!(e, HostEvent::Loaded { .. }));
    h.until(|e| matches!(e, HostEvent::Loaded { .. }));
    let call = h.invoke("slow", "hang");
    let silent = HostEvent::NotResponding { plugin: Some("slow".into()) };
    let events = h.until(|e| *e == silent);
    assert!(!events.iter().any(|e| matches!(e, HostEvent::HostLost { .. })), "nothing ends by itself: {events:#?}");
    // A request about a file does not wait for a plugin that does not respond; the other plugin works on.
    let ask = FileAsk::Preview { provider: "fault-preview".into(), path: "/a.fault".into() };
    assert!(file_answer(&h.host, "slow", ask).is_none());
    let ok = h.invoke("good", "ok");
    h.until(|e| *e == HostEvent::CallDone { call: ok, ok: true });
    // Waiting on: the question comes again.
    h.host.keep_waiting(Some("slow"));
    let events = h.until(|e| *e == silent);
    assert!(!events.iter().any(|e| matches!(e, HostEvent::HostLost { .. })), "{events:#?}");
    // Giving up: the host starts again without the plugin.
    h.host.give_up(Some("slow"));
    let events = h.until_loaded("good");
    assert!(events.contains(&HostEvent::CallDone { call, ok: false }), "{events:#?}");
    assert!(events.iter().any(|e| common::lost(e, LossCause::Hang, &["good", "slow"])), "{events:#?}");
    assert!(events.contains(&HostEvent::Disabled { plugin: "slow".into(), cause: LossCause::Hang }), "{events:#?}");
    assert!(!events.contains(&HostEvent::Loaded { plugin: "slow".into() }), "{events:#?}");
}

#[test]
fn a_long_call_that_beats_is_not_reported() {
    let h = Harness::new(quick());
    h.host.set_plugins(vec![h.spec("faults", "faults")]);
    h.until_loaded("faults");
    // Three seconds in one call, ten times the limit of the heartbeat.
    let call = h.invoke("faults", "busy");
    let events = h.until(|e| matches!(e, HostEvent::CallDone { call: c, .. } if *c == call));
    assert_eq!(events.last(), Some(&HostEvent::CallDone { call, ok: true }));
    assert!(!events.iter().any(|e| matches!(e, HostEvent::NotResponding { .. })), "{events:#?}");
}

#[test]
fn crash_while_loading_disables_the_plugin() {
    let h = Harness::new(Heartbeat::default());
    h.host.set_plugins(vec![h.spec("crashy", "crash-on-load")]);
    let events = h.until(|e| matches!(e, HostEvent::Disabled { .. }));
    assert_eq!(events.last(), Some(&HostEvent::Disabled { plugin: "crashy".into(), cause: LossCause::Crash }));
}

#[test]
fn a_hang_while_loading_is_reported_and_giving_up_disables_the_plugin() {
    let h = Harness::new(quick());
    h.host.set_plugins(vec![h.spec("stuck", "hang-on-load")]);
    h.until(|e| *e == HostEvent::NotResponding { plugin: Some("stuck".into()) });
    h.host.give_up(Some("stuck"));
    let events = h.until(|e| matches!(e, HostEvent::Disabled { .. }));
    assert_eq!(events.last(), Some(&HostEvent::Disabled { plugin: "stuck".into(), cause: LossCause::Hang }));
}

#[test]
fn missing_library_fails_to_load_and_an_empty_list_unloads() {
    let h = Harness::new(Heartbeat::default());
    let missing = PluginSpec { library: h.storage.path().join("missing.so"), ..h.spec("missing", "missing") };
    h.host.set_plugins(vec![missing, h.spec("faults", "faults")]);
    // Both load on threads of their own: either answer may come first.
    let failed = |e: &HostEvent| matches!(e, HostEvent::LoadFailed { plugin, .. } if plugin == "missing");
    let loaded = |e: &HostEvent| matches!(e, HostEvent::Loaded { plugin } if plugin == "faults");
    let mut events = h.until(|e| failed(e) || loaded(e));
    if events.iter().any(failed) {
        events.extend(h.until(loaded));
    } else {
        events.extend(h.until(failed));
    }
    assert!(events.iter().any(failed) && events.iter().any(loaded), "{events:#?}");

    h.host.set_plugins(Vec::new());
    let events = h.until(|e| matches!(e, HostEvent::Unloaded { .. }));
    assert_eq!(events.last(), Some(&HostEvent::Unloaded { plugin: "faults".into() }));
}
