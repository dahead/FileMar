//! Asking a plugin about a file: each request has a function of its own in the plugin's table and a struct with
//! what it needs, and the plugin answers through the host's answer functions, during the call or later.

use super::host_api::JobTopic;
use super::worker::Running;
use crate::protocol::{CallId, FileAsk};
use filemar_plugin_api::abi::{
    FmIconRequest, FmPreviewRequest, FmPropertiesRequest, FmSaveRequest, FmStatus, FmStr, FmStrList,
    FmThumbnailRequest, FmViewerRequest,
};

/// Hands `ask` (the job `call`) to the plugin; false when the plugin does not answer it – it has no function for
/// it, refused, failed or handed over nothing.
pub(super) fn ask(running: &Running, call: CallId, ask: &FileAsk) -> bool {
    running.context.open_job(call, JobTopic::of_file(ask));
    let taken = request(running, call, ask) == FmStatus::OK;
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
