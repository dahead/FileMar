//! API 0.7 through the runtime: a viewer provider (a file's own tab) is registered, hands over text, saves the
//! edited text, reports errors, and a text over the limit is refused.

use super::tests::{exchange, load};
use super::*;
use crate::protocol::{Contribution, ProvideRequest, Provided};
use filemar_plugin_api::abi::{FmHostApi, FmPluginApi, PROVIDE_FIRST, PROVIDE_SAVE, PROVIDER_VIEWER, TEXT_MAX_BYTES};
use filemar_plugin_api::{
    Host, Plugin, ProvideReason, ProvideRequest as SdkRequest, Provided as SdkProvided, Provider, ProviderKind,
};
use std::path::Path;

struct Viewer;

impl Plugin for Viewer {
    fn load(host: Host) -> Result<Self, String> {
        let viewer = Provider { id: "text", kind: ProviderKind::Viewer, extensions: &["txt"], ..Provider::default() };
        host.register_provider(&viewer).map_err(|e| e.to_string())?;
        let folders = Provider { id: "dirs", kind: ProviderKind::Viewer, folders: true, ..Provider::default() };
        if host.register_provider(&folders).is_ok() {
            return Err("a viewer for folders was accepted".into());
        }
        Ok(Viewer)
    }

    fn provide(&mut self, request: &SdkRequest<'_>) -> Option<SdkProvided> {
        if request.kind != ProviderKind::Viewer {
            return None;
        }
        Some(match (request.reason, request.path) {
            (Some(ProvideReason::Save), _) if request.text == "full disk" => SdkProvided::Error("Disk full".into()),
            (Some(ProvideReason::Save), _) => SdkProvided::Saved,
            (_, "/huge.txt") => {
                SdkProvided::Text { text: "x".repeat(TEXT_MAX_BYTES + 1), editable: false, caption: String::new() }
            }
            (_, path) => SdkProvided::Text { text: format!("text of {path}"), editable: true, caption: "UTF-8".into() },
        })
    }
}

unsafe extern "C" fn viewer_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Viewer>(host) }
}

/// The linked test plugins of this file, by library name.
pub(super) fn linked(path: &Path) -> Option<Module> {
    (path == Path::new("viewer")).then(|| Module::linked(viewer_init))
}

fn request(path: &str, reason: u32, text: &str) -> ProvideRequest {
    ProvideRequest {
        provider: "text".into(),
        kind: PROVIDER_VIEWER,
        path: path.into(),
        extension: "txt".into(),
        reason,
        text: text.into(),
        ..ProvideRequest::default()
    }
}

#[test]
fn a_viewer_hands_over_text_and_saves() {
    let storage = tempfile::tempdir().unwrap();
    let ask = |call, request| ToHost::Provide { call, plugin: 1, request };
    let sent = exchange(&[
        load(1, "viewer", storage.path()),
        ask(3, request("/a.txt", PROVIDE_FIRST, "")),
        ask(4, request("/a.txt", PROVIDE_SAVE, "new")),
        ask(5, request("/a.txt", PROVIDE_SAVE, "full disk")),
        ask(6, request("/huge.txt", PROVIDE_FIRST, "")),
    ]);
    let providers: Vec<_> = sent
        .iter()
        .filter_map(|m| match m {
            FromHost::Contribute { contribution: Contribution::Provider(p), .. } => Some((p.id.as_str(), p.kind)),
            _ => None,
        })
        .collect();
    assert_eq!(providers, [("text", PROVIDER_VIEWER)], "a viewer for folders is refused");
    let text = Provided::Text { text: "text of /a.txt".into(), editable: true, caption: "UTF-8".into() };
    let answers = [(3, Some(text)), (4, Some(Provided::Saved)), (5, Some(Provided::Error("Disk full".into())))];
    for (call, data) in answers {
        assert!(sent.contains(&FromHost::Provided { call, data }), "call {call} in {sent:?}");
    }
    assert!(sent.contains(&FromHost::Provided { call: 6, data: None }), "a text over the limit is refused");
}
