//! The real host process with a real plugin library (`tests/fault-plugin`): loading, calls, crashes and hangs.

use filemar_plugin_host::client::{
    Contribution, Event, Heartbeat, HostConfig, HostEvent, Invocation, ListInfo, LogLevel, LossCause, PluginHost,
    PluginSpec, ProvideRequest, Provided, Query, Reply, SelectionInfo,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// Builds the fault plugin once into its own target folder (the workspace's is locked while tests run).
fn fault_library() -> &'static Path {
    static LIBRARY: OnceLock<PathBuf> = OnceLock::new();
    LIBRARY.get_or_init(|| {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fault-plugin/Cargo.toml");
        let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fault-plugin");
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let status = Command::new(cargo)
            .args(["build", "--quiet", "--manifest-path"])
            .arg(&manifest)
            .arg("--target-dir")
            .arg(&target)
            .status()
            .expect("running cargo");
        assert!(status.success(), "building the fault plugin failed");
        use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
        target.join("debug").join(format!("{DLL_PREFIX}filemar_fault_plugin{DLL_SUFFIX}"))
    })
}

struct Harness {
    host: PluginHost,
    events: Receiver<HostEvent>,
    storage: tempfile::TempDir,
}

impl Harness {
    fn new(heartbeat: Heartbeat) -> Harness {
        let mut config = HostConfig::new(PathBuf::from(env!("CARGO_BIN_EXE_filemar-plugin-host")), "en".into());
        config.heartbeat = heartbeat;
        let (tx, events) = channel();
        let host = PluginHost::start(config, move |event| drop(tx.send(event))).expect("supervisor");
        Harness { host, events, storage: tempfile::tempdir().expect("temp dir") }
    }

    /// A plugin `id` from the fault library; `storage` names its storage folder (it picks faults while loading).
    fn spec(&self, id: &str, storage: &str) -> PluginSpec {
        PluginSpec {
            id: id.into(),
            library: fault_library().to_owned(),
            storage_dir: self.storage.path().join(storage),
            settings: Vec::new(),
            api_minor: filemar_plugin_api::abi::API_MINOR_MIN,
        }
    }

    /// Collects events until one matches `done`; panics after 20 s.
    fn until(&self, done: impl Fn(&HostEvent) -> bool) -> Vec<HostEvent> {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut seen = Vec::new();
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let event = self.events.recv_timeout(left).unwrap_or_else(|_| panic!("timed out; events: {seen:#?}"));
            let found = done(&event);
            seen.push(event);
            if found {
                return seen;
            }
        }
    }

    fn until_loaded(&self, plugin: &str) -> Vec<HostEvent> {
        self.until(|e| matches!(e, HostEvent::Loaded { plugin: p } if p == plugin))
    }

    fn invoke(&self, plugin: &str, command: &str) -> u64 {
        self.host.invoke(plugin, Invocation { command: command.into(), ..Invocation::default() })
    }
}

#[test]
fn a_folder_event_brings_folder_data_from_the_plugin_thread() {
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
    let events = h.until(|e| matches!(e, HostEvent::FolderData { .. }));
    assert!(events.contains(&HostEvent::CallDone { call, ok: true }), "{events:#?}");
    let Some(HostEvent::FolderData { data, .. }) = events.last() else { unreachable!() };
    let mut names: Vec<&str> = data.marks.iter().map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        (data.folder.as_str(), names, data.status.as_str()),
        (path.as_str(), vec!["a.txt", "b.txt"], "Fault plugin: 2 text files")
    );
}

#[test]
fn queries_are_answered_and_providers_hand_over_data() {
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
    let request = ProvideRequest {
        provider: "fault-preview".into(),
        kind: filemar_plugin_api::abi::PROVIDER_PREVIEW,
        path: file.to_string_lossy().into_owned(),
        ..ProvideRequest::default()
    };
    let data = h.host.providers().provide("faults", request);
    let Some(Provided::Document { lines, caption, .. }) = data else { panic!("{data:?}") };
    assert_eq!((lines.len(), caption.as_str()), (4, "2 lines"));
    // API 0.7: the file in a tab of its own, then saved.
    let viewer = |reason, text: &str| ProvideRequest {
        provider: "fault-viewer".into(),
        kind: filemar_plugin_api::abi::PROVIDER_VIEWER,
        path: file.to_string_lossy().into_owned(),
        reason,
        text: text.into(),
        ..ProvideRequest::default()
    };
    let data = h.host.providers().provide("faults", viewer(filemar_plugin_api::abi::PROVIDE_FIRST, ""));
    let text = Provided::Text { text: "one\ntwo\n".into(), editable: true, caption: "Fault file".into() };
    assert_eq!(data, Some(text));
    let data = h.host.providers().provide("faults", viewer(filemar_plugin_api::abi::PROVIDE_SAVE, "three\n"));
    assert_eq!(data, Some(Provided::Saved));
    assert_eq!(std::fs::read_to_string(&file).expect("read"), "three\n");
    let none = h.host.providers().provide("nobody", ProvideRequest::default());
    assert!(none.is_none());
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

/// A heartbeat that reports a silent plugin after 300 ms.
fn quick() -> Heartbeat {
    Heartbeat { interval: Duration::from_millis(100), misses: 3 }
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
    assert_eq!(menu_items.count(), 4);
    let places = events.iter().filter(|e| {
        matches!(
            e,
            HostEvent::Contributed {
                contribution: Contribution::SidebarSection { .. } | Contribution::VirtualFolder(_),
                ..
            } | HostEvent::SidebarEntries { .. }
        )
    });
    assert_eq!(places.count(), 4, "section, two virtual folders and the section's entries");
    let folder = events.iter().find_map(|e| match e {
        HostEvent::Contributed { contribution: Contribution::VirtualFolder(f), .. } => Some(f),
        _ => None,
    });
    let folder = folder.expect("the virtual folder");
    assert_eq!(folder.flags & filemar_plugin_api::abi::VIRTUAL_EDITABLE, filemar_plugin_api::abi::VIRTUAL_EDITABLE);
    assert_eq!((folder.sort.as_str(), folder.group_by.as_str()), ("plugin:initial", "fault"));
    assert_eq!(folder.view, filemar_plugin_api::abi::VIEW_DETAILS);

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
    assert!(events.contains(&HostEvent::HostLost { cause: LossCause::Crash }), "{events:#?}");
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
    // A provider call does not wait for a plugin that does not respond; the other plugin works on.
    assert!(h.host.providers().provide("slow", ProvideRequest::default()).is_none());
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
    assert!(events.contains(&HostEvent::HostLost { cause: LossCause::Hang }), "{events:#?}");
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
