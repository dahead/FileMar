//! API 0.9 through the runtime: profiles (also registered again), a virtual file system that needs one, entry
//! addresses built and read, calls that refuse virtual entries until their part of 0.9 is there, and jobs – which
//! answers each topic takes, progress, and an answer after the last one.

use super::tests::{exchange, load};
use super::*;
use crate::protocol::{Contribution, JobProgress, Level, Profile, ProvideRequest, Provided};
use filemar_plugin_api::abi::{FmHostApi, FmPluginApi, FmStatus, PROVIDE_FIRST, PROVIDE_LEVEL, PROVIDER_FOLDER};
use filemar_plugin_api::{
    Column as SdkColumn, Command, Entry, Error, Host, LevelInfo, Plugin, Profile as SdkProfile, ProvideReason,
    ProvideRequest as SdkRequest, Provided as SdkProvided, VirtualFolder as SdkFolder,
};
use std::path::Path;

struct Levels {
    host: Host,
}

/// `Err` naming `what` unless `got` is `want`.
fn expect(what: &str, got: Result<(), Error>, want: Result<(), FmStatus>) -> Result<(), String> {
    if got == want.map_err(Error) { Ok(()) } else { Err(format!("{what}: {got:?}")) }
}

impl Plugin for Levels {
    fn load(host: Host) -> Result<Self, String> {
        let ok = Ok(());
        expect("column", host.register_column(&SdkColumn { id: "kind", title: "Kind", ..Default::default() }), ok)?;
        expect("command", host.register_command(&Command { id: "taken", title: "T", ..Default::default() }), ok)?;
        let profile = |id, columns, sort| SdkProfile { id, columns, sort, ..SdkProfile::default() };
        expect("profile", host.register_profile(&profile("rows", &["name", "plugin:kind"], "name")), ok)?;
        expect("again", host.register_profile(&profile("rows", &["name", "folder"], "")), ok)?;
        let taken = host.register_profile(&profile("taken", &["name"], ""));
        expect("an id of a command", taken, Err(FmStatus::DUPLICATE_ID))?;
        let unknown = host.register_profile(&profile("bad", &["plugin:nope"], ""));
        expect("an unknown column", unknown, Err(FmStatus::NOT_FOUND))?;
        let unsorted = host.register_profile(&profile("bad", &["name"], "size"));
        expect("a sort column that is not shown", unsorted, Err(FmStatus::INVALID_ARGUMENT))?;
        let folder = SdkFolder { id: "fs", title: "FS", scheme: "levels", separator: "/", ..Default::default() };
        expect("no profile", host.register_virtual_folder(&folder), Err(FmStatus::INVALID_ARGUMENT))?;
        let missing = SdkFolder { profile: "nope", ..folder };
        expect("an unknown profile", host.register_virtual_folder(&missing), Err(FmStatus::NOT_FOUND))?;
        let editable = SdkFolder { profile: "rows", editable: true, ..folder };
        expect("what the profile decides", host.register_virtual_folder(&editable), Err(FmStatus::INVALID_ARGUMENT))?;
        expect("folder", host.register_virtual_folder(&SdkFolder { profile: "rows", ..folder }), ok)?;
        let entry = host.entries_path("fs", &["a/b", "", ".."]).map_err(|e| e.to_string())?;
        let named = host.address(&entry).ok_or("the address of an entry is not read")?;
        if named.folder != "fs" || named.segments != ["a/b", "", ".."] || host.address("/real/file").is_some() {
            return Err(format!("address: {named:?}"));
        }
        expect("open of an entry", host.open(&entry), Err(FmStatus::UNSUPPORTED))?;
        expect("properties of an entry", host.show_properties(&[&entry]), Err(FmStatus::UNSUPPORTED))?;
        let nobody = host.job_answer(99, &SdkProvided::Entries(Vec::new()), true);
        expect("an answer to no job", nobody, Err(FmStatus::NOT_FOUND))?;
        Ok(Levels { host })
    }

