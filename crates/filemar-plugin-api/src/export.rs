//! The plugin side of the SDK: the [`Plugin`] trait and the glue [`export_plugin!`] exports to the host.

use crate::abi::{
    self, FmEvent, FmHostApi, FmInvocation, FmPluginApi, FmProvideRequest, FmProvideSink, FmStatus, FmStr,
};
use crate::provide::{ProvideRequest, Provided, hand_over};
use crate::{ActivateRequest, CreateRequest, DeleteRequest, RenameRequest, SearchRequest, TransferRequest};
use crate::{Address, Answer, Bytes, Children, ChildrenRequest, DescribeRequest, Description, Event, Host, Node};
use crate::{IconRequest, Image, Preview, PreviewRequest, PropertiesRequest, SaveRequest, TabContent};
use crate::{ReadRequest, ResolveRequest, StatRequest, ThumbnailRequest, ViewerRequest, WriteRequest};
use std::any::Any;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

/// A filemar plugin written in Rust; export it with [`crate::export_plugin!`].
///
/// The host calls `load` once, then `invoke` from one thread at a time, and drops the plugin when it unloads it.
/// Panics are caught and logged; they fail the call instead of crashing the host.
pub trait Plugin: Sized + Send + 'static {
    /// Starts the plugin: register its contributions through `host` and keep `host` for later calls. An error is
    /// logged and the plugin stays unloaded.
    fn load(host: Host) -> Result<Self, String>;

    /// Runs one of the plugin's commands. Must return quickly: start long work on a thread of your own. An error is
    /// logged.
    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        Err(format!("unknown command {:?}", invocation.command()))
    }

    /// An event the plugin subscribed to ([`Host::subscribe`]). Must return quickly: start long work (such as
    /// reading a folder's state for [`Host::set_folder_data`]) on a thread of your own.
    fn event(&mut self, event: &Event<'_>) {
        let _ = event;
    }

    /// API 0.8: answers one of the plugin's providers ([`Host::register_provider`]) – an image, a document or
    /// rows; `None`: nothing to show (filemar uses its own) – and lists the plugin's virtual folders
    /// ([`Host::register_virtual_folder`], kind [`crate::ProviderKind::Folder`]) with [`Provided::Items`]. Called on
    /// the plugin's thread like a command: must return quickly. A plugin of API 0.9 is asked about files and
    /// nodes with the methods below instead.
    fn provide(&mut self, request: &ProvideRequest<'_>) -> Option<Provided> {
        let _ = request;
        None
    }

    /// The children of a container of one of the plugin's roots ([`Host::register_root`]). Answer them here, or
    /// [`Answer::Later`] and then [`Host::answer_nodes`] in batches. Called on the plugin's thread like a command:
    /// must return quickly.
    fn children(&mut self, request: &ChildrenRequest) -> Answer<Children> {
        let _ = request;
        Answer::Now(Children::Nodes(Vec::new()))
    }

    /// What a node says about itself: asked when a list visits a container, and for any node whose address text
    /// filemar needs. The default leaves everything to filemar.
    fn describe(&mut self, request: &DescribeRequest) -> Answer<Description> {
        let _ = request;
        Answer::Now(Description::default())
    }

    /// The node that a text typed into the address bar names.
    fn resolve(&mut self, request: &ResolveRequest<'_>) -> Answer<Address> {
        let _ = request;
        Answer::Refused
    }

    /// One node as it is now, with the values of its container's profile.
    fn stat(&mut self, request: &StatRequest) -> Answer<Node> {
        let _ = request;
        Answer::Refused
    }

    /// Bytes of what a node holds; its type needs `can_read`.
    fn read(&mut self, request: &ReadRequest) -> Answer<Bytes> {
        let _ = request;
        Answer::Refused
    }

    /// Takes bytes into a node; its type needs `can_write`.
    fn write(&mut self, request: &WriteRequest<'_>) -> Answer<()> {
        let _ = request;
        Answer::Refused
    }

    /// The user activated nodes whose type has `can_activate` (a double click, Enter, "Open"): do what that
    /// means for them. Must return quickly like every method: answer [`Answer::Later`] for long work.
    fn activate(&mut self, request: &ActivateRequest) -> Answer<()> {
        let _ = request;
        Answer::Refused
    }

    /// The nodes below a container (its type has `can_search`) that match what the user typed into the search
    /// box. Answer them here, or [`Answer::Later`] and then [`Host::answer_nodes`] in batches.
    fn search(&mut self, request: &SearchRequest<'_>) -> Answer<Vec<Node>> {
        let _ = request;
        Answer::Refused
    }

    /// Names a node (its type has `can_rename`) as the user typed; answers the node as it is named now. Say what
    /// changed with [`Host::nodes_changed`].
    fn rename(&mut self, request: &RenameRequest<'_>) -> Answer<Address> {
        let _ = request;
        Answer::Refused
    }

    /// Removes nodes (their types have `can_delete`) with everything below them. Say what changed with
    /// [`Host::nodes_changed`].
    fn delete(&mut self, request: &DeleteRequest) -> Answer<()> {
        let _ = request;
        Answer::Refused
    }

    /// Makes a node of a type the container's type lists in `creates`; answers the new node. Say what changed
    /// with [`Host::nodes_changed`].
    fn create(&mut self, request: &CreateRequest<'_>) -> Answer<Address> {
        let _ = request;
        Answer::Refused
    }

    /// Copies (`can_copy`) or moves (`can_move`) nodes into a container of their root. Say what changed with
    /// [`Host::nodes_changed`].
    fn transfer(&mut self, request: &TransferRequest) -> Answer<()> {
        let _ = request;
        Answer::Refused
    }

    /// The icon of a file type one of the plugin's icon providers is registered for.
    fn icon(&mut self, request: &IconRequest<'_>) -> Answer<Image> {
        let _ = request;
        Answer::Refused
    }

    /// The thumbnail of a file.
    fn thumbnail(&mut self, request: &ThumbnailRequest<'_>) -> Answer<Image> {
        let _ = request;
        Answer::Refused
    }

    /// The preview of a file or folder: an image or a document.
    fn preview(&mut self, request: &PreviewRequest<'_>) -> Answer<Preview> {
        let _ = request;
        Answer::Refused
    }

    /// The label / value rows of the provider's Properties section; none: the section is not shown.
    fn properties(&mut self, request: &PropertiesRequest<'_>) -> Answer<Vec<(String, String)>> {
        let _ = request;
        Answer::Refused
    }

    /// What a file's own tab shows: its text or a read-only document.
    fn viewer(&mut self, request: &ViewerRequest<'_>) -> Answer<TabContent> {
        let _ = request;
        Answer::Refused
    }

    /// Writes the text edited in a file's tab to the file.
    fn save(&mut self, request: &SaveRequest<'_>) -> Answer<()> {
        let _ = request;
        Answer::Refused
    }
}

