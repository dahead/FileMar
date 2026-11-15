//! Jobs and events through the runtime: work a plugin starts, the file operations it asks for – one function each –,
//! and events as structs of their own.

use super::tests::{exchange, load};
use super::*;
use crate::protocol::kinds::{OP_COPY, OP_NEW_FOLDER, OP_RENAME_MANY};
use crate::protocol::{Action, Event, FileOperation, Invocation};
use filemar_plugin_api::abi::{self, EVENT_JOB_PROGRESS, FmHostApi, FmPluginApi, FmStatus, RESULT_FAILED};
use filemar_plugin_api::{
    Conflict, Error, Events, FileOperation as Operation, Host, JobShow, OperationOptions, Plugin,
};
use std::path::Path;

struct Jobs {
    host: Host,
}

/// The number of the `n`th job a plugin started in one run of the host.
const fn started(n: u64) -> u64 {
    1 << 63 | n
}

impl Jobs {
    fn work(&self) -> Result<(), Error> {
        let job = self.host.job_start("Scan", JobShow { cancellable: true, status_bar: false })?;
        self.host.job_progress(job, Some(0.5), 0, 0, "a.txt")
    }

    fn operations(&self) -> Result<(), String> {
        let host = &self.host;
        let options = OperationOptions { conflict: Conflict::Skip, select: true, ..OperationOptions::default() };
        let copy = host.operation(&Operation::Copy { sources: &["/a"], target: "/b" }, &options);
        let rename = host.operation(&Operation::Rename { source: "/a", name: "c" }, &options);
        let folder = host.operation(&Operation::NewFolder { path: "/b/new" }, &OperationOptions::default());
        let nothing = host.operation(&Operation::Copy { sources: &[], target: "/b" }, &options);
        let progress = host.job_progress(started(2), None, 0, 0, "");
        let got = (copy, rename, folder, nothing, progress);
        let invalid = Error(FmStatus::INVALID_ARGUMENT);
        if got == (Ok(started(2)), Ok(started(3)), Ok(started(4)), Err(invalid), Err(invalid)) {
            Ok(())
        } else {
            Err(format!("{got:?}"))
        }
    }
}

impl Plugin for Jobs {
    fn load(host: Host) -> Result<Self, String> {
        // A flag that names no event is refused.
        let unknown = host.subscribe(Events(1 << 15));
        let progress = host.subscribe(Events::JOB_PROGRESS);
        host.info(&format!("subscribed {} {}", progress.is_ok(), unknown.is_ok()));
        Ok(Jobs { host })
    }

    fn invoke(&mut self, invocation: &filemar_plugin_api::Invocation<'_>) -> Result<(), String> {
        match invocation.command() {
            "work" => self.work().map_err(|e| e.to_string()),
            "operations" => self.operations(),
            "cancel" => {
                let (ended, running) = (self.host.job_cancel(started(1)), self.host.job_cancel(started(2)));
                // Nothing answers the query in this test: the cancel of a running operation fails, not "not found".
                self.host.info(&format!("cancel {ended:?} {running:?}"));
                Ok(())
            }
            other => Err(format!("unknown {other}")),
        }
    }

    fn event(&mut self, event: &filemar_plugin_api::Event<'_>) {
        self.host.info(&format!("{event:?}"));
        if let filemar_plugin_api::Event::JobCancelled { job } = event {
            let ends = (self.host.job_end(*job), self.host.job_end(*job));
            self.host.info(&format!("ended {ends:?}"));
        }
    }
}

unsafe extern "C" fn jobs_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Jobs>(host) }
}

/// The linked test plugins of this file, by library name.
pub(super) fn linked(path: &Path) -> Option<Module> {
    (path == Path::new("jobs")).then(|| Module::linked(jobs_init))
}

fn invoke(call: u64, plugin: PluginKey, command: &str) -> ToHost {
    ToHost::Invoke { call, plugin, invocation: Invocation { command: command.into(), ..Invocation::default() } }
}

