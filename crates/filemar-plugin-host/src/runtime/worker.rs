//! One plugin on a thread of its own: loads it, runs its calls one at a time, shuts it down.

use super::host_api::{ContextSpec, HostContext, HostShared};
use super::loader::{Loader, Module};
use super::provide;
use super::pulse::Pulse;
use crate::protocol::{CallId, Event, FromHost, Invocation, LoadSpec, LogLevel, ProvideRequest};
use filemar_plugin_api::abi::{EVENT_PATHS_MAX, FmEvent, FmInvocation, FmPluginApi, FmStatus, FmStr, FmStrList};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

/// Work for a plugin's thread.
pub enum Job {
    Invoke(CallId, Invocation),
    Event(CallId, Event),
    Provide(CallId, ProvideRequest),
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
                let ok = running.as_ref().is_some_and(|r| deliver(r, &event));
                let _ = out.send(FromHost::Done { call, ok });
            }
            Job::Provide(call, request) => {
                // A request about a virtual file system is a job: the plugin may answer it from its own thread,
                // even before this call returns `Pending`.
                let job = running.as_ref().filter(|_| is_job(&request));
                if let Some(r) = job {
                    r.context.open_job(call, super::host_api::JobTopic::of(&request));
                }
                let data = running.as_ref().and_then(|r| provide::ask(r, call, &request));
                if let (Some(r), true) = (job, data != Some(crate::protocol::Provided::Pending)) {
                    r.context.close_job(call);
                }
                let _ = out.send(FromHost::Provided { call, data });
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

/// Whether `request` is about a virtual file system (its level, or an entry a provider is asked about).
fn is_job(request: &ProvideRequest) -> bool {
    filemar_core::virtual_folder::vfs_level(std::path::Path::new(&request.path)).is_some()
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

/// Updates what the host keeps for the plugin (theme, language, settings, cancelled progress), then hands `event`
/// to the plugin if it subscribed to it (answers always); false if it has no event handler.
fn deliver(running: &Running, event: &Event) -> bool {
    let ctx = &running.context;
    match event {
        Event::Theme(theme) => ctx.set_theme(*theme),
        Event::Language(language) => ctx.set_language(language),
        Event::Setting { id, value } => ctx.set_setting_value(id.clone(), value.clone()),
        Event::ProgressCancelled(id) => ctx.cancel_progress(*id),
        Event::JobCancelled(job) => ctx.close_job(*job),
        _ => {}
    }
    let Some(handler) = running.api.event else { return false };
    if !event.always() && !ctx.subscribed_to(event.flag()) {
        return true;
    }
    let mut raw = FmEvent {
        size: size_of::<FmEvent>(),
        kind: event.flag(),
        reason: 0,
        folder: FmStr::EMPTY,
        window: FmStr::EMPTY,
        tab: 0,
        id: 0,
        value: 0,
        choice: -1,
        text: FmStr::EMPTY,
        name: FmStr::EMPTY,
        paths: FmStrList::EMPTY,
        pane: 0,
        fraction: 0.0,
        done_bytes: 0,
        total_bytes: 0,
        fields: FmStrList::EMPTY,
        values: FmStrList::EMPTY,
    };
    let paths: Vec<FmStr>;
    let values: Vec<FmStr>;
    // More names or paths than the API allows say as little as none: the plugin reads the folder or the selection.
    let listed = |all: &[String]| -> Vec<FmStr> {
        if all.len() > EVENT_PATHS_MAX { Vec::new() } else { all.iter().map(|p| FmStr::new(p)).collect() }
    };
    match event {
        Event::Folder { folder, reason, names } => {
            paths = listed(names);
            (raw.folder, raw.reason, raw.paths) = (FmStr::new(folder), *reason, FmStrList::new(&paths));
        }
        Event::Selection { window, tab, pane, folder, count, paths: selected, focused } => {
            paths = listed(selected);
            (raw.window, raw.tab, raw.pane) = (FmStr::new(window), *tab, *pane);
            raw.value = i64::try_from(*count).unwrap_or(i64::MAX);
            (raw.folder, raw.paths, raw.text) = (FmStr::new(folder), FmStrList::new(&paths), FmStr::new(focused));
        }
        Event::Tab { window, tab, folder } => {
            (raw.window, raw.tab, raw.folder) = (FmStr::new(window), *tab, FmStr::new(folder));
        }
        Event::Theme(_) => {}
        Event::Language(language) => raw.text = FmStr::new(language),
        Event::App(reason) => raw.reason = *reason,
        Event::Dialog { id, button, text, choice, values: answered } => {
            (raw.id, raw.value, raw.text, raw.choice) = (*id, *button, FmStr::new(text), *choice);
            // A form's ids and values as two lists (only a plugin of API 0.9 shows forms).
            paths = answered.iter().map(|(f, _)| FmStr::new(f)).collect();
            values = answered.iter().map(|(_, v)| FmStr::new(v)).collect();
            (raw.fields, raw.values) = (FmStrList::new(&paths), FmStrList::new(&values));
        }
        Event::Operation { id, result, text } => (raw.id, raw.reason, raw.text) = (*id, *result, FmStr::new(text)),
        Event::OperationProgress { id, fraction, text, done_bytes, total_bytes } => {
            (raw.id, raw.fraction, raw.text) =
                (*id, if fraction.is_finite() { *fraction } else { -1.0 }, FmStr::new(text));
            (raw.done_bytes, raw.total_bytes) = (*done_bytes, *total_bytes);
        }
        Event::ProgressCancelled(id) => raw.id = *id,
        Event::Setting { id, value } => (raw.name, raw.text) = (FmStr::new(id), FmStr::new(value)),
        Event::DialogChanged { id, field, value } => {
            (raw.id, raw.name, raw.text) = (*id, FmStr::new(field), FmStr::new(value));
        }
        Event::JobCancelled(job) | Event::JobPaused(job) | Event::JobResumed(job) => raw.id = *job,
        Event::FolderReleased { path } => raw.folder = FmStr::new(path),
    }
    // SAFETY: as `invoke`.
    unsafe { handler(running.api.plugin, &raw) };
    true
}
