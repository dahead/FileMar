//! What the tests with the real host process share: the fault plugin, built once, and a harness around
//! [`PluginHost`].

// Each test file uses a part of it.
#![allow(dead_code)]

use filemar_plugin_host::client::{Heartbeat, HostConfig, HostEvent, Invocation, LossCause, PluginHost, PluginSpec};
use filemar_plugin_host::manifest::Process;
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

pub struct Harness {
    pub host: PluginHost,
    pub events: Receiver<HostEvent>,
    pub storage: tempfile::TempDir,
}

impl Harness {
    pub fn new(heartbeat: Heartbeat) -> Harness {
        let mut config = HostConfig::new(PathBuf::from(env!("CARGO_BIN_EXE_filemar-plugin-host")), "en".into());
        config.heartbeat = heartbeat;
        let (tx, events) = channel();
        let host = PluginHost::start(config, move |event| drop(tx.send(event))).expect("supervisor");
        Harness { host, events, storage: tempfile::tempdir().expect("temp dir") }
    }

    /// A plugin `id` from the fault library; `storage` names its storage folder (it picks faults while loading).
    pub fn spec(&self, id: &str, storage: &str) -> PluginSpec {
        PluginSpec {
            id: id.into(),
            library: fault_library().to_owned(),
            storage_dir: self.storage.path().join(storage),
            settings: Vec::new(),
            api_minor: filemar_plugin_api::abi::API_MINOR_MIN,
            process: Process::Shared,
        }
    }

    /// As [`Harness::spec`], in a host process of its own.
    pub fn own_spec(&self, id: &str, storage: &str) -> PluginSpec {
        PluginSpec { process: Process::Own, ..self.spec(id, storage) }
    }

    /// Collects events until one matches `done`; panics after 20 s.
    pub fn until(&self, done: impl Fn(&HostEvent) -> bool) -> Vec<HostEvent> {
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

    pub fn until_loaded(&self, plugin: &str) -> Vec<HostEvent> {
        self.until(|e| matches!(e, HostEvent::Loaded { plugin: p } if p == plugin))
    }

    pub fn invoke(&self, plugin: &str, command: &str) -> u64 {
        self.host.invoke(plugin, Invocation { command: command.into(), ..Invocation::default() })
    }
}

/// A heartbeat that reports a silent plugin after 300 ms.
pub fn quick() -> Heartbeat {
    Heartbeat { interval: Duration::from_millis(100), misses: 3 }
}

/// Whether `event` is the loss of a host process with `cause` that ran exactly `plugins` (in any order).
pub fn lost(event: &HostEvent, cause: LossCause, plugins: &[&str]) -> bool {
    let HostEvent::HostLost { cause: c, plugins: p } = event else { return false };
    let mut p: Vec<&str> = p.iter().map(String::as_str).collect();
    p.sort_unstable();
    *c == cause && p == plugins
}
