//! One plugin on a thread of its own: loads it, runs its calls one at a time, shuts it down.

use super::host_api::{ContextSpec, HostContext, HostShared};
use super::loader::{Loader, Module};
use super::provide;
use super::pulse::Pulse;
use crate::protocol::{Ask, CallId, Event, FileAsk, FromHost, Invocation, LoadSpec, LogLevel, ProvideRequest};
use filemar_plugin_api::abi::{FmInvocation, FmPluginApi, FmStatus, FmStr, FmStrList};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

/// Work for a plugin's thread.
pub enum Job {
    Invoke(CallId, Invocation),
    Event(CallId, Event),
    Provide(CallId, ProvideRequest),
    Ask(CallId, Ask),
    AskFile(CallId, FileAsk),
    Unload,
}

/// Handle to a plugin's thread.
pub struct Worker {
    jobs: Sender<Job>,
    thread: JoinHandle<()>,
    pulse: Arc<Pulse>,
}

impl Worker {
    /// Starts the thread, which loads the plugin and answers [`FromHost::Loaded`].
    pub fn spawn(
        spec: LoadSpec,
        loader: Loader,
        out: Sender<FromHost>,
        shared: Arc<HostShared>,
    ) -> std::io::Result<Worker> {
        let (jobs, rx) = channel();
        let pulse = Arc::new(Pulse::default());
        // Loading runs the plugin's code already.
        pulse.busy(true);
        let beating = pulse.clone();
        let thread = std::thread::Builder::new()
            .name(format!("plugin {}", spec.id))
            .spawn(move || run(spec, &loader, &out, &rx, shared, beating))?;
        Ok(Worker { jobs, thread, pulse })
    }

    /// One heartbeat request: the requests in a row the plugin has left unanswered.
    pub fn asked(&self) -> u32 {
        self.pulse.asked()
    }

    pub fn send(&self, job: Job) {
        // The thread only ends after `Unload`; a send after that has nobody to answer and is dropped.
        let _ = self.jobs.send(job);
    }

    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }
}

/// A started plugin: the context its host table points to and its own table.
///
/// Once `init` ran, the context and the library are never freed while the host runs: a thread the plugin did not
/// stop may still call the host or run the library's code after `shutdown`. The closed context ignores it. A plugin
/// turned on again is loaded from the same, still mapped library (Linux keeps a Rust library mapped anyway); the
/// host's files are only changed while it does not run.
pub(super) struct Running {
    pub api: FmPluginApi,
    pub context: &'static HostContext,
}

fn run(
    spec: LoadSpec,
    loader: &Loader,
    out: &Sender<FromHost>,
    jobs: &Receiver<Job>,
    shared: Arc<HostShared>,
    pulse: Arc<Pulse>,
) {
    let plugin = spec.plugin;
    let running = start(spec, loader, out, shared, pulse.clone());
    let _ = out.send(FromHost::Loaded { plugin, result: running.as_ref().map(|_| ()).map_err(Clone::clone) });
    let running = running.ok();
    loop {
        // Between its calls the thread is the host's: nothing of the plugin can hang here.
        pulse.busy(false);
        let Ok(job) = jobs.recv() else { break };
        pulse.busy(true);
        match job {
            Job::Invoke(call, invocation) => {
                let ok = running.as_ref().is_some_and(|r| invoke(r, &invocation));
                let _ = out.send(FromHost::Done { call, ok });
            }
            Job::Event(call, event) => {
                let ok = running.as_ref().is_some_and(|r| super::events::deliver(r, &event));
                let _ = out.send(FromHost::Done { call, ok });
            }
            Job::Provide(call, request) => {
                let data = running.as_ref().and_then(|r| provide::ask(r, &request));
                let _ = out.send(FromHost::Provided { call, data });
            }
            Job::Ask(call, ask) => {
                // The request is a job: the plugin answers it through the host, from this call or later.
                let taken = running.as_ref().is_some_and(|r| super::ask::ask(r, call, &ask));
                let _ = out.send(FromHost::Asked { call, taken });
            }
            Job::AskFile(call, ask) => {
                let taken = running.as_ref().is_some_and(|r| super::ask_file::ask(r, call, &ask));
                let _ = out.send(FromHost::Asked { call, taken });
            }
            Job::Unload => break,
        }
    }
    pulse.busy(true);
    if let Some(running) = running {
        // SAFETY: the table came from the plugin's `init`; `shutdown` is the last call into it.
        unsafe { (running.api.shutdown)(running.api.plugin) };
        running.context.close();
    }
    pulse.busy(false);
    let _ = out.send(FromHost::Unloaded { plugin });
}

fn start(
    spec: LoadSpec,
    loader: &Loader,
    out: &Sender<FromHost>,
    shared: Arc<HostShared>,
    pulse: Arc<Pulse>,
) -> Result<Running, String> {
    let module = loader(&spec.library)?;
    module.check_version()?;
    std::fs::create_dir_all(&spec.storage_dir)
        .map_err(|e| format!("cannot create the storage folder {}: {e}", spec.storage_dir.display()))?;
    let storage_dir = spec.storage_dir.to_str().ok_or("the storage folder's path is not UTF-8")?.to_owned();
    let context_spec = ContextSpec {
        plugin: spec.plugin,
        id: spec.id.clone(),
        storage_dir,
        plugin_dir: spec.library.parent().map(std::path::Path::to_path_buf).unwrap_or_default(),
        language: spec.language,
        app_version: spec.app_version,
        theme: spec.theme,
        settings: spec.settings,
        api_minor: filemar_plugin_api::abi::unpack_version(module.api_version).1.min(spec.api_minor),
        pulse,
    };
    // Never freed, see `Running`.
    let module: &'static Module = Box::leak(Box::new(module));
    let context: &'static HostContext = Box::leak(Box::new(HostContext::new(context_spec, out.clone(), shared)));
    let table = context.table();
    // SAFETY: the context `table` points to and the library live for the rest of the process; the plugin may keep
    // the table pointer only for the duration of `init` – it copies what it needs.
    let api = unsafe { (module.init)(&table) };
    if api.is_null() {
        context.close();
        return Err("the plugin did not start (see its log)".into());
    }
    // SAFETY: a non-null table from `init`, valid until `shutdown`, starting with its size.
    let Ok(api) = (unsafe { super::host_api::read(api) }) else {
        context.log(LogLevel::Error, "the plugin's function table is too small".into());
        context.close();
        return Err("incompatible plugin".into());
    };
    Ok(Running { api, context })
}

fn invoke(running: &Running, invocation: &Invocation) -> bool {
    let selection: Vec<FmStr> = invocation.selection.iter().map(|s| FmStr::new(s)).collect();
    let raw = FmInvocation {
        size: size_of::<FmInvocation>(),
        command: FmStr::new(&invocation.command),
        folder: FmStr::new(&invocation.folder),
        selection: FmStrList::new(&selection),
        focused: invocation.focused.as_deref().map_or(FmStr::EMPTY, FmStr::new),
    };
    // SAFETY: a live plugin table; `raw` and every string it points to live for the call; calls are serialized
    // because only this thread calls the plugin.
    unsafe { (running.api.invoke)(running.api.plugin, &raw) == FmStatus::OK }
}
