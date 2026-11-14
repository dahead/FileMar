//! The plugin's function table: what a plugin offers the host.

use super::*;
use std::ffi::c_void;

/// What a plugin offers the host; returned by `init`, valid until `shutdown` returns.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmPluginApi {
    pub size: usize,
    /// Opaque; the first argument of every function below.
    pub plugin: *mut c_void,
    /// Runs one of the plugin's commands.
    pub invoke: unsafe extern "C" fn(plugin: *mut c_void, invocation: *const FmInvocation) -> FmStatus,
    /// Last call: stop the plugin's threads and free everything. The table is invalid afterwards.
    pub shutdown: unsafe extern "C" fn(plugin: *mut c_void),
    /// Events of a plugin built for API 0.8: one it subscribed to ([`FmHostApi::subscribe`]) or the answer to a
    /// dialog, file operation, progress or setting; may be null. Must return quickly.
    pub event: Option<unsafe extern "C" fn(plugin: *mut c_void, event: *const FmEvent)>,
    /// Asks one of the plugin's virtual folders ([`FmVirtualFolder`]) – and, a plugin built for API 0.8, one of
    /// its providers ([`FmProvider`]) – for data: it hands the result to `sink` before it returns (or returns
    /// without calling it: nothing to show). May be null when the plugin registers neither. A plugin of API 0.9
    /// is asked about files with the functions of [`file`].
    pub provide: Option<
        unsafe extern "C" fn(
            plugin: *mut c_void,
            request: *const FmProvideRequest,
            user: *mut c_void,
            sink: FmProvideSink,
        ) -> FmStatus,
    >,
    // ---- Requests about nodes (API 0.9, [`request`]); each may be null ----
    /// The children of a container.
    pub children: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmChildrenRequest) -> FmStatus>,
    /// What a node says about itself.
    pub describe: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmDescribeRequest) -> FmStatus>,
    /// The node a typed address names.
    pub resolve: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmResolveRequest) -> FmStatus>,
    /// One node as it is now.
    pub stat: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmStatRequest) -> FmStatus>,
    /// Bytes of what a node holds.
    pub read: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmReadRequest) -> FmStatus>,
    /// Bytes to take into a node.
    pub write: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmWriteRequest) -> FmStatus>,
    // ---- Operations on nodes (API 0.9, [`node_ops`]); each may be null ----
    /// What a double click or Enter on nodes means.
    pub activate: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmActivateRequest) -> FmStatus>,
    /// The nodes below a container that match a text.
    pub search: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmSearchRequest) -> FmStatus>,
    /// Another name for a node.
    pub rename: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmRenameRequest) -> FmStatus>,
    /// Removes nodes.
    pub delete: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmDeleteRequest) -> FmStatus>,
    /// A new node in a container.
    pub create: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmCreateRequest) -> FmStatus>,
    /// Copies or moves nodes into a container of their root.
    pub transfer: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmTransferRequest) -> FmStatus>,
    // ---- Requests about files (API 0.9, [`file`]); each may be null ----
    /// The icon of a file type.
    pub icon: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmIconRequest) -> FmStatus>,
    /// The thumbnail of a file.
    pub thumbnail: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmThumbnailRequest) -> FmStatus>,
    /// The preview of a file or folder.
    pub preview: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmPreviewRequest) -> FmStatus>,
    /// The rows of a Properties section.
    pub properties: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmPropertiesRequest) -> FmStatus>,
    /// What a file's own tab shows.
    pub viewer: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmViewerRequest) -> FmStatus>,
    /// Writes the text edited in a file's tab.
    pub save: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmSaveRequest) -> FmStatus>,
    /// Something happened (API 0.9, [`events`]): `kind` is one `EVENT_*` flag and `event` points to the struct of
    /// that kind, valid for the call. An event the plugin subscribed to ([`FmHostApi::subscribe`]), or one that
    /// always comes; may be null. Must return quickly. A kind the plugin does not know is not for it.
    pub on_event: Option<unsafe extern "C" fn(plugin: *mut c_void, kind: u32, event: *const c_void)>,
}