fn logged(sent: &[FromHost], plugin: PluginKey) -> Vec<&str> {
    sent.iter()
        .filter_map(|m| match m {
            FromHost::Log { plugin: p, text, .. } if *p == plugin => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn work_operations_and_events_are_jobs_of_one_vocabulary() {
    let storage = tempfile::tempdir().unwrap();
    let spec = load(1, "jobs", storage.path());
    let event = |call, event| ToHost::Event { call, plugin: 1, event };
    let failed = Event::JobEnded { job: started(2), result: RESULT_FAILED, errors: "/a: denied\n/b: gone".into() };
    let progress = Event::JobProgress { job: started(2), fraction: 0.25, item: "/a".into(), done: 1, total: 4 };
    let requests = [
        spec,
        invoke(1, 1, "work"),
        event(2, Event::JobCancelled(started(1))),
        invoke(3, 1, "operations"),
        event(4, progress),
        event(5, failed),
        invoke(6, 1, "cancel"),
        event(7, Event::Setting { id: "flag".into(), value: "true".into() }),
        event(8, Event::App(abi::APP_EXITING)),
    ];
    let sent = exchange(&requests);
    let logged = logged(&sent, 1);
    assert_eq!(logged[0], "subscribed true false", "{sent:?}");
    assert!(sent.contains(&FromHost::Subscribe { plugin: 1, events: EVENT_JOB_PROGRESS }));
    let actions: Vec<&Action> = sent
        .iter()
        .filter_map(|m| match m {
            FromHost::Act { action, .. } => Some(action),
            _ => None,
        })
        .collect();
    let work = started(1);
    assert_eq!(actions[0], &Action::ProgressStart { id: work, title: "Scan".into(), flags: abi::JOB_CANCELLABLE });
    assert_eq!(actions[1], &Action::ProgressUpdate { id: work, fraction: 0.5, text: "a.txt".into() });
    assert_eq!(actions[2], &Action::ProgressEnd(work), "the job ends once");
    let operations: Vec<&FileOperation> = actions
        .iter()
        .filter_map(|a| match a {
            Action::FileOperation(op) => Some(op),
            _ => None,
        })
        .collect();
    let kinds: Vec<(u64, u32)> = operations.iter().map(|op| (op.id, op.kind)).collect();
    assert_eq!(kinds, [(started(2), OP_COPY), (started(3), OP_RENAME_MANY), (started(4), OP_NEW_FOLDER)]);
    let copy = operations[0];
    assert_eq!((copy.sources.as_slice(), copy.target.as_str()), (&["/a".to_owned()][..], "/b"));
    assert_eq!((copy.conflict, copy.flags), (abi::CONFLICT_SKIP, abi::OPF_SELECT));
    assert_eq!(operations[1].targets, ["c"]);
    assert_eq!(operations[2].attributes.modified, abi::ATTR_TIME_KEEP);
    assert!(logged.contains(&format!("JobCancelled {{ job: {work} }}").as_str()), "{logged:?}");
    assert!(logged.contains(&"ended (Ok(()), Err(Error(FmStatus(3))))"), "{logged:?}");
    let job = started(2);
    let progress = format!("JobProgress {{ job: {job}, fraction: Some(0.25), done: 1, total: 4, item: \"/a\" }}");
    assert!(logged.contains(&progress.as_str()), "{logged:?}");
    let ended = format!("JobEnded {{ job: {job}, result: Failed, errors: [\"/a: denied\", \"/b: gone\"] }}");
    assert!(logged.contains(&ended.as_str()), "{logged:?}");
    // The work ended and the operation ended: neither is a job to cancel any more.
    assert!(logged.contains(&"cancel Err(Error(FmStatus(3))) Err(Error(FmStatus(3)))"), "{logged:?}");
    assert!(logged.contains(&"Setting { id: \"flag\", value: \"true\" }"), "{logged:?}");
    assert!(!logged.contains(&"App(Exiting)"), "an event the plugin did not subscribe to: {logged:?}");
    for call in 1..=8 {
        assert!(sent.contains(&FromHost::Done { call, ok: true }), "{call}: {sent:?}");
    }
}
