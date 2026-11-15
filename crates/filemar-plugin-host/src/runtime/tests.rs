//! The host runtime with a plugin built from the SDK and linked into the test: ABI, worker and dispatch end to end.

use super::*;
use crate::protocol::{Contribution, Invocation, LoadSpec, LogLevel};
use filemar_plugin_api::abi::{FmHostApi, FmPluginApi, FmStatus, MENU_FILES};
use filemar_plugin_api::{Command, Error, Host, MenuItem, MenuTargets, Plugin};
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Echo {
    host: Host,
}

impl Plugin for Echo {
    fn load(host: Host) -> Result<Self, String> {
        let greet = Command { id: "greet", title: "Greet", ..Command::default() };
        host.register_command(&greet).map_err(|e| e.to_string())?;
        if host.register_command(&greet) != Err(Error(FmStatus::DUPLICATE_ID)) {
            return Err("a duplicate id was accepted".into());
        }
        let item = MenuItem {
            id: "greet-menu",
            command: "greet",
            targets: MenuTargets::FILES,
            extensions: &["md"],
            ..MenuItem::default()
        };
        host.register_menu_item(&item).map_err(|e| e.to_string())?;
        if !host.storage_dir().is_dir() {
            return Err("no storage folder".into());
        }
        Ok(Echo { host })
    }

    fn invoke(&mut self, invocation: &filemar_plugin_api::Invocation<'_>) -> Result<(), String> {
        match invocation.command() {
            "greet" => {
                let selection: Vec<&str> = invocation.selection().collect();
                let text = format!("{}|{}|{:?}", invocation.folder(), selection.join(","), invocation.focused());
                self.host.info(&text);
                Ok(())
            }
            "drop" => self.host.unregister("greet").map_err(|e| e.to_string()),
            "panic" => panic!("boom"),
            other => Err(format!("unknown {other}")),
        }
    }
}

unsafe extern "C" fn echo_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Echo>(host) }
}

/// A plugin whose thread outlives it and keeps calling the host (what the API documents as a plugin's error).
struct Linger;

static LINGER_STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl Plugin for Linger {
    fn load(host: Host) -> Result<Self, String> {
        std::thread::spawn(move || {
            while !LINGER_STOP.load(std::sync::atomic::Ordering::Relaxed) {
                host.info("still here");
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        });
        Ok(Linger)
    }
}

unsafe extern "C" fn linger_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Linger>(host) }
}

pub(super) fn test_loader() -> Loader {
    Arc::new(|path: &Path| {
        if path == Path::new("echo") {
            Ok(Module::linked(echo_init))
        } else if path == Path::new("linger") {
            Ok(Module::linked(linger_init))
        } else {
            super::view_tests::linked(path)
                .or_else(|| super::api_tests::linked(path))
                .or_else(|| super::places_tests::linked(path))
                .or_else(|| super::api05_tests::linked(path))
                .or_else(|| super::viewer_tests::linked(path))
                .or_else(|| super::form_tests::linked(path))
                .or_else(|| super::file_tests::linked(path))
                .or_else(|| super::node_tests::linked(path))
                .or_else(|| super::node_ops_tests::linked(path))
                .or_else(|| super::job_tests::linked(path))
                .or_else(|| super::level_tests::linked(path))
                .or_else(|| super::recut_tests::linked(path))
                .or_else(|| super::stream_tests::linked(path))
                .or_else(|| super::surface_tests::linked(path))
                .or_else(|| super::canvas_tests::linked(path))
                .ok_or_else(|| "no such library".into())
        }
    })
}

pub(super) fn load(plugin: PluginKey, library: &str, storage: &Path) -> ToHost {
    ToHost::Load(LoadSpec {
        plugin,
        id: library.into(),
        library: PathBuf::from(library),
        storage_dir: storage.join(library),
        language: "en".into(),
        app_version: "9.9.9".into(),
        theme: crate::protocol::Theme::default(),
        settings: vec![("flag".into(), "false".into())],
        // The test plugins declare the oldest API this host runs (virtual folders without a scheme); the ones
        // of a newer API raise it.
        api_minor: filemar_plugin_api::abi::API_MINOR_MIN,
    })
}

fn invoke(call: u64, plugin: PluginKey, command: &str) -> ToHost {
    let invocation = Invocation {
        command: command.into(),
        folder: "/home".into(),
        selection: vec!["/home/a.md".into(), "/home/b.md".into()],
        focused: Some("/home/a.md".into()),
    };
    ToHost::Invoke { call, plugin, invocation }
}

/// Feeds `requests` to [`serve`], closes the input and returns everything the host sent.
pub(super) fn exchange(requests: &[ToHost]) -> Vec<FromHost> {
    let (mut wire, mut buf) = (Vec::new(), Vec::new());
    for request in requests {
        protocol::write_frame(&mut wire, request, &mut buf).unwrap();
    }
    let (out, rx) = channel();
    serve(wire.as_slice(), out, test_loader()).unwrap();
    rx.try_iter().collect()
}