/// Exports a [`Plugin`] type as the library's plugin: generates the C functions the host looks for.
#[macro_export]
macro_rules! export_plugin {
    ($plugin:ty) => {
        /// The plugin API version this library was built against.
        #[unsafe(no_mangle)]
        pub extern "C" fn filemar_plugin_api_version() -> u32 {
            $crate::abi::API_VERSION
        }

        /// Starts the plugin; called once by filemar's plugin host.
        ///
        /// # Safety
        /// `host` must be the host's table, valid until `shutdown` returns.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn filemar_plugin_init(
            host: *const $crate::abi::FmHostApi,
        ) -> *const $crate::abi::FmPluginApi {
            // SAFETY: forwarded from the host under the same contract.
            unsafe { $crate::__private::init::<$plugin>(host) }
        }
    };
}

/// What a command was run on.
pub struct Invocation<'a> {
    command: &'a str,
    folder: &'a str,
    selection: &'a [FmStr],
    focused: &'a str,
}

impl<'a> Invocation<'a> {
    /// Id of the command.
    pub fn command(&self) -> &'a str {
        self.command
    }

    /// Folder of the list the command was run in (a path or a virtual folder such as `trash:`); may be empty.
    pub fn folder(&self) -> &'a str {
        self.folder
    }

    /// Full paths of the selected items (or of the drive / sidebar entry of the context menu).
    pub fn selection(&self) -> impl ExactSizeIterator<Item = &'a str> + 'a {
        // SAFETY: the host keeps the strings valid for the call (`from_raw`); the host only sends UTF-8.
        self.selection.iter().map(|s| unsafe { s.as_str() }.unwrap_or_default())
    }

    /// Full path of the focused item.
    pub fn focused(&self) -> Option<&'a str> {
        (!self.focused.is_empty()).then_some(self.focused)
    }

    /// # Safety
    /// `raw` must point to a valid invocation whose strings live for `'a`.
    unsafe fn from_raw(raw: *const FmInvocation) -> Option<Invocation<'a>> {
        // SAFETY: the caller guarantees a valid pointer; `size` is read before anything else.
        unsafe {
            if raw.is_null() || (*raw).size < size_of::<FmInvocation>() {
                return None;
            }
            let raw = *raw;
            Some(Invocation {
                command: raw.command.as_str().ok()?,
                folder: raw.folder.as_str().ok()?,
                selection: raw.selection.as_slice(),
                focused: raw.focused.as_str().ok()?,
            })
        }
    }
}