    fn provide(&mut self, request: &SdkRequest<'_>) -> Option<SdkProvided> {
        let (host, job) = (&self.host, request.job);
        let entries = || SdkProvided::Entries(vec![Entry::file("x")]);
        let level = || SdkProvided::Level(LevelInfo { title: "T".into(), ..LevelInfo::default() });
        let invalid = Err(FmStatus::INVALID_ARGUMENT);
        let checked = match request.reason {
            Some(ProvideReason::Level) => {
                expect("entries for a description", host.job_answer(job, &entries(), true), invalid)
                    .and_then(|()| expect("a description in parts", host.job_answer(job, &level(), false), invalid))
                    .and_then(|()| expect("description", host.job_answer(job, &level(), true), Ok(())))
                    .and_then(|()| {
                        expect("a second one", host.job_answer(job, &level(), true), Err(FmStatus::NOT_FOUND))
                    })
            }
            _ => expect("progress", host.job_progress(job, Some(0.5), 1, 2, "x"), Ok(()))
                .and_then(|()| expect("batch", host.job_answer(job, &entries(), false), Ok(())))
                .and_then(|()| expect("a description for entries", host.job_answer(job, &level(), true), invalid))
                .and_then(|()| expect("last batch", host.job_answer(job, &entries(), true), Ok(())))
                .and_then(|()| {
                    expect("progress after the end", host.job_progress(job, None, 0, 0, ""), Err(FmStatus::NOT_FOUND))
                }),
        };
        Some(checked.map_or_else(SdkProvided::Error, |()| SdkProvided::Pending))
    }
}

unsafe extern "C" fn levels_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Levels>(host) }
}

/// The linked test plugins of this file, by library name.
pub(super) fn linked(path: &Path) -> Option<Module> {
    (path == Path::new("levels")).then(|| Module::linked(levels_init))
}

#[test]
fn profiles_addresses_and_jobs_reach_filemar() {
    let storage = tempfile::tempdir().unwrap();
    let mut spec = load(1, "levels", storage.path());
    if let ToHost::Load(spec) = &mut spec {
        spec.api_minor = filemar_plugin_api::abi::API_MINOR;
    }
    let path = filemar_core::chain::path("levels", "fs", &["a"]);
    let ask = |call, reason| {
        let request = ProvideRequest {
            provider: "fs".into(),
            kind: PROVIDER_FOLDER,
            path: path.clone(),
            segments: vec!["a".into()],
            reason,
            ..ProvideRequest::default()
        };
        ToHost::Provide { call, plugin: 1, request }
    };
    let sent = exchange(&[spec, ask(3, PROVIDE_LEVEL), ask(4, PROVIDE_FIRST)]);
    assert!(sent.contains(&FromHost::Loaded { plugin: 1, result: Ok(()) }), "{sent:?}");
    let profiles: Vec<&Profile> = sent
        .iter()
        .filter_map(|m| match m {
            FromHost::Contribute { contribution: Contribution::Profile(p), .. } => Some(p),
            _ => None,
        })
        .collect();
    let columns: Vec<&[String]> = profiles.iter().map(|p| p.columns.as_slice()).collect();
    assert_eq!(columns, [["name", "plugin:kind"], ["name", "folder"]], "a profile registered again is sent again");
    for call in [3, 4] {
        assert!(sent.contains(&FromHost::Provided { call, data: Some(Provided::Pending) }), "{call}: {sent:?}");
    }
    let answers: Vec<(u64, bool, bool)> = sent
        .iter()
        .filter_map(|m| match m {
            FromHost::JobAnswer { job, data, done, .. } => {
                Some((*job, matches!(data, Some(Provided::Level(_))), *done))
            }
            _ => None,
        })
        .collect();
    assert_eq!(answers, [(3, true, true), (4, false, false), (4, false, true)]);
    let level = Level { title: "T".into(), ..Level::default() };
    let described = FromHost::JobAnswer { plugin: 1, job: 3, data: Some(Provided::Level(Box::new(level))), done: true };
    assert!(sent.contains(&described));
    let progress = JobProgress { fraction: 0.5, done: 1, total: 2, item: "x".into() };
    assert!(sent.contains(&FromHost::JobProgress { plugin: 1, job: 4, progress }));
}