#[test]
fn plugin_registers_runs_commands_and_unloads() {
    let storage = tempfile::tempdir().unwrap();
    let sent = exchange(&[
        load(1, "echo", storage.path()),
        invoke(10, 1, "greet"),
        invoke(11, 1, "drop"),
        invoke(12, 1, "panic"),
    ]);
    let greet = Contribution::Command {
        id: "greet".into(),
        title: "Greet".into(),
        description: "".into(),
        shortcut: "".into(),
    };
    let item = Contribution::MenuItem {
        id: "greet-menu".into(),
        command: "greet".into(),
        targets: MENU_FILES,
        extensions: vec!["md".into()],
        drive_kinds: 0,
        node_types: Vec::new(),
        parent: String::new(),
    };
    let expected_start = [
        FromHost::Contribute { plugin: 1, contribution: greet },
        FromHost::Contribute { plugin: 1, contribution: item },
        FromHost::Loaded { plugin: 1, result: Ok(()) },
        FromHost::Log {
            plugin: 1,
            level: LogLevel::Info,
            text: "/home|/home/a.md,/home/b.md|Some(\"/home/a.md\")".into(),
        },
        FromHost::Done { call: 10, ok: true },
        FromHost::Withdraw { plugin: 1, ids: vec!["greet-menu".into(), "greet".into()] },
        FromHost::Done { call: 11, ok: true },
    ];
    assert_eq!(&sent[..7], &expected_start);
    assert!(matches!(&sent[7], FromHost::Log { level: LogLevel::Error, text, .. } if text.contains("boom")));
    assert_eq!(&sent[8..], &[FromHost::Done { call: 12, ok: false }, FromHost::Unloaded { plugin: 1 }]);
}

#[test]
fn failed_load_answers_every_call() {
    let storage = tempfile::tempdir().unwrap();
    let sent = exchange(&[load(2, "missing", storage.path()), invoke(20, 2, "greet"), invoke(21, 9, "greet")]);
    assert_eq!(sent.len(), 4);
    assert!(sent.contains(&FromHost::Loaded { plugin: 2, result: Err("no such library".into()) }));
    assert!(sent.contains(&FromHost::Done { call: 20, ok: false }));
    assert!(sent.contains(&FromHost::Done { call: 21, ok: false }));
    assert!(sent.contains(&FromHost::Unloaded { plugin: 2 }));
}

/// A writer whose bytes the test reads back.
#[derive(Clone, Default)]
struct Wire(Arc<std::sync::Mutex<Vec<u8>>>);

impl Write for Wire {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_writer_merges_a_flood_of_progress_updates() {
    use crate::protocol::Action;
    let wire = Wire::default();
    let out = spawn_writer(wire.clone()).unwrap();
    let update = |step: u32| FromHost::Act {
        plugin: 1,
        action: Action::ProgressUpdate { id: 5, fraction: step as f32 / 1000.0, text: format!("step {step}") },
    };
    for step in 0..=1000 {
        out.send(update(step)).unwrap();
    }
    out.send(FromHost::Log { plugin: 1, level: LogLevel::Info, text: "done".into() }).unwrap();
    // The newest update goes out once the interval ended, even though nothing follows it.
    std::thread::sleep(pace::INTERVAL * 3);
    drop(out);
    let bytes = wire.0.lock().unwrap().clone();
    let (mut input, mut buf, mut sent) = (bytes.as_slice(), Vec::new(), Vec::new());
    while let Ok(message) = protocol::read_frame::<FromHost>(&mut input, &mut buf) {
        sent.push(message);
    }
    let updates: Vec<&FromHost> = sent.iter().filter(|m| matches!(m, FromHost::Act { .. })).collect();
    assert!(updates.len() <= 3, "{} updates sent", updates.len());
    assert_eq!(updates.first(), Some(&&update(0)));
    assert_eq!(updates.last(), Some(&&update(1000)));
    assert!(sent.contains(&FromHost::Log { plugin: 1, level: LogLevel::Info, text: "done".into() }));
}

#[test]
fn the_writer_goes_on_after_an_oversized_message() {
    use crate::protocol::Provided;
    let wire = Wire::default();
    let out = spawn_writer_within(wire.clone(), 1000).unwrap();
    let big = "x".repeat(2000);
    out.send(FromHost::Log { plugin: 3, level: LogLevel::Info, text: big.clone() }).unwrap();
    out.send(FromHost::Provided { call: 7, data: Some(Provided::Rows(vec![(big, String::new())])) }).unwrap();
    out.send(FromHost::Done { call: 8, ok: true }).unwrap();
    drop(out);
    std::thread::sleep(std::time::Duration::from_millis(200));
    let bytes = wire.0.lock().unwrap().clone();
    let (mut input, mut buf, mut sent) = (bytes.as_slice(), Vec::new(), Vec::new());
    while let Ok(message) = protocol::read_frame::<FromHost>(&mut input, &mut buf) {
        sent.push(message);
    }
    assert!(matches!(&sent[0], FromHost::Log { plugin: 3, level: LogLevel::Error, text } if text.contains("limit")));
    assert_eq!(sent[1..], [FromHost::Provided { call: 7, data: None }, FromHost::Done { call: 8, ok: true }]);
}

#[test]
fn a_thread_left_running_after_shutdown_sends_nothing() {
    let storage = tempfile::tempdir().unwrap();
    let (mut wire, mut buf) = (Vec::new(), Vec::new());
    for request in [load(4, "linger", storage.path()), ToHost::Unload { plugin: 4 }] {
        protocol::write_frame(&mut wire, &request, &mut buf).unwrap();
    }
    let (out, rx) = channel();
    serve(wire.as_slice(), out, test_loader()).unwrap();
    // The thread goes on calling the host for a while after the plugin was shut down.
    std::thread::sleep(std::time::Duration::from_millis(50));
    LINGER_STOP.store(true, std::sync::atomic::Ordering::Relaxed);
    let sent: Vec<FromHost> = rx.try_iter().collect();
    let unloaded = sent.iter().position(|m| *m == FromHost::Unloaded { plugin: 4 }).expect("unloaded");
    assert_eq!(unloaded, sent.len() - 1, "sent after the unload: {:?}", &sent[unloaded + 1..]);
}