/// The plugin's state behind [`FmPluginApi::plugin`]; `api` is what the host holds a pointer to.
pub(crate) struct Instance<P> {
    api: FmPluginApi,
    pub(crate) host: Host,
    pub(crate) plugin: P,
}

/// The body of the exported `filemar_plugin_init`.
///
/// # Safety
/// `host` must be null or the host's table, valid until `shutdown` returns.
pub unsafe fn init<P: Plugin>(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: the caller guarantees a valid table; `size` is checked before the whole table is read.
    let api = unsafe {
        if host.is_null() || (*host).size < size_of::<FmHostApi>() {
            return ptr::null();
        }
        *host
    };
    if api.api_major != abi::API_MAJOR || api.api_minor < abi::API_MINOR {
        return ptr::null();
    }
    // SAFETY: a full table of this API version, checked above.
    let host = unsafe { Host::new(api) };
    let plugin = match catch_unwind(AssertUnwindSafe(|| P::load(host))) {
        Ok(Ok(plugin)) => plugin,
        Ok(Err(error)) => {
            host.error(&format!("cannot start: {error}"));
            return ptr::null();
        }
        Err(panic) => {
            host.error(&format!("panicked while starting: {}", panic_text(&*panic)));
            return ptr::null();
        }
    };
    let instance = Box::into_raw(Box::new(Instance {
        api: FmPluginApi {
            size: size_of::<FmPluginApi>(),
            plugin: ptr::null_mut(),
            invoke: invoke::<P>,
            shutdown: shutdown::<P>,
            event: Some(event::<P>),
            provide: Some(provide::<P>),
            children: Some(crate::ask::children::<P>),
            describe: Some(crate::ask::describe::<P>),
            resolve: Some(crate::ask::resolve::<P>),
            stat: Some(crate::ask::stat::<P>),
            read: Some(crate::ask::read::<P>),
            write: Some(crate::ask::write::<P>),
            activate: Some(crate::ask::activate::<P>),
            search: Some(crate::ask::search::<P>),
            rename: Some(crate::ask::rename::<P>),
            delete: Some(crate::ask::delete::<P>),
            create: Some(crate::ask::create::<P>),
            transfer: Some(crate::ask::transfer::<P>),
            icon: Some(crate::ask::icon::<P>),
            thumbnail: Some(crate::ask::thumbnail::<P>),
            preview: Some(crate::ask::preview::<P>),
            properties: Some(crate::ask::properties::<P>),
            viewer: Some(crate::ask::viewer::<P>),
            save: Some(crate::ask::save::<P>),
            on_event: Some(on_event::<P>),
        },
        host,
        plugin,
    }));
    // SAFETY: `instance` was just allocated; it stays alive until `shutdown`.
    unsafe {
        (*instance).api.plugin = instance.cast();
        &raw const (*instance).api
    }
}

