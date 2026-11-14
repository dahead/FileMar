//! API 0.9's streams through the runtime: a profile's capabilities reach filemar; the metadata of an entry, a read
//! and a write reach the plugin with their offset, length, bytes and flags and their answers come back – also a
//! read answered later –; a plugin reads a real file with `read`, and one of its own entries from its own call
//! fails at once.

use super::tests::{exchange, load};
use super::*;
use crate::protocol::{Contribution, ProvideRequest, Provided};
use filemar_plugin_api::abi::{
    CAN_READ, CAN_SEEK, FmHostApi, FmPluginApi, FmStatus, PROVIDE_READ, PROVIDE_STAT, PROVIDE_WRITE, PROVIDER_FOLDER,
    WRITE_CREATE, WRITE_FINISH,
};
use filemar_plugin_api::{
    Entry, Error, Host, Plugin, Profile as SdkProfile, ProvideReason, ProvideRequest as SdkRequest,
    Provided as SdkProvided, VirtualFolder as SdkFolder,
};
use std::path::Path;

struct Streams {
    host: Host,
}

impl Plugin for Streams {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: Error| e.to_string();
        let profile = SdkProfile { id: "rw", columns: &["name"], can_read: true, can_seek: true, ..Default::default() };
        host.register_profile(&profile).map_err(e)?;
        let folder =
            SdkFolder { id: "fs", title: "FS", scheme: "streams", separator: "/", profile: "rw", ..Default::default() };
        host.register_virtual_folder(&folder).map_err(e)?;
        let file = host.storage_dir().join("real.bin");
        std::fs::write(&file, b"0123456789").map_err(|e| e.to_string())?;
        let file = file.to_string_lossy();
        let read = (host.read(&file, 2, 4), host.read(&file, 6, 100));
        if read != (Ok((b"2345".to_vec(), false)), Ok((b"6789".to_vec(), true))) {
            return Err(format!("a real file: {read:?}"));
        }
        if host.read(&format!("{file}.none"), 0, 1) != Err(Error(FmStatus::NOT_FOUND)) {
            return Err("a missing file was read".into());
        }
        if host.read("relative.bin", 0, 1) != Err(Error(FmStatus::INVALID_ARGUMENT)) {
            return Err("a relative path was read".into());
        }
        let own = host.entries_path("fs", &["e"]).map_err(e)?;
        if host.read(&own, 0, 1) != Err(Error(FmStatus::DEADLOCK)) {
            return Err("an own entry was read from the plugin's call".into());
        }
        Ok(Streams { host })
    }

    fn provide(&mut self, request: &SdkRequest<'_>) -> Option<SdkProvided> {
        let said = format!("{:?} {} {} {:?}", request.segments, request.offset, request.length, request.write);
        Some(match request.reason {
            Some(ProvideReason::Stat) => SdkProvided::Entries(vec![Entry { size: Some(3), ..Entry::file("e") }]),
            Some(ProvideReason::Read) if request.offset == 0 => {
                SdkProvided::Bytes { bytes: said.into_bytes(), end: false }
            }
            Some(ProvideReason::Read) => {
                let (host, job) = (self.host, request.job);
                let early = host.job_answer(job, &SdkProvided::Saved, true);
                let late = host.job_answer(job, &SdkProvided::Bytes { bytes: vec![9; 3], end: true }, true);
                if early != Err(Error(FmStatus::INVALID_ARGUMENT)) || late != Ok(()) {
                    return Some(SdkProvided::Error(format!("{early:?} {late:?}")));
                }
                SdkProvided::Pending
            }
            Some(ProvideReason::Write) if request.bytes == b"abc" => {
                self.host.info(&said);
                SdkProvided::Saved
            }
            _ => SdkProvided::Error("unexpected".into()),
        })
    }
}

unsafe extern "C" fn streams_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Streams>(host) }
}

/// The linked test plugin of this file, by library name.
pub(super) fn linked(path: &Path) -> Option<Module> {
    (path == Path::new("streams")).then(|| Module::linked(streams_init))
}

#[test]
fn stream_requests_reach_the_plugin_and_their_answers_filemar() {
    let storage = tempfile::tempdir().unwrap();
    let mut spec = load(1, "streams", storage.path());
    if let ToHost::Load(spec) = &mut spec {
        spec.api_minor = filemar_plugin_api::abi::API_MINOR;
    }
    let path = filemar_core::chain::path("streams", "fs", &["e"]);
    let ask = |call, reason, offset, bytes: &[u8]| {
        let request = ProvideRequest {
            provider: "fs".into(),
            kind: PROVIDER_FOLDER,
            path: path.clone(),
            segments: vec!["e".into()],
            reason,
            offset,
            length: 64,
            bytes: bytes.to_vec().into(),
            flags: if bytes.is_empty() { 0 } else { WRITE_CREATE | WRITE_FINISH },
            ..ProvideRequest::default()
        };
        ToHost::Provide { call, plugin: 1, request }
    };
    let requests = [
        spec,
        ask(3, PROVIDE_STAT, 0, b""),
        ask(4, PROVIDE_READ, 0, b""),
        ask(5, PROVIDE_READ, 7, b""),
        ask(6, PROVIDE_WRITE, 5, b"abc"),
    ];
    let sent = exchange(&requests);
    assert!(sent.contains(&FromHost::Loaded { plugin: 1, result: Ok(()) }), "{sent:?}");
    let capabilities = sent.iter().find_map(|m| match m {
        FromHost::Contribute { contribution: Contribution::Profile(p), .. } => Some(p.capabilities),
        _ => None,
    });
    assert_eq!(capabilities, Some(CAN_READ | CAN_SEEK));
    let answer = |call| {
        sent.iter().find_map(|m| match m {
            FromHost::Provided { call: c, data } if *c == call => data.clone(),
            _ => None,
        })
    };
    assert!(matches!(answer(3), Some(Provided::Entries(e)) if e.len() == 1 && e.meta(0).0 == 3), "{:?}", answer(3));
    let said = "[\"e\"] 0 64 WriteFlags { create: false, truncate: false, finish: false, discard: false }";
    assert_eq!(answer(4), Some(Provided::Bytes { bytes: said.as_bytes().to_vec().into(), end: false }));
    assert_eq!(answer(5), Some(Provided::Pending));
    let later = FromHost::JobAnswer {
        plugin: 1,
        job: 5,
        data: Some(Provided::Bytes { bytes: vec![9; 3].into(), end: true }),
        done: true,
    };
    assert!(sent.contains(&later), "{sent:?}");
    assert_eq!(answer(6), Some(Provided::Saved));
    let written = "[\"e\"] 5 64 WriteFlags { create: true, truncate: false, finish: true, discard: false }";
    assert!(sent.iter().any(|m| matches!(m, FromHost::Log { text, .. } if text == written)), "{sent:?}");
}
