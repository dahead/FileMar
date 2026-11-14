//! Asking a plugin about a file (API 0.9): each request has a function of its own in the plugin's table and a
//! struct with what it needs, and the plugin answers through the host's answer functions, during the call or
//! later. A plugin built for API 0.8 has no such functions: it is asked through its `provide` function and the
//! host answers the job with what it hands over.

use super::host_api::JobTopic;
use super::provide;
use super::worker::Running;
use crate::protocol::{Answer, CallId, FileAsk, ProvideRequest, Provided, Text};
use filemar_plugin_api::abi::{
    self, FmIconRequest, FmPreviewRequest, FmPropertiesRequest, FmSaveRequest, FmStatus, FmStr, FmStrList,
    FmThumbnailRequest, FmViewerRequest,
};

/// The first minor version whose plugins have the request functions.
const FIRST_MINOR: u16 = 9;

/// Hands `ask` (the job `call`) to the plugin; false when the plugin does not answer it – it has no function for
/// it, refused, failed or handed over nothing.
pub(super) fn ask(running: &Running, call: CallId, ask: &FileAsk) -> bool {
    running.context.open_job(call, JobTopic::of_file(ask));
    let taken = if running.context.api_minor() < FIRST_MINOR {
        let provided = provide::ask(running, &provider_request(ask));
        provided.and_then(answer_of).is_some_and(|answer| running.context.answer(call, answer))
    } else {
        request(running, call, ask) == FmStatus::OK
    };
    if !taken {
        running.context.close_job(call);
    }
    taken
}

/// Calls the plugin's function for `ask`; `UNSUPPORTED` when it has none.
fn request(running: &Running, job: CallId, ask: &FileAsk) -> FmStatus {
    let api = &running.api;
    let provider = FmStr::new(ask.provider());
    // SAFETY (every call below): a live plugin table; the request and everything it points to live for the call;
    // only this thread calls the plugin.
    match ask {
        FileAsk::Icon { extension, pixels, .. } => {
            let size = size_of::<FmIconRequest>();
            let request = FmIconRequest { size, job, provider, extension: FmStr::new(extension), pixels: *pixels };
            api.icon.map_or(FmStatus::UNSUPPORTED, |icon| unsafe { icon(api.plugin, &request) })
        }
        FileAsk::Thumbnail { path, pixels, .. } => {
            let size = size_of::<FmThumbnailRequest>();
            let request = FmThumbnailRequest { size, job, provider, path: FmStr::new(path), pixels: *pixels };
            api.thumbnail.map_or(FmStatus::UNSUPPORTED, |thumbnail| unsafe { thumbnail(api.plugin, &request) })
        }
        FileAsk::Preview { path, .. } => {
            let request =
                FmPreviewRequest { size: size_of::<FmPreviewRequest>(), job, provider, path: FmStr::new(path) };
            api.preview.map_or(FmStatus::UNSUPPORTED, |preview| unsafe { preview(api.plugin, &request) })
        }
        FileAsk::Properties { path, paths, .. } => {
            let paths: Vec<FmStr> = paths.iter().map(|p| FmStr::new(p)).collect();
            let request = FmPropertiesRequest {
                size: size_of::<FmPropertiesRequest>(),
                job,
                provider,
                path: FmStr::new(path),
                paths: FmStrList::new(&paths),
            };
            api.properties.map_or(FmStatus::UNSUPPORTED, |properties| unsafe { properties(api.plugin, &request) })
        }
        FileAsk::Viewer { path, refresh, .. } => {
            let request = FmViewerRequest {
                size: size_of::<FmViewerRequest>(),
                job,
                provider,
                path: FmStr::new(path),
                refresh: u32::from(*refresh),
            };
            api.viewer.map_or(FmStatus::UNSUPPORTED, |viewer| unsafe { viewer(api.plugin, &request) })
        }
        FileAsk::Save { path, text, .. } => {
            let request = FmSaveRequest {
                size: size_of::<FmSaveRequest>(),
                job,
                provider,
                path: FmStr::new(path),
                text: FmStr::new(text),
            };
            api.save.map_or(FmStatus::UNSUPPORTED, |save| unsafe { save(api.plugin, &request) })
        }
    }
}