unsafe extern "C" fn invoke<P: Plugin>(plugin: *mut c_void, invocation: *const FmInvocation) -> FmStatus {
    let instance = plugin.cast::<Instance<P>>();
    if instance.is_null() {
        return FmStatus::INVALID_ARGUMENT;
    }
    // SAFETY: `plugin` is our `Instance` (set in `init`), alive until `shutdown`, and the host never calls
    // concurrently, so this is the only reference to `plugin`; the invocation is valid for the call.
    let (host, plugin, invocation) = unsafe {
        let Some(invocation) = Invocation::from_raw(invocation) else { return FmStatus::INVALID_ARGUMENT };
        ((*instance).host, &mut (*instance).plugin, invocation)
    };
    match catch_unwind(AssertUnwindSafe(|| plugin.invoke(&invocation))) {
        Ok(Ok(())) => FmStatus::OK,
        Ok(Err(error)) => {
            host.error(&format!("{}: {error}", invocation.command()));
            FmStatus::FAILED
        }
        Err(panic) => {
            host.error(&format!("{} panicked: {}", invocation.command(), panic_text(&*panic)));
            FmStatus::FAILED
        }
    }
}

unsafe extern "C" fn event<P: Plugin>(plugin: *mut c_void, event: *const FmEvent) {
    let instance = plugin.cast::<Instance<P>>();
    // SAFETY: as `invoke`; an event of a kind this SDK does not know is skipped.
    let (host, plugin, event) = unsafe {
        let Some(event) = Event::from_raw(event) else { return };
        if instance.is_null() {
            return;
        }
        ((*instance).host, &mut (*instance).plugin, event)
    };
    if let Err(panic) = catch_unwind(AssertUnwindSafe(|| plugin.event(&event))) {
        host.error(&format!("panicked in an event: {}", panic_text(&*panic)));
    }
}

unsafe extern "C" fn on_event<P: Plugin>(plugin: *mut c_void, kind: u32, event: *const c_void) {
    let instance = plugin.cast::<Instance<P>>();
    // SAFETY: as `invoke`; an event of a kind this SDK does not know is skipped.
    let (host, plugin, event) = unsafe {
        let Some(event) = Event::from_kind(kind, event) else { return };
        if instance.is_null() {
            return;
        }
        ((*instance).host, &mut (*instance).plugin, event)
    };
    if let Err(panic) = catch_unwind(AssertUnwindSafe(|| plugin.event(&event))) {
        host.error(&format!("panicked in an event: {}", panic_text(&*panic)));
    }
}

unsafe extern "C" fn provide<P: Plugin>(
    plugin: *mut c_void,
    request: *const FmProvideRequest,
    user: *mut c_void,
    sink: FmProvideSink,
) -> FmStatus {
    let instance = plugin.cast::<Instance<P>>();
    // SAFETY: as `invoke`.
    let (host, plugin, request) = unsafe {
        let Some(request) = ProvideRequest::from_raw(request) else { return FmStatus::INVALID_ARGUMENT };
        if instance.is_null() {
            return FmStatus::INVALID_ARGUMENT;
        }
        ((*instance).host, &mut (*instance).plugin, request)
    };
    match catch_unwind(AssertUnwindSafe(|| plugin.provide(&request))) {
        Ok(Some(data)) => {
            // SAFETY: the host's sink and user pointer, valid for this call.
            unsafe { hand_over(&data, user, sink) };
            FmStatus::OK
        }
        Ok(None) => FmStatus::OK,
        Err(panic) => {
            host.error(&format!("provider {} panicked: {}", request.provider, panic_text(&*panic)));
            FmStatus::FAILED
        }
    }
}

unsafe extern "C" fn shutdown<P: Plugin>(plugin: *mut c_void) {
    let instance = plugin.cast::<Instance<P>>();
    if instance.is_null() {
        return;
    }
    // SAFETY: `plugin` is our `Instance`, allocated in `init`; the host calls `shutdown` once and nothing after it.
    let instance = unsafe { Box::from_raw(instance) };
    let host = instance.host;
    if let Err(panic) = catch_unwind(AssertUnwindSafe(move || drop(instance))) {
        host.error(&format!("panicked while stopping: {}", panic_text(&*panic)));
    }
}

pub(crate) fn panic_text(panic: &(dyn Any + Send)) -> &str {
    panic.downcast_ref::<&str>().copied().or_else(|| panic.downcast_ref::<String>().map(String::as_str)).unwrap_or("?")
}