/// The lowercase extension of `path`, without the dot.
fn extension(path: &str) -> String {
    std::path::Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// `ask` as a plugin of API 0.8 is asked it.
fn provider_request(ask: &FileAsk) -> ProvideRequest {
    let base = |kind: u32, path: &String| ProvideRequest {
        provider: ask.provider().to_owned(),
        kind,
        path: path.clone(),
        extension: extension(path),
        ..ProvideRequest::default()
    };
    match ask {
        FileAsk::Icon { provider, extension, pixels } => ProvideRequest {
            provider: provider.clone(),
            kind: abi::PROVIDER_ICON,
            extension: extension.clone(),
            pixels: *pixels,
            ..ProvideRequest::default()
        },
        FileAsk::Thumbnail { path, pixels, .. } => {
            ProvideRequest { pixels: *pixels, ..base(abi::PROVIDER_THUMBNAIL, path) }
        }
        FileAsk::Preview { path, .. } => base(abi::PROVIDER_PREVIEW, path),
        FileAsk::Properties { path, paths, .. } => {
            ProvideRequest { paths: paths.clone(), ..base(abi::PROVIDER_PROPERTIES, path) }
        }
        FileAsk::Viewer { path, refresh, .. } => {
            let reason = if *refresh { abi::PROVIDE_REFRESH } else { abi::PROVIDE_FIRST };
            ProvideRequest { reason, ..base(abi::PROVIDER_VIEWER, path) }
        }
        FileAsk::Save { path, text, .. } => {
            ProvideRequest { reason: abi::PROVIDE_SAVE, text: text.clone(), ..base(abi::PROVIDER_VIEWER, path) }
        }
    }
}

/// What a provider of API 0.8 handed over as the answer to a job; `None` for the items of a virtual folder, which
/// answer no request about a file.
fn answer_of(provided: Provided) -> Option<Answer> {
    Some(match provided {
        Provided::Image { width, height, rgba } => Answer::Image { width, height, rgba: rgba.into() },
        Provided::Document { lines, wrap, caption } => Answer::Document { lines, wrap, caption },
        Provided::Rows(rows) => Answer::Rows(rows),
        Provided::Text { text, editable, caption } => Answer::Text(Text { text, editable, caption }),
        Provided::Saved => Answer::Done,
        Provided::Error(reason) => Answer::Error(reason),
        Provided::Items { .. } => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_of_api_08_is_asked_with_the_kind_reason_and_extension_of_its_provider_call() {
        let save = FileAsk::Save { provider: "text".into(), path: "/a/Notes.TXT".into(), text: "new".into() };
        let request = provider_request(&save);
        assert_eq!((request.kind, request.reason), (abi::PROVIDER_VIEWER, abi::PROVIDE_SAVE));
        assert_eq!(
            (request.provider.as_str(), request.extension.as_str(), request.text.as_str()),
            ("text", "txt", "new")
        );
        let reload = FileAsk::Viewer { provider: "text".into(), path: "/a/b.md".into(), refresh: true };
        assert_eq!(provider_request(&reload).reason, abi::PROVIDE_REFRESH);
        let icon = FileAsk::Icon { provider: "icons".into(), extension: "md".into(), pixels: 32 };
        let request = provider_request(&icon);
        assert_eq!(
            (request.kind, request.path.as_str(), request.extension.as_str(), request.pixels),
            (1, "", "md", 32)
        );
    }

    #[test]
    fn what_a_provider_handed_over_answers_the_job_and_items_do_not() {
        assert_eq!(answer_of(Provided::Saved), Some(Answer::Done));
        assert_eq!(answer_of(Provided::Error("no".into())), Some(Answer::Error("no".into())));
        let items = Provided::Items { paths: Vec::new(), status: String::new(), selected: Vec::new() };
        assert_eq!(answer_of(items), None);
    }
}
